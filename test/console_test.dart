import 'package:axis_print/main.dart';
import 'package:axis_print/viewport.dart';
import 'package:axis_print/handbook.dart';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('apple and camera controls', () {
    expect(samples[4], '三色苹果');
    double zoom = 1;
    for (int i = 0; i < 40; i++) {
      zoom = zoomBy(zoom, 1.2);
    }
    expect(zoom, 15);
    for (int i = 0; i < 40; i++) {
      zoom = zoomBy(zoom, 1 / 1.2);
    }
    expect(zoom, .18);
    for (final size in [
      const Size(1075, 657),
      const Size(3091, 1205),
      const Size(3840, 2160),
    ]) {
      final (w, h) = frameSize(size, moving: true, playing: false);
      expect(w % 64, 0);
      expect(w * h, lessThan(1052000));
      final (a, b) = frameSize(size, moving: false, playing: false);
      expect(a * b, greaterThan(w * h));
      expect(a * b, lessThan(3952000));
      expect((w / h - a / b).abs(), lessThan(.01));
      final (gw, gh) = gpuFrameSize(size);
      expect(gw % 64, 0);
      expect(gw * gh, lessThan(2602000));
      expect((gw / gh - size.width / size.height).abs(), lessThan(.02));
    }
  });
  test('duration and process units', () {
    expect(clock(3661.8), '01:01:01');
    expect(clock(360000), '100:00:00');
    expect(fmt(0.40000000596), '0.4');
    expect(views.length, 7);
    expect(sections.length, 5);
    expect(sections['常见问题']!.length, 10);
  });
  testWidgets('local guide navigation', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (c) => Scaffold(
            body: TextButton(
              onPressed: () => handbook(c),
              child: const Text('help'),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.text('help'));
    await tester.pumpAndSettle();
    for (final key in sections.keys) {
      await tester.tap(find.text(key));
      await tester.pumpAndSettle();
      expect(find.text(sections[key]!.keys.first), findsOneWidget);
    }
  });
}
