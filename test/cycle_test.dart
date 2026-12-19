import 'package:axis_print/cycle.dart';
import 'package:flutter_test/flutter_test.dart';

CycleClock testClock() => CycleClock({
  'changes': [10.0, 16.0, 45.0],
  'routes': [
    [0, 1, 16.0],
    [1, 0, 22.0],
    [0, 1, 51.0],
  ],
  'total': 255.0,
  'programEnd': 60.0,
  'coolStart': 65.0,
});
void main() {
  test('512x does not skip first swaps or park', () {
    final c = testClock();
    expect(c.advance(0, .12, 512), 10);
    expect(c.advance(10, .1, 512), 10.2);
    expect(c.advance(15.98, .1, 512), 16);
    expect(c.current(16), 1);
    expect(c.current(22), isNull);
    expect(c.advance(22, .12, 512), 60);
    expect(c.advance(60, .12, 512), 60.24);
    expect(c.advance(64.9, .1, 512), 65);
    expect(c.advance(240, .12, 512), 255);
  });
  test('each pair or full speed', () {
    final c = testClock()..follow = 2;
    expect(c.advance(22, .12, 512), 45);
    c.follow = 0;
    expect(c.advance(22, .12, 512), closeTo(83.44, .00001));
    expect(c.track(1), isFalse);
  });
  test(
    'manual replay remains within one exchange and preserves return point',
    () {
      final c = testClock()..follow = 0;
      expect(c.begin(0, 255), 10);
      expect(c.track(0), isTrue);
      expect(c.current(c.advance(15.99, .1, 512)), 0);
      expect(c.demoDone, isTrue);
      expect(c.begin(2, 16), 45);
      expect(c.demoDone, isFalse);
      expect(c.resume, 255);
      c.release();
      expect(c.track(2), isFalse);
    },
  );
}
