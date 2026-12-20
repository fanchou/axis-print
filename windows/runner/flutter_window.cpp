#include "flutter_window.h"

#include <d3d11.h>
#include <d3d11on12.h>
#include <d3d12.h>
#include <dxgi.h>
#include <flutter/standard_method_codec.h>
#include <shellapi.h>
#include <wrl/client.h>

#include <cstdint>
#include <mutex>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include "flutter/generated_plugin_registrant.h"

namespace {

using Microsoft::WRL::ComPtr;

struct AxisTextureSink {
  uint8_t* (*acquire)(void* ctx, size_t w, size_t h);
  void (*present)(void* ctx, size_t w, size_t h);
  int32_t (*present_d3d12)(void* ctx, void* d3d12_device, void* d3d12_queue,
                           void* d3d12_resource, size_t w, size_t h);
  void* ctx;
};

}  // namespace

// Bridges the Rust wgpu renderer to Flutter using a triple-buffered DXGI
// shared-handle GPU surface (via D3D11On12, zero GPU->CPU readback), with an
// automatic triple-buffered CPU pixel-buffer fallback for non-DX12/WARP paths.
class AxisTextureBridge {
 public:
  explicit AxisTextureBridge(FlutterDesktopTextureRegistrarRef registrar)
      : registrar_(registrar) {
    sink_.acquire = &AxisTextureBridge::AcquirePixel;
    sink_.present = &AxisTextureBridge::PresentPixel;
    sink_.present_d3d12 = &AxisTextureBridge::PresentD3D12;
    sink_.ctx = this;

    FlutterDesktopTextureInfo gpu_info{};
    gpu_info.type = kFlutterDesktopGpuSurfaceTexture;
    gpu_info.gpu_surface_config.struct_size =
        sizeof(FlutterDesktopGpuSurfaceTextureConfig);
    gpu_info.gpu_surface_config.type =
        kFlutterDesktopGpuSurfaceTypeDxgiSharedHandle;
    gpu_info.gpu_surface_config.callback = &AxisTextureBridge::ObtainGpuSurface;
    gpu_info.gpu_surface_config.user_data = this;
    gpu_texture_id_ = FlutterDesktopTextureRegistrarRegisterExternalTexture(
        registrar_, &gpu_info);

    FlutterDesktopTextureInfo px_info{};
    px_info.type = kFlutterDesktopPixelBufferTexture;
    px_info.pixel_buffer_config.callback = &AxisTextureBridge::CopyPixelBuffer;
    px_info.pixel_buffer_config.user_data = this;
    pixel_texture_id_ = FlutterDesktopTextureRegistrarRegisterExternalTexture(
        registrar_, &px_info);
  }

  ~AxisTextureBridge() {
    Detach();
    ReleaseD3D11();
  }

  int64_t gpu_texture_id() const { return gpu_texture_id_; }
  int64_t pixel_texture_id() const { return pixel_texture_id_; }
  int64_t sink_address() const {
    return static_cast<int64_t>(reinterpret_cast<uintptr_t>(&sink_));
  }

  void Detach() {
    FlutterDesktopTextureRegistrarRef reg = nullptr;
    int64_t gpu_id = -1;
    int64_t px_id = -1;
    {
      std::lock_guard<std::mutex> lock(mtx_);
      reg = registrar_;
      gpu_id = gpu_texture_id_;
      px_id = pixel_texture_id_;
      registrar_ = nullptr;
      gpu_texture_id_ = -1;
      pixel_texture_id_ = -1;
    }
    if (reg != nullptr) {
      if (gpu_id >= 0) {
        FlutterDesktopTextureRegistrarUnregisterExternalTexture(
            reg, gpu_id, nullptr, nullptr);
      }
      if (px_id >= 0) {
        FlutterDesktopTextureRegistrarUnregisterExternalTexture(
            reg, px_id, nullptr, nullptr);
      }
    }
  }

