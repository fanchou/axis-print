import 'dart:typed_data';
import 'package:axis_print/main.dart';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  test('all previews and generated metadata bundled', () async {
    final rows = await readCatalog();
    expect(rows.length, 24);
    expect(samples.toSet().length, rows.length);
    for (final (n, m) in rows.indexed) {
      final bytes = await rootBundle.load('assets/gallery/$n.png');
      expect(bytes.lengthInBytes, greaterThan(20000));
      expect(m['layers'], greaterThan(0));
      expect(m['segments'], inInclusiveRange(1, 800000));
      expect(m['time'], greaterThan(0));
      expect(m['colors'].length, inInclusiveRange(1, 9));
      expect(m['pitch'], isA<double>());
      if (n >= 12) {
        expect(m['name'], samples[n]);
        final data = await rootBundle.load('assets/sculptures/${m['stl']}');
        expect(data.lengthInBytes, 84 + 50 * data.getUint32(80, Endian.little));
      }
    }
    expect(rows[11]['changes'], 1090);
  });
  for (final width in [1008.0, 1424.0]) {
    testWidgets('filter and choose both actions at width $width', (t) async {
      t.view.physicalSize = Size(width, width > 1200 ? 821 : 641);
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.resetPhysicalSize);
      addTearDown(t.view.resetDevicePixelRatio);
      final rows = (await t.runAsync(readCatalog))!;
      SampleChoice? result;
      await t.pumpWidget(
        MaterialApp(
          home: Builder(
            builder: (context) => Scaffold(
              body: TextButton(
                onPressed: () async {
                  result = await showDialog<SampleChoice>(
                    context: context,
                    builder: (_) => SampleLibrary(rows),
                  );
                },
                child: const Text('打开'),
              ),
            ),
          ),
        ),
      );
      await t.tap(find.text('打开'));
      await t.pumpAndSettle();
      expect(find.text('24 件'), findsOneWidget);
      await t.tap(find.text('Blender'));
      await t.pumpAndSettle();
      expect(find.text('12 件'), findsOneWidget);
      expect(find.text('Blender · STL'), findsOneWidget);
      expect(find.byKey(const ValueKey('model-14')), findsOneWidget);
      for (final group in ['建筑与地形', '生活与造型', '机械', '九色换头']) {
        await t.tap(find.text(group));
        await t.pumpAndSettle();
        expect(t.takeException(), isNull);
      }
      expect(find.text('3 件'), findsOneWidget);
      expect(find.byKey(const ValueKey('model-11')), findsOneWidget);
      expect(find.byKey(const ValueKey('model-5')), findsNothing);
      await t.tap(find.byKey(const ValueKey('model-10')));
      await t.pumpAndSettle();
      await t.tap(find.text('从头打印'));
      await t.pumpAndSettle();
      expect(result, (id: 10, print: true));
      await t.tap(find.text('打开'));
      await t.pumpAndSettle();
      await t.tap(find.text('机械'));
      await t.pumpAndSettle();
      await t.tap(find.byKey(const ValueKey('model-8')));
      await t.pumpAndSettle();
      await t.tap(find.text('查看成品'));
      await t.pumpAndSettle();
      expect(result, (id: 8, print: false));
      expect(t.takeException(), isNull);
    });
  }
}
