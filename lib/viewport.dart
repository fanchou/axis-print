import 'dart:math' as math;
import 'dart:ui' show Size;

/// The native RGBA readback requires a 256-byte row pitch.
/// The size of the render target never depends on camera magnification.
(int, int) frameSize(Size size, {required bool moving, required bool playing}) {
  final aspect = size.width / size.height;
  final scale = moving
      ? 1.0
      : playing
      ? 1.125
      : 1.75;
  final budget = moving
      ? 1050000
      : playing
      ? 1620000
      : 3950000;
  final limit = math.min(
    3456.0,
    math.min(math.sqrt(budget * aspect), 3000 * aspect),
  );
  final units = math.min(
    (size.width * scale / 64).round(),
    (limit / 64).floor(),
  );
  final w = units.clamp(1, 54) * 64;
  return (w, (w / aspect).round().clamp(1, 3000));
}

/// Constant crisp render-target size for zero-readback DXGI GPU surfaces so
/// zooming, orbiting, and playback never trigger render-target reallocations
/// or ANGLE EGLSurface handle swaps.
(int, int) gpuFrameSize(Size size) {
  final aspect = size.width / size.height;
  const scale = 1.5;
  const budget = 2600000;
  final limit = math.min(
    3456.0,
    math.min(math.sqrt(budget * aspect), 3000 * aspect),
  );
  final units = math.min(
    (size.width * scale / 64).round(),
    (limit / 64).floor(),
  );
  final w = units.clamp(1, 54) * 64;
  return (w, (w / aspect).round().clamp(1, 3000));
}

double zoomBy(double zoom, double factor) => (zoom * factor).clamp(.18, 15.0);
