import 'dart:math' as math;

/// A single clock for scheduled changes, scrubbing and one-shot replay.
/// Work is logarithmic in the number of exchanges even on a long print.
class CycleClock {
  final List<double> start;
  final List<dynamic> routes;
  final Set<int> highlights = {};
  final double total, programEnd, coolStart;
  int follow = 1; // Off, first occurrence of each tool pair, every exchange
  int? demo;
  double resume = 0;
  bool demoDone = false;
  CycleClock(Map<String, dynamic> info)
    : start = List<double>.from(info['changes']),
      routes = info['routes'],
      total = info['total'],
      programEnd = info['programEnd'],
      coolStart = info['coolStart'] {
    final seen = <int>{};
    for (int i = 0; i < routes.length; i++) {
      if (seen.add(routes[i][0] * 9 + routes[i][1])) highlights.add(i);
    }
  }
  double end(int index) => routes[index][2];
  int next(double time) {
    int lo = 0, hi = start.length;
    while (lo < hi) {
      final mid = (lo + hi) ~/ 2;
      if (end(mid) <= time) {
        lo = mid + 1;
      } else {
        hi = mid;
      }
    }
    return lo;
  }

  int? current(double time) {
    final i = next(time);
    return i < start.length && start[i] <= time ? i : null;
  }

  bool track(int i) =>
      demo == i || follow == 2 || follow == 1 && highlights.contains(i);
  double begin(int i, double time) {
    if (demo == null) resume = time;
    demo = i;
    demoDone = false;
    return start[i];
  }

  void release() {
    demo = null;
    demoDone = false;
  }

  double advance(double time, double dt, double rate) {
    final limit = demo;
    if (limit != null) {
      final stop = end(limit) - 0.00001;
      demoDone = time + dt >= stop;
      return math.min(stop, time + dt);
    }
    final i = next(time);
    if (i < start.length && start[i] <= time && track(i)) {
      return math.min(end(i), time + dt * math.min(2.0, rate));
    }
    if (follow != 0 && time >= programEnd && time < coolStart) {
      return math.min(coolStart, time + dt * math.min(2.0, rate));
    }
    final target = math.min(total, time + dt * rate);
    if (follow != 0) {
      for (int k = i; k < start.length && start[k] < target; k++) {
        if (track(k)) return start[k];
      }
      if (time < programEnd && target >= programEnd) return programEnd;
    }
    return target;
  }
}