 private:
  void ReleaseD3D11() {
    std::lock_guard<std::mutex> wlock(write_mtx_);
    std::lock_guard<std::mutex> lock(mtx_);
    wrapped_src_.Reset();
    cached_d3d12_res_ = nullptr;
    wrapped_dims_ = {0, 0};
    gpu_cache_.clear();
    active_handle_ = nullptr;
    active_dims_ = {0, 0};
    d3d11on12_.Reset();
    d3d11_ctx_.Reset();
    d3d11_device_.Reset();
    fence_.Reset();
    if (fence_event_ != nullptr) {
      CloseHandle(fence_event_);
      fence_event_ = nullptr;
    }
    fence_value_ = 0;
    cached_d3d12_dev_ = nullptr;
    cached_d3d12_queue_ = nullptr;
  }

  bool EnsureD3D11On12(ID3D12Device* dev, ID3D12CommandQueue* queue) {
    if (d3d11_device_ && cached_d3d12_dev_ == dev &&
        cached_d3d12_queue_ == queue) {
      return true;
    }
    {
      std::lock_guard<std::mutex> lock(mtx_);
      wrapped_src_.Reset();
      cached_d3d12_res_ = nullptr;
      wrapped_dims_ = {0, 0};
      gpu_cache_.clear();
      active_handle_ = nullptr;
      active_dims_ = {0, 0};
    }
    d3d11on12_.Reset();
    d3d11_ctx_.Reset();
    d3d11_device_.Reset();
    fence_.Reset();
    if (fence_event_ != nullptr) {
      CloseHandle(fence_event_);
      fence_event_ = nullptr;
    }
    fence_value_ = 0;
    cached_d3d12_dev_ = nullptr;
    cached_d3d12_queue_ = nullptr;
    IUnknown* queues[1] = {queue};
    ComPtr<ID3D11Device> d11;
    ComPtr<ID3D11DeviceContext> ctx;
    HRESULT hr = D3D11On12CreateDevice(
        dev, D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, queues, 1, 0, &d11,
        &ctx, nullptr);
    if (FAILED(hr) || !d11 || !ctx) {
      return false;
    }
    ComPtr<ID3D11On12Device> on12;
    hr = d11.As(&on12);
    if (FAILED(hr) || !on12) {
      return false;
    }
    ComPtr<ID3D12Fence> fence;
    hr = dev->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence));
    HANDLE fence_event =
        SUCCEEDED(hr) ? CreateEventW(nullptr, FALSE, FALSE, nullptr) : nullptr;
    d3d11_device_ = std::move(d11);
    d3d11_ctx_ = std::move(ctx);
    d3d11on12_ = std::move(on12);
    if (fence && fence_event != nullptr) {
      fence_ = std::move(fence);
      fence_event_ = fence_event;
    } else if (fence_event != nullptr) {
      CloseHandle(fence_event);
    }
    cached_d3d12_dev_ = dev;
    cached_d3d12_queue_ = queue;
    return true;
  }

  // Reuse a single persistent DXGI shared texture per (w, h) so Flutter ANGLE
  // caches one EGLSurface instead of destroying/recreating surfaces every frame.
  struct SharedEntry {
    size_t w = 0;
    size_t h = 0;
    ComPtr<ID3D11Texture2D> tex;
    HANDLE handle = nullptr;
  };

  SharedEntry* EnsureSharedSurface(size_t w, size_t h) {
    for (auto& e : gpu_cache_) {
      if (e.w == w && e.h == h && e.tex && e.handle != nullptr) {
        return &e;
      }
    }
    // Bound VRAM cache to at most 2 entries, evicting the oldest non-active size.
    if (gpu_cache_.size() >= 2) {
      std::lock_guard<std::mutex> lock(mtx_);
      for (auto it = gpu_cache_.begin(); it != gpu_cache_.end();) {
        if (it->handle != active_handle_) {
          it = gpu_cache_.erase(it);
        } else {
          ++it;
        }
      }
    }
    D3D11_TEXTURE2D_DESC desc{};
    desc.Width = static_cast<UINT>(w);
    desc.Height = static_cast<UINT>(h);
    desc.MipLevels = 1;
    desc.ArraySize = 1;
    desc.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
    desc.SampleDesc.Count = 1;
    desc.Usage = D3D11_USAGE_DEFAULT;
    desc.BindFlags = D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET;
    desc.MiscFlags = D3D11_RESOURCE_MISC_SHARED;

    ComPtr<ID3D11Texture2D> tex;
    HRESULT hr = d3d11_device_->CreateTexture2D(&desc, nullptr, &tex);
    if (FAILED(hr) || !tex) {
      return nullptr;
    }
    ComPtr<IDXGIResource> dxgi_res;
    hr = tex.As(&dxgi_res);
    if (FAILED(hr) || !dxgi_res) {
      return nullptr;
    }
    HANDLE handle = nullptr;
    hr = dxgi_res->GetSharedHandle(&handle);
    if (FAILED(hr) || handle == nullptr) {
      return nullptr;
    }
    SharedEntry entry;
    entry.w = w;
    entry.h = h;
    entry.tex = std::move(tex);
    entry.handle = handle;
    gpu_cache_.push_back(std::move(entry));
    return &gpu_cache_.back();
  }

  bool EnsureWrappedSource(ID3D12Resource* res, size_t w, size_t h) {
    if (wrapped_src_ && cached_d3d12_res_ == res &&
        wrapped_dims_.first == w && wrapped_dims_.second == h) {
      return true;
    }
    if (wrapped_src_) {
      wrapped_src_.Reset();
      if (d3d11_ctx_) {
        d3d11_ctx_->Flush();
      }
    }
    cached_d3d12_res_ = nullptr;
    wrapped_dims_ = {0, 0};
    D3D11_RESOURCE_FLAGS flags{};
    ComPtr<ID3D11Resource> wrapped;
    // wgpu leaves the offscreen post-process target in RENDER_TARGET state.
    HRESULT hr = d3d11on12_->CreateWrappedResource(
        res, &flags, D3D12_RESOURCE_STATE_RENDER_TARGET,
        D3D12_RESOURCE_STATE_RENDER_TARGET, IID_PPV_ARGS(&wrapped));
    if (FAILED(hr) || !wrapped) {
      return false;
    }
    wrapped_src_ = std::move(wrapped);
    cached_d3d12_res_ = res;
    wrapped_dims_ = {w, h};
    return true;
  }

  static int32_t PresentD3D12(void* ctx, void* d3d12_device, void* d3d12_queue,
                              void* d3d12_resource, size_t w, size_t h) {
    auto* self = static_cast<AxisTextureBridge*>(ctx);
    if (!d3d12_device || !d3d12_queue || !d3d12_resource || w == 0 || h == 0) {
      return 0;
    }
    std::lock_guard<std::mutex> wlock(self->write_mtx_);
    if (self->gpu_texture_id_ < 0) {
      return 0;
    }
    auto* dev = static_cast<ID3D12Device*>(d3d12_device);
    auto* queue = static_cast<ID3D12CommandQueue*>(d3d12_queue);
    auto* res = static_cast<ID3D12Resource*>(d3d12_resource);
    if (!self->EnsureD3D11On12(dev, queue)) {
      return 0;
    }
    if (self->d3d11_device_->GetDeviceRemovedReason() != S_OK) {
      return 0;
    }
    if (!self->EnsureWrappedSource(res, w, h)) {
      return 0;
    }
    SharedEntry* dst = self->EnsureSharedSurface(w, h);
    if (!dst) {
      return 0;
    }

    {
      ID3D11Resource* raw_wrapped = self->wrapped_src_.Get();
      self->d3d11on12_->AcquireWrappedResources(&raw_wrapped, 1);
      self->d3d11_ctx_->CopyResource(dst->tex.Get(), raw_wrapped);
      self->d3d11on12_->ReleaseWrappedResources(&raw_wrapped, 1);
      self->d3d11_ctx_->Flush();
    }
    // Wait until the D3D12 queue completes CopyResource into the shared DXGI
    // surface so Flutter's separate ANGLE D3D11 device never samples a half-
    // copied or freshly-cleared texture.
    if (self->fence_ && self->fence_event_ != nullptr) {
      const uint64_t val = ++self->fence_value_;
      if (SUCCEEDED(queue->Signal(self->fence_.Get(), val)) &&
          self->fence_->GetCompletedValue() < val) {
        self->fence_->SetEventOnCompletion(val, self->fence_event_);
        WaitForSingleObject(self->fence_event_, 2000);
      }
    }

    FlutterDesktopTextureRegistrarRef reg = nullptr;
    int64_t id = -1;
    {
      std::lock_guard<std::mutex> lock(self->mtx_);
      self->active_handle_ = dst->handle;
      self->active_dims_ = {w, h};
      reg = self->registrar_;
      id = self->gpu_texture_id_;
    }
    if (reg != nullptr && id >= 0) {
      FlutterDesktopTextureRegistrarMarkExternalTextureFrameAvailable(reg, id);
      return 1;
    }
    return 0;
  }

  static const FlutterDesktopGpuSurfaceDescriptor* ObtainGpuSurface(
      size_t /*width*/, size_t /*height*/, void* user_data) {
    auto* self = static_cast<AxisTextureBridge*>(user_data);
    std::lock_guard<std::mutex> lock(self->mtx_);
    if (self->active_handle_ == nullptr || self->active_dims_.first == 0 ||
        self->active_dims_.second == 0) {
      return nullptr;
    }
    self->gpu_desc_.struct_size = sizeof(FlutterDesktopGpuSurfaceDescriptor);
    self->gpu_desc_.handle = self->active_handle_;
    self->gpu_desc_.width = self->active_dims_.first;
    self->gpu_desc_.height = self->active_dims_.second;
    self->gpu_desc_.visible_width = self->active_dims_.first;
    self->gpu_desc_.visible_height = self->active_dims_.second;
    self->gpu_desc_.format = kFlutterDesktopPixelFormatBGRA8888;
    self->gpu_desc_.release_callback = nullptr;
    self->gpu_desc_.release_context = nullptr;
    return &self->gpu_desc_;
  }

  static uint8_t* AcquirePixel(void* ctx, size_t w, size_t h) {
    auto* self = static_cast<AxisTextureBridge*>(ctx);
    const size_t bytes = w * h * 4;
    auto& buf = self->bufs_[self->write_idx_];
    if (buf.size() != bytes) {
      buf.resize(bytes);
    }
    return buf.data();
  }

  static void PresentPixel(void* ctx, size_t w, size_t h) {
    auto* self = static_cast<AxisTextureBridge*>(ctx);
    FlutterDesktopTextureRegistrarRef reg = nullptr;
    int64_t id = -1;
    {
      std::lock_guard<std::mutex> lock(self->mtx_);
      self->dims_[self->write_idx_] = {w, h};
      std::swap(self->write_idx_, self->ready_idx_);
      self->ready_fresh_ = true;
      reg = self->registrar_;
      id = self->pixel_texture_id_;
    }
    if (reg != nullptr && id >= 0) {
      FlutterDesktopTextureRegistrarMarkExternalTextureFrameAvailable(reg, id);
    }
  }

  static const FlutterDesktopPixelBuffer* CopyPixelBuffer(size_t /*width*/,
                                                          size_t /*height*/,
                                                          void* user_data) {
    auto* self = static_cast<AxisTextureBridge*>(user_data);
    std::lock_guard<std::mutex> lock(self->mtx_);
    if (self->ready_fresh_ && !self->reading_) {
      std::swap(self->display_idx_, self->ready_idx_);
      self->ready_fresh_ = false;
      self->has_display_ = true;
    }
    if (!self->has_display_) {
      return nullptr;
    }
    const auto& dims = self->dims_[self->display_idx_];
    const auto& buf = self->bufs_[self->display_idx_];
    if (dims.first == 0 || dims.second == 0 ||
        buf.size() < dims.first * dims.second * 4) {
      return nullptr;
    }
    self->reading_ = true;
    self->pixel_buffer_.buffer = buf.data();
    self->pixel_buffer_.width = dims.first;
    self->pixel_buffer_.height = dims.second;
    self->pixel_buffer_.release_callback = &AxisTextureBridge::ReleasePixel;
    self->pixel_buffer_.release_context = self;
    return &self->pixel_buffer_;
  }

  static void ReleasePixel(void* release_context) {
    auto* self = static_cast<AxisTextureBridge*>(release_context);
    std::lock_guard<std::mutex> lock(self->mtx_);
    self->reading_ = false;
  }

  FlutterDesktopTextureRegistrarRef registrar_ = nullptr;
  int64_t gpu_texture_id_ = -1;
  int64_t pixel_texture_id_ = -1;
  std::mutex write_mtx_;
  std::mutex mtx_;

  // DXGI / D3D11On12 persistent shared GPU surface cache (1 handle per size).
  ID3D12Device* cached_d3d12_dev_ = nullptr;
  ID3D12CommandQueue* cached_d3d12_queue_ = nullptr;
  ID3D12Resource* cached_d3d12_res_ = nullptr;
  std::pair<size_t, size_t> wrapped_dims_ = {0, 0};
  ComPtr<ID3D11Device> d3d11_device_;
  ComPtr<ID3D11DeviceContext> d3d11_ctx_;
  ComPtr<ID3D11On12Device> d3d11on12_;
  ComPtr<ID3D11Resource> wrapped_src_;
  ComPtr<ID3D12Fence> fence_;
  HANDLE fence_event_ = nullptr;
  uint64_t fence_value_ = 0;
  std::vector<SharedEntry> gpu_cache_;
  HANDLE active_handle_ = nullptr;
  std::pair<size_t, size_t> active_dims_ = {0, 0};
  FlutterDesktopGpuSurfaceDescriptor gpu_desc_{};

  // Fallback triple-buffered CPU pixel buffers.
  std::vector<uint8_t> bufs_[3];
  std::pair<size_t, size_t> dims_[3] = {{0, 0}, {0, 0}, {0, 0}};
  int write_idx_ = 0;
  int ready_idx_ = 1;
  int display_idx_ = 2;
  bool ready_fresh_ = false;
  bool has_display_ = false;
  bool reading_ = false;
  FlutterDesktopPixelBuffer pixel_buffer_{};

  AxisTextureSink sink_{};
};

