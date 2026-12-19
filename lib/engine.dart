import 'dart:async';
import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:isolate';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;
import 'package:ffi/ffi.dart';

typedef Json = Map<String, dynamic>;
typedef _Call =
    Pointer<Utf8> Function(Pointer<Void>, Pointer<Utf8>, Pointer<Uint8>);
typedef _CallSink =
    Pointer<Utf8> Function(Pointer<Void>, Pointer<Utf8>, Pointer<Void>);

DynamicLibrary _openEngineLibrary() {
  final exeDir = File(Platform.resolvedExecutable).parent.path;
  if (Platform.isMacOS) {
    for (final path in [
      '$exeDir/../Frameworks/libaxis_print_engine.dylib',
      '$exeDir/libaxis_print_engine.dylib',
      'libaxis_print_engine.dylib',
    ]) {
      if (!path.contains('/') || File(path).existsSync()) {
        return DynamicLibrary.open(path);
      }
    }
    return DynamicLibrary.open('libaxis_print_engine.dylib');
  }
  if (Platform.isLinux) {
    for (final path in [
      '$exeDir/lib/libaxis_print_engine.so',
      '$exeDir/libaxis_print_engine.so',
      'libaxis_print_engine.so',
    ]) {
      if (!path.contains('/') || File(path).existsSync()) {
        return DynamicLibrary.open(path);
      }
    }
    return DynamicLibrary.open('libaxis_print_engine.so');
  }
  return DynamicLibrary.open('$exeDir/axis_print_engine.dll');
}

void _worker((SendPort, SendPort) init) {
  final (port, replyPort) = init;
  final receive = ReceivePort();
  try {
    final dll = _openEngineLibrary();
    final request = dll.lookupFunction<_Call, _Call>('print_request');
    final requestSink = dll.lookupFunction<_CallSink, _CallSink>(
      'print_request_sink',
    );
    final free = dll
        .lookupFunction<
          Void Function(Pointer<Utf8>),
          void Function(Pointer<Utf8>)
        >('print_free');
    final destroy = dll
        .lookupFunction<
          Void Function(Pointer<Void>),
          void Function(Pointer<Void>)
        >('print_destroy');
    final engine = dll
        .lookupFunction<Pointer<Void> Function(), Pointer<Void> Function()>(
          'print_create',
        )();
    port.send(receive.sendPort);
    Pointer<Uint8> pixels = nullptr;
    int capacity = 0;
    receive.listen((msg) {
      if (msg == null) {
        if (capacity > 0) calloc.free(pixels);
        destroy(engine);
        receive.close();
        return;
      }
      final (int id, Json q) = msg as (int, Json);
      try {
        final int sinkAddr = (q['sink'] as int?) ?? 0;
        if (sinkAddr != 0 && q['op'] == 'draw') {
          final payload = Map<String, dynamic>.of(q)..remove('sink');
          final str = jsonEncode(payload).toNativeUtf8();
          final result = requestSink(
            engine,
            str,
            Pointer<Void>.fromAddress(sinkAddr),
          );
          malloc.free(str);
          final text = result.toDartString();
          free(result);
          final Json data = jsonDecode(text);
          if (data['error'] == null) {
            data['presented'] = true;
          }
          replyPort.send((id, data));
          return;
        }
        final int length = (q['w'] ?? 0) * (q['h'] ?? 0) * 4;
        if (length > capacity) {
          final next = calloc<Uint8>(length);
          if (capacity > 0) calloc.free(pixels);
          pixels = next;
          capacity = length;
        }
        final str = jsonEncode(q).toNativeUtf8();
        final result = request(engine, str, pixels);
        malloc.free(str);
        final text = result.toDartString();
        free(result);
        final Json data = jsonDecode(text);
        if (length > 0 && data['error'] == null) {
          data['pixels'] = TransferableTypedData.fromList([
            pixels.asTypedList(length),
          ]);
        }
        replyPort.send((id, data));
      } catch (e) {
        replyPort.send((id, {'error': '$e'}));
      }
    });
  } catch (e) {
    port.send('$e');
    receive.close();
  }
}

class Engine {
  final _exit = ReceivePort();
  final _replies = ReceivePort();
  final _done = Completer<void>();
  bool _closed = false;
  bool _lost = false;
  int _seq = 0;
  final _inFlight = <int, Completer<Json>>{};
  late final Future<SendPort> _port = _start();

