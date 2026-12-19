import Cocoa
import CoreVideo
import FlutterMacOS
import Metal

private struct AxisTextureSink {
  var acquire: (@convention(c) (UnsafeMutableRawPointer?, Int, Int) -> UnsafeMutablePointer<UInt8>?)?
  var present: (@convention(c) (UnsafeMutableRawPointer?, Int, Int) -> Void)?
  var presentGpu: (@convention(c) (
    UnsafeMutableRawPointer?,
    UnsafeMutableRawPointer?,
    UnsafeMutableRawPointer?,
    UnsafeMutableRawPointer?,
    Int,
    Int
  ) -> Int32)?
  var ctx: UnsafeMutableRawPointer?
}

private final class AxisFlutterTextureAdapter: NSObject, FlutterTexture {
  private let provider: () -> Unmanaged<CVPixelBuffer>?

  init(_ provider: @escaping () -> Unmanaged<CVPixelBuffer>?) {
    self.provider = provider
    super.init()
  }

  func copyPixelBuffer() -> Unmanaged<CVPixelBuffer>? {
    return provider()
  }
}

/// Bridges the Rust wgpu Metal renderer to Flutter macOS using double-buffered
/// IOSurface-backed Metal CVPixelBuffers (zero GPU->CPU readback), with an
/// automatic triple-buffered CPU CVPixelBuffer fallback.
final class AxisTextureBridge {
  private struct MetalSlot {
    var w: Int = 0
    var h: Int = 0
    var pixelBuffer: CVPixelBuffer?
    var cvTexture: CVMetalTexture?
    var mtlTexture: MTLTexture?
  }

  private let registry: FlutterTextureRegistry
  private let lock = NSLock()
  private let writeLock = NSLock()

  private var gpuAdapter: AxisFlutterTextureAdapter?
  private var pixelAdapter: AxisFlutterTextureAdapter?
  private(set) var gpuTextureId: Int64 = -1
  private(set) var pixelTextureId: Int64 = -1
  private var detached = false

  private let sinkPtr: UnsafeMutablePointer<AxisTextureSink>

  // Double-buffered Metal IOSurface path.
  private var cachedDevicePtr: UnsafeMutableRawPointer?
  private var commandQueue: MTLCommandQueue?
  private var textureCache: CVMetalTextureCache?
  private var metalSlots = [MetalSlot(), MetalSlot()]
  private var metalWriteIdx = 0
  private var metalFrontBuffer: CVPixelBuffer?

  // Fallback CPU RGBA->BGRA CVPixelBuffer path.
  private var stagingPtr: UnsafeMutablePointer<UInt8>?
  private var stagingCap = 0
  private var cpuBuffers: [CVPixelBuffer?] = [nil, nil]
  private var cpuDims: [(Int, Int)] = [(0, 0), (0, 0)]
  private var cpuWriteIdx = 0
  private var cpuFrontBuffer: CVPixelBuffer?

  var sinkAddress: Int64 {
    return Int64(Int(bitPattern: sinkPtr))
  }

  init(registry: FlutterTextureRegistry) {
    self.registry = registry
    self.sinkPtr = UnsafeMutablePointer<AxisTextureSink>.allocate(capacity: 1)
    self.sinkPtr.initialize(to: AxisTextureSink())

    let gpuTex = AxisFlutterTextureAdapter { [weak self] in
      self?.copyMetalPixelBuffer()
    }
    let pxTex = AxisFlutterTextureAdapter { [weak self] in
      self?.copyCpuPixelBuffer()
    }
    self.gpuAdapter = gpuTex
    self.pixelAdapter = pxTex
    self.gpuTextureId = registry.register(gpuTex)
    self.pixelTextureId = registry.register(pxTex)

    self.sinkPtr.pointee = AxisTextureSink(
      acquire: axisAcquirePixel,
      present: axisPresentPixel,
      presentGpu: axisPresentMetal,
      ctx: Unmanaged.passUnretained(self).toOpaque()
    )
  }

  deinit {
    detach()
    sinkPtr.deinitialize(count: 1)
    sinkPtr.deallocate()
  }