FlutterWindow::FlutterWindow(const flutter::DartProject& project)
    : project_(project) {}

FlutterWindow::~FlutterWindow() {}

bool FlutterWindow::OnCreate() {
  if (!Win32Window::OnCreate()) {
    return false;
  }

  RECT frame = GetClientArea();

  // The size here must match the window dimensions to avoid unnecessary surface
  // creation / destruction in the startup path.
  flutter_controller_ = std::make_unique<flutter::FlutterViewController>(
      frame.right - frame.left, frame.bottom - frame.top, project_);
  // Ensure that basic setup of the controller was successful.
  if (!flutter_controller_->engine() || !flutter_controller_->view()) {
    return false;
  }
  RegisterPlugins(flutter_controller_->engine());

  // Register a persistent triple-buffered DXGI GPU surface + pixel fallback
  // channel so the Rust renderer presents straight to Flutter with zero copies.
  FlutterDesktopPluginRegistrarRef plugin_registrar =
      flutter_controller_->engine()->GetRegistrarForPlugin("AxisPrintTexture");
  FlutterDesktopTextureRegistrarRef texture_registrar =
      FlutterDesktopRegistrarGetTextureRegistrar(plugin_registrar);
  texture_channel_ =
      std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          flutter_controller_->engine()->messenger(), "axis_print/texture",
          &flutter::StandardMethodCodec::GetInstance());
  texture_channel_->SetMethodCallHandler(
      [this, texture_registrar](
          const flutter::MethodCall<flutter::EncodableValue>& call,
          std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>>
              result) {
        if (call.method_name() == "create") {
          if (!axis_texture_ && texture_registrar != nullptr) {
            axis_texture_ =
                std::make_unique<AxisTextureBridge>(texture_registrar);
          }
          if (axis_texture_ && (axis_texture_->gpu_texture_id() >= 0 ||
                                axis_texture_->pixel_texture_id() >= 0)) {
            flutter::EncodableMap reply;
            reply[flutter::EncodableValue("gpuId")] =
                flutter::EncodableValue(axis_texture_->gpu_texture_id());
            reply[flutter::EncodableValue("id")] =
                flutter::EncodableValue(axis_texture_->pixel_texture_id());
            reply[flutter::EncodableValue("sink")] =
                flutter::EncodableValue(axis_texture_->sink_address());
            result->Success(flutter::EncodableValue(reply));
          } else {
            result->Error("unavailable", "Texture registrar unavailable");
          }
        } else {
          result->NotImplemented();
        }
      });

  SetChildContent(flutter_controller_->view()->GetNativeWindow());
  DragAcceptFiles(GetHandle(), TRUE);

  flutter_controller_->engine()->SetNextFrameCallback([&]() {
    this->Show();
  });

  // Flutter can complete the first frame before the "show window" callback is
  // registered. The following call ensures a frame is pending to ensure the
  // window is shown. It is a no-op if the first frame hasn't completed yet.
  flutter_controller_->ForceRedraw();

  return true;
}

