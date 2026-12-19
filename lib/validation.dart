part of 'main.dart';

// Opt-in Windows release smoke test. Exercises the same ticker, camera,
// isolate and decoder as interactive playback.
extension _AppleRun on _ConsoleState {
  Future<void> printApple() async {
    final dir = File(Platform.resolvedExecutable).parent;
    final log = <String>[];
    Future<void> settle() async {
      final start = watch.elapsedMilliseconds;
      while (dirty || busy || loading || refineAt != 0) {
        await WidgetsBinding.instance.endOfFrame;
        if (watch.elapsedMilliseconds - start > 8000) throw StateError('画面未响应');
      }
      if (error.isNotEmpty) throw StateError(error);
      await WidgetsBinding.instance.endOfFrame;
    }

    Future<void> screenshot(String name) async {
      await WidgetsBinding.instance.endOfFrame;
      final frame =
          await (key.currentContext!.findRenderObject()
                  as RenderRepaintBoundary)
              .toImage();
      final data = await frame.toByteData(format: ui.ImageByteFormat.png);
      frame.dispose();
      await File(
        '${dir.path}/$name.png',
      ).writeAsBytes(data!.buffer.asUint8List());
    }

    try {
      await settle();
      for (final n in [4, 0, 2]) {
        view(n);
        await settle();
        for (final factor in [1.2, 1 / 1.2]) {
          final start = watch.elapsedMilliseconds;
          final frames = <int>{};
          for (int i = 0; i < 26; i++) {
            magnify(factor);
            await Future<void>.delayed(const Duration(milliseconds: 18));
            if (hasFrame) frames.add(frameCount);
          }
          await settle();
          if (frames.length < 3 ||
              (zoom - (factor > 1 ? 15 : .18)).abs() > 0.001) {
            throw StateError('缩放失败 $n $zoom');
          }
          log.add(
            'view $n zoom $zoom updated ${frames.length} frames in ${watch.elapsedMilliseconds - start} ms',
          );
          if (n == 4 && factor > 1) await screenshot('apple-zoom');
        }
      }
      view(0);
      jump(t: 0);
      await settle();
      clockwork!.follow = 0;
      rate = 512;
      play();
      int prev = -1, updates = 0;
      final started = watch.elapsedMilliseconds;
      bool saved = false;
      while (playing) {
        await WidgetsBinding.instance.endOfFrame;
        if (watch.elapsedMilliseconds - started > 40000) {
          throw StateError('播放超时');
        }
        final int line = state['i'];
        if (line != prev) {
          updates++;
          prev = line;
        }
        if (time > total * .25 && time < total * .38) {
          magnify(1.018);
        } else if (time >= total * .38 && zoom != 1) {
          view(0);
        }
        if (!saved && time > total * .42) {
          saved = true;
          await screenshot('apple-printing');
        }
      }
      await settle();
      if (updates < 10 ||
          state['time'] < total ||
          state['layer'] != info['layers'] ||
          info['count'] != 0) {
        throw StateError('未完成打印 $state');
      }
      log.add(
        'completed ${state["layer"]} layers in $updates updates, simulated ${state["time"]} seconds, ${info["count"]} warnings',
      );
      view(4);
      pitch = .25;
      yaw = .4;
      zoom = 1.19;
      rate = 64;
      await settle();
      await screenshot('apple-complete');
      for (final item in {
        'project': 'aprint',
        'report': 'json',
        'code': 'gcode',
      }.entries) {
        await engine.call({
          'op': 'save',
          'kind': item.key,
          'path': '${dir.path}/apple.${item.value}',
          'time': time,
          'extra': extra,
          if (item.key == 'report') ...runContext,
        });
      }
      await File('${dir.path}/zoom.txt').writeAsString(log.join('\n'));
      exit(0);
    } catch (e, st) {
      await File('${dir.path}/zoom-error.txt').writeAsString('$e\n$st');
      exit(1);
    }
  }
}