  func detach() {
    lock.lock()
    if detached {
      lock.unlock()
      return
    }
    detached = true
    let gId = gpuTextureId
    let pId = pixelTextureId
    gpuTextureId = -1
    pixelTextureId = -1
    metalFrontBuffer = nil
    cpuFrontBuffer = nil
    lock.unlock()

    if gId >= 0 {
      registry.unregisterTexture(gId)
    }
    if pId >= 0 {
      registry.unregisterTexture(pId)
    }

    writeLock.lock()
    metalSlots = [MetalSlot(), MetalSlot()]
    textureCache = nil
    commandQueue = nil
    cachedDevicePtr = nil
    cpuBuffers = [nil, nil]
    if let ptr = stagingPtr {
      ptr.deallocate()
      stagingPtr = nil
      stagingCap = 0
    }
    writeLock.unlock()
  }

  private func copyMetalPixelBuffer() -> Unmanaged<CVPixelBuffer>? {
    lock.lock()
    defer { lock.unlock() }
    guard let buf = metalFrontBuffer else { return nil }
    return Unmanaged.passRetained(buf)
  }

  private func copyCpuPixelBuffer() -> Unmanaged<CVPixelBuffer>? {
    lock.lock()
    defer { lock.unlock() }
    guard let buf = cpuFrontBuffer else { return nil }
    return Unmanaged.passRetained(buf)
  }

  private func ensureMetalContext(devicePtr: UnsafeMutableRawPointer, device: MTLDevice) -> Bool {
    if cachedDevicePtr == devicePtr, commandQueue != nil, textureCache != nil {
      return true
    }
    metalSlots = [MetalSlot(), MetalSlot()]
    textureCache = nil
    commandQueue = nil
    cachedDevicePtr = nil

    guard let queue = device.makeCommandQueue() else { return false }
    var cache: CVMetalTextureCache?
    let rc = CVMetalTextureCacheCreate(kCFAllocatorDefault, nil, device, nil, &cache)
    guard rc == kCVReturnSuccess, let validCache = cache else { return false }

    commandQueue = queue
    textureCache = validCache
    cachedDevicePtr = devicePtr
    return true
  }

  private func ensureMetalSlot(index: Int, w: Int, h: Int) -> Bool {
    let slot = metalSlots[index]
    if slot.w == w, slot.h == h, slot.pixelBuffer != nil, slot.mtlTexture != nil {
      return true
    }
    guard let cache = textureCache else { return false }
    let attrs: [CFString: Any] = [
      kCVPixelBufferMetalCompatibilityKey: true,
      kCVPixelBufferIOSurfacePropertiesKey: [:] as CFDictionary,
    ]
    var pb: CVPixelBuffer?
    let status = CVPixelBufferCreate(
      kCFAllocatorDefault,
      w,
      h,
      kCVPixelFormatType_32BGRA,
      attrs as CFDictionary,
      &pb
    )
    guard status == kCVReturnSuccess, let pixelBuffer = pb else { return false }

    var cvTex: CVMetalTexture?
    let texStatus = CVMetalTextureCacheCreateTextureFromImage(
      kCFAllocatorDefault,
      cache,
      pixelBuffer,
      nil,
      .bgra8Unorm,
      w,
      h,
      0,
      &cvTex
    )
    guard texStatus == kCVReturnSuccess,
          let validCvTex = cvTex,
          let mtlTex = CVMetalTextureGetTexture(validCvTex) else {
      return false
    }
    metalSlots[index] = MetalSlot(
      w: w,
      h: h,
      pixelBuffer: pixelBuffer,
      cvTexture: validCvTex,
      mtlTexture: mtlTex
    )
    return true
  }