void FlutterWindow::OnDestroy() {
  if (texture_channel_) {
    texture_channel_->SetMethodCallHandler(nullptr);
    texture_channel_.reset();
  }
  if (axis_texture_) {
    axis_texture_->Detach();
  }
  if (flutter_controller_) {
    flutter_controller_ = nullptr;
  }
  axis_texture_.reset();

  Win32Window::OnDestroy();
}

LRESULT
FlutterWindow::MessageHandler(HWND hwnd, UINT const message,
                              WPARAM const wparam,
                              LPARAM const lparam) noexcept {
  // Give Flutter, including plugins, an opportunity to handle window messages.
  if (flutter_controller_) {
    std::optional<LRESULT> result =
        flutter_controller_->HandleTopLevelWindowProc(hwnd, message, wparam,
                                                      lparam);
    if (result) {
      return *result;
    }
  }

  switch (message) {
    case WM_DROPFILES: {
      HDROP hdrop = reinterpret_cast<HDROP>(wparam);
      UINT count = DragQueryFileW(hdrop, 0xFFFFFFFF, nullptr, 0);
      if (count > 0 && texture_channel_) {
        UINT chars = DragQueryFileW(hdrop, 0, nullptr, 0);
        if (chars > 0) {
          std::wstring wpath(chars + 1, L'\0');
          DragQueryFileW(hdrop, 0, wpath.data(), chars + 1);
          int utf8_len = WideCharToMultiByte(CP_UTF8, 0, wpath.c_str(), -1,
                                             nullptr, 0, nullptr, nullptr);
          if (utf8_len > 1) {
            std::string path(static_cast<size_t>(utf8_len - 1), '\0');
            WideCharToMultiByte(CP_UTF8, 0, wpath.c_str(), -1, path.data(),
                                utf8_len, nullptr, nullptr);
            texture_channel_->InvokeMethod(
                "fileDropped",
                std::make_unique<flutter::EncodableValue>(path));
          }
        }
      }
      DragFinish(hdrop);
      return 0;
    }
    case WM_FONTCHANGE:
      flutter_controller_->engine()->ReloadSystemFonts();
      break;
  }

  return Win32Window::MessageHandler(hwnd, message, wparam, lparam);
}