  void _fail(Object error) {
    _lost = true;
    for (final e in _inFlight.values) {
      if (!e.isCompleted) e.completeError(error);
    }
    _inFlight.clear();
  }

  Future<SendPort> _start() async {
    final receive = ReceivePort();
    _replies.listen((msg) {
      final (int id, Json data) = msg as (int, Json);
      final pending = _inFlight.remove(id);
      if (pending != null && !pending.isCompleted) {
        pending.complete(data);
      }
    });
    _exit.listen((_) {
      _fail(StateError('仿真线程已退出'));
      _exit.close();
      _replies.close();
      if (!_done.isCompleted) _done.complete();
    });
    await Isolate.spawn(
      _worker,
      (receive.sendPort, _replies.sendPort),
      onExit: _exit.sendPort,
      onError: _exit.sendPort,
    );
    try {
      final p = await receive.first.timeout(const Duration(seconds: 5));
      if (p is String) throw Exception(p);
      return p;
    } finally {
      receive.close();
    }
  }

  Future<Json> call(Json q) async {
    final port = await _port;
    if (_closed || _lost) throw StateError('仿真线程不可用');
    final id = ++_seq;
    final pending = Completer<Json>();
    _inFlight[id] = pending;
    port.send((id, q));
    final Json result;
    try {
      result = await pending.future.timeout(
        Duration(seconds: q['op'] == 'draw' ? 4 : 90),
      );
    } finally {
      _inFlight.remove(id);
    }
    if (result['error'] != null) throw Exception(result['error']);
    if (result.containsKey('pixels')) {
      final Uint8List bytes = result
          .remove('pixels')
          .materialize()
          .asUint8List();
      // Propagate decode failures so the render loop can always clear busy.
      var expired = false;
      final decoded = _decode(bytes, q).then((image) {
        if (expired || _closed) {
          image.dispose();
          throw StateError('已取消画面');
        }
        return image;
      });
      result['image'] = await decoded.timeout(
        const Duration(seconds: 3),
        onTimeout: () {
          expired = true;
          throw TimeoutException('画面解码超时');
        },
      );
    }
    return result;
  }

  Future<ui.Image> _decode(Uint8List bytes, Json q) async {
    final buffer = await ui.ImmutableBuffer.fromUint8List(bytes);
    try {
      final descriptor = ui.ImageDescriptor.raw(
        buffer,
        width: q['w'],
        height: q['h'],
        pixelFormat: ui.PixelFormat.rgba8888,
      );
      try {
        final codec = await descriptor.instantiateCodec();
        try {
          return (await codec.getNextFrame()).image;
        } finally {
          codec.dispose();
        }
      } finally {
        descriptor.dispose();
      }
    } finally {
      buffer.dispose();
    }
  }

  void dispose() {
    if (_closed) return;
    _closed = true;
    _fail(StateError('任务已取消'));
    _port.then(
      (p) => p.send(null),
      onError: (Object _) {
        _exit.close();
        _replies.close();
        if (!_done.isCompleted) _done.complete();
      },
    );
  }

  /// Dispose the worker isolate and wait for its native Engine (and GPU pool
  /// slot) to be released so the next Engine can immediately reuse the GPU.
  Future<void> disposeAndWait() async {
    dispose();
    try {
      await _done.future.timeout(const Duration(seconds: 2));
    } catch (_) {}
  }
}

/// Retry the same simulation interval once. Only the raster settings change.
Future<Json> drawFrame(
  Future<Json> Function(Json) send,
  Json request,
  bool Function() stillCurrent,
  void Function() onRetry,
) async {
  try {
    return await send(request);
  } on TimeoutException {
    if (!stillCurrent()) rethrow;
    final int w = request['w'], h = request['h'];
    final width = math.max(1, w ~/ 128) * 64;
    final height = math.max(1, (h * width / w).round());
    final Json camera = request['camera'];
    onRetry();
    return send({
      ...request,
      'w': width,
      'h': height,
      'camera': {
        ...camera,
        'fast': true,
        'pixels': math.min(camera['pixels'] as double, height.toDouble()),
      },
    });
  }
}
