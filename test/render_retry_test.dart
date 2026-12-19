import 'dart:async';

import 'package:axis_print/engine.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  final request = <String, dynamic>{
    'op': 'draw',
    'w': 1088,
    'h': 612,
    'from': 2.1,
    'time': 2.4,
    'execution': true,
    'budget': List.filled(9, 100.0),
    'camera': {'view': 2, 'pixels': 512.0, 'fast': false},
  };
  test(
    'timeout retry preserves the same interval and material budget',
    () async {
      final sent = <Json>[];
      var retries = 0;
      final result = await drawFrame(
        (q) async {
          sent.add(q);
          if (sent.length == 1) throw TimeoutException('decode');
          return {'time': q['time']};
        },
        request,
        () => true,
        () => retries++,
      );
      expect(result['time'], 2.4);
      expect(retries, 1);
      expect(sent.first['camera']['fast'], false);
      expect(sent.last, {
        ...request,
        'w': 512,
        'h': 288,
        'camera': {'view': 2, 'pixels': 288.0, 'fast': true},
      });
    },
  );

  for (final current in [false, true]) {
    test('stale or repeated timeout is bounded, current=$current', () async {
      var attempts = 0;
      await expectLater(
        drawFrame(
          (q) async {
            attempts++;
            throw TimeoutException('draw');
          },
          request,
          () => current,
          () {},
        ),
        throwsA(isA<TimeoutException>()),
      );
      expect(attempts, current ? 2 : 1);
    });
  }
  test('does not retry a non-timeout error', () async {
    await expectLater(
      drawFrame(
        (q) async => throw StateError('worker'),
        request,
        () => true,
        () => fail('unexpected retry'),
      ),
      throwsStateError,
    );
  });
}