  fileprivate func presentMetal(
    devicePtr: UnsafeMutableRawPointer?,
    texturePtr: UnsafeMutableRawPointer?,
    w: Int,
    h: Int
  ) -> Int32 {
    guard let devPtr = devicePtr, let texPtr = texturePtr, w > 0, h > 0 else {
      return 0
    }
    writeLock.lock()
    defer { writeLock.unlock() }

    lock.lock()
    let isDetached = detached || gpuTextureId < 0
    let texId = gpuTextureId
    lock.unlock()
    if isDetached { return 0 }

    guard let device = Unmanaged<AnyObject>.fromOpaque(devPtr).takeUnretainedValue() as? MTLDevice,
          let srcTex = Unmanaged<AnyObject>.fromOpaque(texPtr).takeUnretainedValue() as? MTLTexture else {
      return 0
    }
    guard ensureMetalContext(devicePtr: devPtr, device: device) else { return 0 }
    let idx = metalWriteIdx
    guard ensureMetalSlot(index: idx, w: w, h: h),
          let dstTex = metalSlots[idx].mtlTexture,
          let dstPb = metalSlots[idx].pixelBuffer,
          let queue = commandQueue,
          let cmd = queue.makeCommandBuffer(),
          let blit = cmd.makeBlitCommandEncoder() else {
      return 0
    }

    blit.copy(
      from: srcTex,
      sourceSlice: 0,
      sourceLevel: 0,
      sourceOrigin: MTLOrigin(x: 0, y: 0, z: 0),
      sourceSize: MTLSize(width: w, height: h, depth: 1),
      to: dstTex,
      destinationSlice: 0,
      destinationLevel: 0,
      destinationOrigin: MTLOrigin(x: 0, y: 0, z: 0)
    )
    blit.endEncoding()
    cmd.commit()
    cmd.waitUntilCompleted()

    metalWriteIdx = 1 - idx
    lock.lock()
    if !detached && gpuTextureId >= 0 {
      metalFrontBuffer = dstPb
    }
    lock.unlock()

    registry.textureFrameAvailable(texId)
    return 1
  }

  fileprivate func acquirePixel(w: Int, h: Int) -> UnsafeMutablePointer<UInt8>? {
    guard w > 0, h > 0 else { return nil }
    writeLock.lock()
    defer { writeLock.unlock() }
    let needed = w * h * 4
    if stagingCap < needed || stagingPtr == nil {
      if let old = stagingPtr {
        old.deallocate()
      }
      stagingPtr = UnsafeMutablePointer<UInt8>.allocate(capacity: needed)
      stagingCap = needed
    }
    return stagingPtr
  }

  fileprivate func presentPixel(w: Int, h: Int) {
    guard w > 0, h > 0 else { return }
    writeLock.lock()
    defer { writeLock.unlock() }

    lock.lock()
    let isDetached = detached || pixelTextureId < 0
    let texId = pixelTextureId
    lock.unlock()
    guard !isDetached, let src = stagingPtr, stagingCap >= w * h * 4 else { return }

    let idx = cpuWriteIdx
    if cpuBuffers[idx] == nil || cpuDims[idx].0 != w || cpuDims[idx].1 != h {
      let attrs: [CFString: Any] = [
        kCVPixelBufferIOSurfacePropertiesKey: [:] as CFDictionary,
      ]
      var pb: CVPixelBuffer?
      let status = CVPixelBufferCreate(
        kCFAllocatorDefault,
        w,
        h,
        kCVPixelFormatType_32BGRA,
        attrs as CFDictionary,
        &pb
      )
      guard status == kCVReturnSuccess, let validPb = pb else { return }
      cpuBuffers[idx] = validPb
      cpuDims[idx] = (w, h)
    }

    guard let pb = cpuBuffers[idx] else { return }
    CVPixelBufferLockBaseAddress(pb, [])
    if let base = CVPixelBufferGetBaseAddress(pb) {
      let dstRowBytes = CVPixelBufferGetBytesPerRow(pb)
      let dstPtr = base.assumingMemoryBound(to: UInt8.self)
      for y in 0..<h {
        let srcRow = src.advanced(by: y * w * 4)
        let dstRow = dstPtr.advanced(by: y * dstRowBytes)
        for x in 0..<w {
          let o = x * 4
          dstRow[o] = srcRow[o + 2]
          dstRow[o + 1] = srcRow[o + 1]
          dstRow[o + 2] = srcRow[o]
          dstRow[o + 3] = srcRow[o + 3]
        }
      }
    }
    CVPixelBufferUnlockBaseAddress(pb, [])

    cpuWriteIdx = 1 - idx
    lock.lock()
    if !detached && pixelTextureId >= 0 {
      cpuFrontBuffer = pb
    }
    lock.unlock()

    registry.textureFrameAvailable(texId)
  }
}

private func axisAcquirePixel(
  _ ctx: UnsafeMutableRawPointer?,
  _ w: Int,
  _ h: Int
) -> UnsafeMutablePointer<UInt8>? {
  guard let ctx else { return nil }
  let bridge = Unmanaged<AxisTextureBridge>.fromOpaque(ctx).takeUnretainedValue()
  return bridge.acquirePixel(w: w, h: h)
}

private func axisPresentPixel(
  _ ctx: UnsafeMutableRawPointer?,
  _ w: Int,
  _ h: Int
) {
  guard let ctx else { return }
  let bridge = Unmanaged<AxisTextureBridge>.fromOpaque(ctx).takeUnretainedValue()
  bridge.presentPixel(w: w, h: h)
}

private func axisPresentMetal(
  _ ctx: UnsafeMutableRawPointer?,
  _ devicePtr: UnsafeMutableRawPointer?,
  _ queuePtr: UnsafeMutableRawPointer?,
  _ texturePtr: UnsafeMutableRawPointer?,
  _ w: Int,
  _ h: Int
) -> Int32 {
  guard let ctx else { return 0 }
  let bridge = Unmanaged<AxisTextureBridge>.fromOpaque(ctx).takeUnretainedValue()
  return bridge.presentMetal(devicePtr: devicePtr, texturePtr: texturePtr, w: w, h: h)
}

class MainFlutterWindow: NSWindow, NSDraggingDestination {
  private var textureBridge: AxisTextureBridge?
  private var textureChannel: FlutterMethodChannel?

  override func awakeFromNib() {
    let flutterViewController = FlutterViewController()
    let desiredFrame = NSRect(x: 0, y: 0, width: 1440, height: 900)
    self.contentViewController = flutterViewController
    self.title = "AXIS PRINT"
    self.appearance = NSAppearance(named: .darkAqua)
    self.minSize = NSSize(width: 1080, height: 700)
    self.setFrame(desiredFrame, display: true)
    self.center()

    RegisterGeneratedPlugins(registry: flutterViewController)

    let registrar = flutterViewController.registrar(forPlugin: "AxisPrintTexture")
    let channel = FlutterMethodChannel(
      name: "axis_print/texture",
      binaryMessenger: registrar.messenger
    )
    self.textureChannel = channel
    let bridge = AxisTextureBridge(registry: registrar.textures)
    self.textureBridge = bridge

    channel.setMethodCallHandler { [weak self] call, result in
      if call.method == "create" {
        guard let bridge = self?.textureBridge else {
          result(FlutterError(code: "UNAVAILABLE", message: "Texture bridge unavailable", details: nil))
          return
        }
        result([
          "id": bridge.pixelTextureId,
          "gpuId": bridge.gpuTextureId,
          "sink": bridge.sinkAddress,
        ])
      } else {
        result(FlutterMethodNotImplemented)
      }
    }

    self.registerForDraggedTypes([.fileURL])
    super.awakeFromNib()
  }

  override func close() {
    textureBridge?.detach()
    super.close()
  }

  func notifyDroppedFile(_ path: String) {
    DispatchQueue.main.async { [weak self] in
      self?.textureChannel?.invokeMethod("fileDropped", arguments: path)
    }
  }

  func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
    if sender.draggingPasteboard.canReadObject(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) {
      return .copy
    }
    return []
  }

  func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
    guard let urls = sender.draggingPasteboard.readObjects(
      forClasses: [NSURL.self],
      options: [.urlReadingFileURLsOnly: true]
    ) as? [URL], let first = urls.first else {
      return false
    }
    notifyDroppedFile(first.path)
    return true
  }
}
