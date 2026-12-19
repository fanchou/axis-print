part of 'main.dart';

// Runs only on explicit request. Keep the desktop semantics bridge enabled.
extension _Stress on _ConsoleState {
  Future<void> stress() async {
    final dir = File(Platform.resolvedExecutable).parent.path;
    final results = <Json>[];
    final errors = <String>[];
    FlutterError.onError = (e) {
      errors.add(e.toString());
      FlutterError.presentError(e);
    };
    final start = watch.elapsedMilliseconds;
    int elapsed() => watch.elapsedMilliseconds - start;
    void check(bool ok, String what) {
      if (!ok) throw StateError('$what / $phase / $error / $fault');
    }

    Future<void> until(bool Function() done, {int max = 9000}) async {
      final from = elapsed();
      do {
        await WidgetsBinding.instance.endOfFrame;
        check(elapsed() - from < max, '画面超时');
        check(error.isEmpty && errors.isEmpty, '界面异常 $errors');
      } while (!done());
    }

    Future<void> settle() =>
        until(() => !busy && !writing && !loading && !dirty && refineAt == 0);
    Future<void> captureFrame(String name, {GlobalKey? boundary}) async {
      await WidgetsBinding.instance.endOfFrame;
      final img =
          await ((boundary ?? key).currentContext!.findRenderObject()
                  as RenderRepaintBoundary)
              .toImage();
      final bytes = await img.toByteData(format: ui.ImageByteFormat.png);
      img.dispose();
      await File('$dir/$name.png').writeAsBytes(bytes!.buffer.asUint8List());
    }

    Future<void> record(Json entry) async {
      results.add({
        ...entry,
        'elapsedMs': elapsed(),
        'frames': frameCount,
        'renderRetries': renderRetries,
      });
      await File(
        '$dir/stress.json',
      ).writeAsString(const JsonEncoder.withIndent('  ').convert(results));
    }

    try {
      await settle();
      if (widget.args.contains('--sculptures-only')) {
        final rows = await catalog;
        lastSelection = _sculptures.first;
        final modal = library();
        await until(() => libraryKey.currentContext != null);
        await Future<void>.delayed(const Duration(milliseconds: 500));
        await captureFrame('blender-gallery', boundary: libraryKey);
        if (!mounted) return;
        Navigator.pop(context);
        await modal;
        rate = 512;
        for (final id in _sculptures) {
          await sample(id, startPrint: false);
          await settle();
          check(
            info['isStl'] &&
                info['name'] == samples[id] &&
                atEnd &&
                info['layers'] == rows[id]['layers'] &&
                info['segments'] == rows[id]['segments'] &&
                !completed &&
                info['count'] == 0,
            'STL 预览错误 $id',
          );
          await captureFrame('exhibit-$id');
          if (id == 23) {
            final frozen = (
              time,
              through,
              info['usage'].toString(),
              info['segments'],
            );
            for (final mode in [0, 2, 1]) {
              change(() => surface = mode);
              await settle();
              await captureFrame('surface-$mode');
            }
            for (final look in [1, 2, 3, 0]) {
              change(() => finish = look);
              await settle();
              await captureFrame('finish-$look');
            }
            final z = zoom;
            for (int k = 0; k < 72; k++) {
              magnify(k % 24 < 12 ? 1.2 : 1 / 1.2);
              await Future<void>.delayed(const Duration(milliseconds: 16));
            }
            change(() => zoom = z);
            await settle();
            check(
              frozen ==
                  (time, through, info['usage'].toString(), info['segments']),
              '切换外观改变任务',
            );
          }
          jump(t: 0);
          await settle();
          play();
          await until(() => !playing && !busy, max: 45000);
          await settle();
          check(
            completed &&
                atEnd &&
                state['layer'] == info['layers'] &&
                state['used'].toString() == info['usage'].toString() &&
                !canRecover &&
                saveError.isEmpty,
            'STL 完成态错误 $id',
          );
          await record({
            'model': samples[id],
            'layers': info['layers'],
            'segments': info['segments'],
            'warnings': info['count'],
            'end': phase,
            'result': 'PASS',
          });
        }
        await sample(23, startPrint: false);
        await settle();
        final originalLayers = info['layers'];
        await load({
          'rebuild': true,
          'profile': {...profile, 'adaptive': true},
          'fraction': 1.0,
        });
        await settle();
        check(
          info['layers'] > originalLayers &&
              profile['adaptive'] &&
              !blocked &&
              atEnd,
          '自适应重建失败',
        );
        await captureFrame('surface-adaptive');
        check(errors.isEmpty, '界面异常');
        exit(0);
      }
      for (final name in _fixtures.keys) {
        await fixture(name);
        await settle();
        final Json q = info['quality'];
        check(
          info['isStl'] &&
              !blocked &&
              (q['supportSegments'] > 0) == (name != 'straight-wall'),
          'STL 试件支撑不符 $name',
        );
        if (name == 'bridge') {
          await captureFrame('support');
          await materialChanged(0, 'ABS');
          await settle();
          check(info['quality']['outside'] > 0, '材料切换未更新温度筛查');
          for (final mode in [6, 7, 8]) {
            if (mode == 8) {
              await materialChanged(0, 'PLA');
              await settle();
            }
            processView(mode);
            await settle();
            await captureFrame('quality-$mode');
          }
          processView(7, programLine: info['quality']['lines'][1]);
          await settle();
          check(state['line'] == info['quality']['lines'][1], '峰值定位失败');
          await materialChanged(0, 'PLA');
          await settle();
          check(info['quality']['outside'] == 0, '材料恢复失败');
        }
        rate = 512;
        clockwork!.follow = 0;
        jump(t: 0);
        await settle();
        play();
        await until(() => !playing && !busy, max: 22000);
        await settle();
        check(
          completed && state['used'].toString() == info['usage'].toString(),
          'STL 执行失败 $name',
        );
        await record({
          'task': 'STL',
          'fixture': name,
          'warnings': info['count'],
          'segments': info['segments'],
          'supportSegments': q['supportSegments'],
          'supportMm3': q['support'][0],
          'usage': info['usage'][0],
          'result': 'PASS',
        });
      }
      if (widget.args.contains('--process-only')) exit(0);
      color = 0;
      view(0);
      await sample(0);
      await settle();
      const program =
          'M109 S210\nM109 T1 S215\nM83\nG0 X100 Y100 Z0.2 F3000\nG1 X140 E1 F1200\nT1\nG1 X170 E1 F1200\n';
      final errorsCase = {
        'offsets': List.generate(
          9,
          (i) => [
            .192 - i % 3 * .155,
            .118 - i ~/ 3 * .104,
            i.isEven ? .081 : -.062,
          ],
        ),
        'bed': [.124, -.092, .082],
        'align': false,
        'level': false,
      };
      await load({
        'source': {'code': program},
        'name': '双头校准试件',
        'profile': {...profile, 'setup': errorsCase},
      });
      await settle();
      final beforeSetup = info['survey'];
      check(blocked && beforeSetup['risk'] > 0, '偏移未阻断');
      inspectFirst();
      await settle();
      check(state['layer'] == 1, '首层定位失败');
      final dialog = calibrate();
      await Future<void>.delayed(const Duration(milliseconds: 380));
      await captureFrame('calibration', boundary: calibrationFrame);
      final setup = calibrationKey.currentState!;
      await setup.toggle('align');
      check(setup.data['xy'] < .004, '九头补偿无效');
      await setup.toggle('level');
      await captureFrame('calibrated', boundary: calibrationFrame);
      check(setup.data['pass'], '网格补偿无效');
      setup.accept();
      await dialog;
      await settle();
      check(
        !blocked && info['survey']['pass'] && info['survey']['xy'] < .004,
        '校准补偿无效',
      );
      await record({
        'task': 'calibration',
        'before': beforeSetup,
        'after': info['survey'],
      });
      testRecovery = true;
      rate = 512;
      clockwork!.follow = 0;
      scenario = 'lock';
      view(0);
      await changerAction('arm');
      await until(() => !playing && !busy && !writing);
      await settle();
      check(canRecover && held != null && savedAt == through, '换头停机点未保存');
      final t0 = through;
      final consumption = state['executedUsed'].toString();
      await sample(1);
      await settle();
      await restorePoint();
      await settle();
      check(
        recheck &&
            through == t0 &&
            held?['gate'] == 'lock' &&
            state['executedUsed'].toString() == consumption,
        '换头故障未恢复',
      );
      await captureFrame('recovery');
      play();
      check(!playing, '未确认直接续打');
      acknowledgePosition();
      await settle();
      await changerAction('restore');
      await settle();
      await changerAction('retry');
      await until(() => !playing && !busy && !writing);
      await settle();
      check(
        completed &&
            !canRecover &&
            state['used'].toString() == info['usage'].toString(),
        '故障恢复后续打失败',
      );
      await record({
        'task': 'interrupted exchange / recover / recheck / finish',
        'result': 'PASS',
        'time': t0,
      });
      testRecovery = true;
      if (widget.args.contains('--setup-only')) exit(0);
      for (final test in {
        'return': 2,
        'identity': 5,
        'lock': 6,
        'thermal': 7,
      }.entries) {
        await load({
          'source': {'code': program},
          'name': '换头联锁测试',
        });
        view(0);
        rate = 512;
        clockwork!.follow = 0;
        scenario = test.key;
        tab = 3;
        await settle();
        check(!blocked && held == null && through == 0, '演练任务加载失败');
        await changerAction('arm');
        await until(() => !playing && !busy);
        await settle();
        final stopTime = through;
        final pin = state['cycle']?['lock'];
        final location = state['pos'].toString();
        check(
          fault.isNotEmpty &&
              held?['gate'] == test.key &&
              state['cycle']?['phase'] == test.value &&
              cam == 0 &&
              tab == 3 &&
              time == through &&
              !completed,
          '故障未准确停机',
        );
        check(
          state['executedUsed'][1] == 0 && state['executedUsed'][0] > 0,
          '新头提前出料',
        );
        if (test.key == 'lock') check((pin - .5).abs() < .001, '锁销未停在半程');
        if (test.key == 'identity') {
          check(bare && held!['readId'] != held!['to'], '错挂时滑车有载');
        }
        await captureFrame('interlock-$scenario');
        reset();
        play();
        check(!playing && fault.isNotEmpty, '复位绕过联锁');
        await changerAction('retry');
        await settle();
        check(
          held?['attempts'] == 1 &&
              !playing &&
              time == stopTime &&
              state['pos'].toString() == location,
          '无信号时放行',
        );
        jump(t: total);
        await settle();
        check(!completed && held != null && through == stopTime, '预览绕过联锁');
        resumePoint();
        await settle();
        door = true;
        await changerAction('restore');
        check(!held!['signalOk'], '开门恢复信号');
        door = false;
        await changerAction('restore');
        await settle();
        check(!playing && held!['signalOk'] && time == stopTime, '恢复后未经复检放行');
        await changerAction('retry');
        await until(() => !playing && !busy);
        await settle();
        check(
          completed &&
              state['changer']['recovered'] == 1 &&
              state['changer']['last']['attempts'] == 2 &&
              state['used'].toString() == info['usage'].toString(),
          '复检后未完成或重复扣料',
        );
        await record({
          'task': 'changer interlock',
          'gate': test.key,
          'phase': test.value,
          'pin': pin,
          'stop': stopTime,
          'position': location,
          'retries': 2,
          'result': 'PASS',
        });
      }
      if (widget.args.contains('--interlocks-only')) exit(0);
      clockwork!.follow = 1;
      rate = 64;
      await sample(0);
      await settle();
      final prior = clockwork!;
      await load({
        'source': {'code': 'G20'},
      });
      check(clockwork == prior, '无效程序替换任务');
      final pending = sample(1);
      abandon();
      await pending;
      await settle();
      check(clockwork == prior, '取消后原任务丢失');
      await record({'task': 'reject & cancel'});
      for (final entry in <(String?, Future<void> Function())>[
        ('gallery', library),
        ('settings', settings),
        ('handbook', () => handbook(context, boundaryKey: dialogFrame)),
        ('number', gotoLayer),
        (null, gotoLine),
        (null, weight),
      ]) {
        final (shot, open) = entry;
        final modal = open();
        await Future<void>.delayed(const Duration(milliseconds: 320));
        if (!mounted) return;
        check(Navigator.canPop(context), '弹窗未打开');
        if (shot == 'gallery' && libraryKey.currentContext != null) {
          await captureFrame('gallery', boundary: libraryKey);
        } else if (shot != null && dialogFrame.currentContext != null) {
          await captureFrame(shot, boundary: dialogFrame);
        }
        if (!mounted) return;
        Navigator.pop(context);
        await modal;
        await Future<void>.delayed(const Duration(milliseconds: 260));
      }
      await record({'task': 'dialogs', 'count': 6});
      final before = frameCount;
      for (int i = 0; i < 224; i++) {
        if (i % 8 == 0) view((i ~/ 8) % 7);
        if (i % 4 == 0) {
          change(() {
            tab = (i ~/ 4) % 4;
            color = (i ~/ 4) % 5;
            single = i % 12 == 0;
            trails = i % 16 == 0;
          });
        }
        if (i % 3 == 0) jump(layer: 1 + i * 37 % (info['layers'] as int));
        if (i.isEven) {
          GestureBinding.instance.handlePointerEvent(
            PointerScrollEvent(
              position: Offset(size.width / 2, size.height / 2),
              scrollDelta: Offset(0, i % 32 < 16 ? -120 : 120),
            ),
          );
        } else {
          magnify(i % 32 < 16 ? 1.2 : 1 / 1.2);
        }
        await Future<void>.delayed(const Duration(milliseconds: 17));
      }
      view(0);
      tab = 0;
      single = false;
      trails = false;
      color = 0;
      jump(layer: 3);
      await settle();
      check(state['layer'] == 3 && frameCount - before > 10, '快速操作未刷新');
      await record({
        'task': 'scroll / zoom / 7 cameras / 4 tabs / seek',
        'iterations': 224,
        'updates': frameCount - before,
      });
      final scrub = frameCount;
      for (int i = 0; i < 240; i++) {
        jump(t: total * i / 240);
        await Future<void>.delayed(const Duration(milliseconds: 4));
      }
      final during = frameCount - scrub;
      await settle();
      check(
        during > 5 &&
            (time - total * 239 / 240).abs() < .0001 &&
            time == state['time'],
        '连续拖动丢失目标或画面停滞',
      );
      await record({
        'task': 'live scrub',
        'requests': 240,
        'updatesDuringDrag': during,
      });
      jump(layer: 3);
      await settle();
      final originalTime = time;
      final showcase = prior.routes.length - 3;
      check(cam == 0 && yaw == 0 && pitch == 0, '默认腔内未正视');
      final originalCamera = (cam, yaw, pitch, zoom, dx, dy);
      bool unchanged() =>
          frameView == 0 && (cam, yaw, pitch, zoom, dx, dy) == originalCamera;
      showSwap(showcase);
      final phases = <int>{};
      bool transfer = false;
      await until(() {
        if (state['cycle']?['kind'] == 'swap') {
          check(unchanged(), '演示改变了腔内相机');
          final int phase = state['cycle']['phase'];
          phases.add(phase);
          if (phase == 4 &&
              state['cycle']['progress'] > .465 &&
              state['cycle']['empty'] == true) {
            transfer = true;
          }
        }
        return transfer || !playing;
      });
      check(transfer, '未在腔内完成卸头');
      await captureFrame('transfer');
      await until(() {
        if (state['cycle']?['kind'] == 'swap') {
          check(unchanged(), '演示恢复定位时切换了相机');
          phases.add(state['cycle']['phase']);
        }
        return !playing && !busy;
      });
      check(phases.length == 9 && prior.demoDone, '演示阶段缺失 $phases');
      returnFromSwap();
      await settle();
      check(unchanged() && (time - originalTime).abs() < 0.0001, '返回失败');
      rate = 512;
      jump(t: math.max(0, prior.start.first - .1));
      yaw += .035;
      pitch -= .06;
      zoom = 1.06;
      dx = .018;
      dy = -.016;
      final custom = (cam, yaw, pitch, zoom, dx, dy);
      await settle();
      play();
      final seen = <int>{};
      await until(() {
        check(
          frameView == 0 && (cam, yaw, pitch, zoom, dx, dy) == custom,
          '自动换头覆盖了用户相机',
        );
        if (state['cycle']?['kind'] == 'swap') {
          seen.add(state['cycle']['phase']);
        }
        return state['changes'] >= 1;
      });
      if (playing) play();
      await settle();
      check(seen.length == 9, '自动换头跳段 $seen');
      await record({
        'task': 'manual and auto tool change',
        'view': '腔内',
        'cameraPreserved': true,
        'manual': phases.toList(),
        'auto': seen.toList(),
      });
      view(4);
      zoom = 1.18;
      await settle();
      showSwap(showcase);
      await until(() => frameView == 0 && state['cycle']?['kind'] == 'swap');
      returnFromSwap();
      await settle();
      check(frameView == 4 && zoom == 1.18, '演示返回未还原工件相机');
      view(0);
      await settle();
      if (widget.args.contains('--chamber-only')) {
        for (int k = 0; k < 9; k++) {
          const midpoints = [
            .175,
            .825,
            1.575,
            2.05,
            2.875,
            3.7,
            4.175,
            5.025,
            5.8,
          ];
          jump(t: prior.start[showcase] + midpoints[k]);
          await settle();
          check(unchanged() && state['cycle']?['phase'] == k, '定位换头阶段失败 $k');
          await captureFrame('chamber-$k');
        }
        jump(t: prior.start[showcase] + 2.875);
        view(5);
        await settle();
        final rackTime = time;
        check(
          frameView == 5 && !rackOpen && pitch == 0 && yaw == 0,
          '挂架正面相机异常',
        );
        await captureFrame('rack-front');
        toggleInside();
        await settle();
        check(
          frameView == 5 &&
              rackInside &&
              !rackOpen &&
              yaw == math.pi &&
              time == rackTime,
          '泊位内侧观察改变任务',
        );
        await captureFrame('rack-inside');
        toggleRack();
        await settle();
        check(
          rackOpen &&
              !rackInside &&
              pitch > .8 &&
              time == rackTime &&
              state['cycle']['empty'] == true,
          '挂架剖视改变任务',
        );
        await captureFrame('rack-open');
        toggleRack();
        await settle();
        check(!rackOpen && time == rackTime && pitch == 0, '挂架面板还原失败');
        view(0);
        await settle();
        check(unchanged(), '退出挂架时腔内相机未还原');
        await record({
          'task': 'rack front / inside / section / front at same time',
          'result': 'PASS',
        });
        await record({
          'task': 'seek all phases and restore workpiece camera',
          'result': 'PASS',
          'errors': errors,
        });
        exit(0);
      }
      prior.follow = 0;
      jump(t: 0);
      await settle();
      door = true;
      play();
      check(!playing, '门联锁失效');
      door = false;
      grams[0] = 0;
      finishedView();
      await settle();
      check(atEnd && !completed && through == 0 && phase == '预览结束', '预览冒充完工');
      await captureFrame('preview-only');
      check(through == 0 && !execution, '预览推进执行进度');
      jump(t: 0);
      view(0);
      await settle();
      grams[0] = 0.01;
      play();
      await until(() => !playing && !busy);
      check(exhausted == 0 && (mass(0) - .01).abs() < .000001, '断料未精确停止');
      reset();
      check(fault.isNotEmpty, '缺料允许复位');
      await record({
        'task': 'door / exhaustion / reset',
        'stoppedAtGrams': mass(0),
      });
      final stop = through;
      jump(t: 0);
      await settle();
      check(
        !execution &&
            through == stop &&
            mass(0) == 0 &&
            state['executedUsed'][0] > 0,
        '预览丢失已消耗量',
      );
      grams[0] = 1000;
      reset();
      await settle();
      check(execution && time == stop, '复位未返回断料点');
      play();
      await until(() => !playing && !busy, max: 35000);
      check(completed && atEnd, '补料未续打');
      final rows = await catalog;
      for (final id in [
        for (int i = 0; i < samples.length; i++)
          if (i != 4) i,
        4,
      ]) {
        if (id != 0) await sample(id, startPrint: false);
        view(0);
        tab = 0;
        await settle();
        check(info['name'] == samples[id], '样件载入失败');
        if (!atEnd || id == 11) {
          jump(t: 0);
          await settle();
        }
        check(
          info['layers'] == rows[id]['layers'] &&
              info['changes'].length == rows[id]['changes'] &&
              info['segments'] == rows[id]['segments'],
          '预览参数与任务不一致',
        );
        if (id == 11) {
          showSwap(clockwork!.routes.length - 1);
          await until(() => state['cycle']?['index'] == 1089);
          returnFromSwap();
          await settle();
          check(time == 0 && page == 108, '千次换头定位错误');
        }
        final begin = elapsed();
        final frames = frameCount;
        play();
        await until(() => !playing && !busy, max: 40000);
        await settle();
        check(
          completed &&
              atEnd &&
              state['layer'] == info['layers'] &&
              state['changes'] == info['changes'].length &&
              state['used'].toString() == info['usage'].toString() &&
              !canRecover &&
              saveError.isEmpty &&
              info['count'] == 0,
          '完成态错误 $id / time=$time / total=$total / state=${state["time"]} / through=$through / execution=$execution',
        );
        if (id >= 5) {
          view(4);
          yaw = rows[id]['yaw'];
          pitch = rows[id]['pitch'];
          zoom = rows[id]['zoom'];
          await settle();
          await captureFrame('exhibit-$id');
        }
        await record({
          'model': samples[id],
          'layers': state['layer'],
          'segments': info['segments'],
          'changes': state['changes'],
          'warnings': info['count'],
          'simulatedSeconds': time,
          'playbackMs': elapsed() - begin,
          'updates': frameCount - frames,
          'end': phase,
        });
      }
      showSwap(clockwork!.start.length - 1);
      await until(() => state['cycle']?['index'] == 377);
      returnFromSwap();
      await settle();
      check(atEnd && completed, '末次换头返回失败');
      await captureFrame('executed');
      final reportDir = await Directory.systemTemp.createTemp('axis-run-');
      final file = File('${reportDir.path}/result.json');
      await engine.call({
        'op': 'save',
        'kind': 'report',
        'path': file.path,
        'time': time,
        'extra': extra,
        ...runContext,
      });
      final report = jsonDecode(await file.readAsString());
      check(
        report['status'] == '仿真完成' && report['state']['completed'] == true,
        '执行报告缺少完工记录',
      );
      await file.delete();
      await reportDir.delete();
      clockwork!.follow = 1;
      jump(t: clockwork!.programEnd - .001);
      await settle();
      final tail = <int>{};
      play();
      await until(() {
        if (state['cycle']?['kind'] == 'finish') {
          tail.add(state['cycle']['phase']);
        }
        return atEnd;
      });
      check(tail.length == 5, '收尾跳段 $tail');
      view(4);
      await settle();
      await captureFrame('complete');
      final temporary = await Directory.systemTemp.createTemp('axis-stress-');
      final path = '${temporary.path}/reload.aprint';
      await engine.call({
        'op': 'save',
        'kind': 'project',
        'path': path,
        'time': time,
        'extra': extra,
      });
      final old = clockwork;
      await load({'open': path});
      await settle();
      check(
        atEnd &&
            !completed &&
            through == 0 &&
            clockwork != old &&
            info['changes'].length == 378,
        '完成工程重开失败',
      );
      final base = clockwork;
      await File(path).delete();
      await temporary.delete();
      await load({'rebuild': true, 'profile': profile, 'time': time});
      await settle();
      check(
        clockwork != base &&
            atEnd &&
            !completed &&
            through == 0 &&
            info['changes'].length == 378,
        '移除源文件后重建失败',
      );
      await record({
        'task': 'finish / reopen / rebuild from snapshot',
        'phases': tail.toList(),
        'errors': errors,
        'result': 'PASS',
      });
      exit(0);
    } catch (e, st) {
      await record({
        'result': 'FAIL',
        'error': '$e',
        'stack': '$st',
        'errors': errors,
      });
      exit(1);
    }
  }

  Future<void> stlBatchTest() async {
    final batchArg = widget.args.firstWhere(
      (a) => a.startsWith('--stl-batch='),
    );
    final stlDir = Directory(batchArg.substring('--stl-batch='.length));
    final outArg = widget.args.where((a) => a.startsWith('--out='));
    final outDir = Directory(
      outArg.isNotEmpty
          ? outArg.first.substring('--out='.length)
          : File(Platform.resolvedExecutable).parent.path,
    );
    await outDir.create(recursive: true);

    final results = <Json>[];
    final errors = <String>[];
    FlutterError.onError = (e) {
      errors.add(e.toString());
      FlutterError.presentError(e);
    };
    final start = watch.elapsedMilliseconds;
    int elapsed() => watch.elapsedMilliseconds - start;
    void check(bool ok, String what) {
      if (!ok) throw StateError('$what / $phase / $error / $fault');
    }

    Future<void> until(bool Function() done, {int max = 15000}) async {
      final from = elapsed();
      do {
        await WidgetsBinding.instance.endOfFrame;
        check(elapsed() - from < max, '画面超时');
        check(error.isEmpty && errors.isEmpty, '界面异常 $errors');
      } while (!done());
    }

    Future<void> settle() =>
        until(() => !busy && !writing && !loading && !dirty && refineAt == 0);

    Future<void> captureTo(String name) async {
      await settle();
      await WidgetsBinding.instance.endOfFrame;
      final img =
          await (key.currentContext!.findRenderObject()
                  as RenderRepaintBoundary)
              .toImage();
      final bytes = await img.toByteData(format: ui.ImageByteFormat.png);
      img.dispose();
      await File(
        '${outDir.path}/$name.png',
      ).writeAsBytes(bytes!.buffer.asUint8List());
    }

    Future<void> writeReport() async {
      await File(
        '${outDir.path}/stl_ui_report.json',
      ).writeAsString(const JsonEncoder.withIndent('  ').convert(results));
    }

    try {
      await settle();
      final files = stlDir.listSync().whereType<File>().where((f) {
        final lp = f.path.toLowerCase();
        return lp.endsWith('.stl') || lp.endsWith('.3mf');
      }).toList()..sort((a, b) => a.path.compareTo(b.path));
      check(files.isNotEmpty, '未找到 STL / 3MF 文件');

      const showcase = {
        '01_3DBenchy.stl',
        '02_Voron_Stealthburner_Body.stl',
        '03_Voron_Cube_v7.stl',
        '06_Prusa_Einsy_Base.stl',
        '07_Prusa_Extruder_Body.stl',
        '10_HexTwistVase4.stl',
        '11_Prusa_X_End_Motor.stl',
        '14_Prusa_X_Carriage.stl',
      };
      const deepTest = {
        '01_3DBenchy.stl',
        '02_Voron_Stealthburner_Body.stl',
        '07_Prusa_Extruder_Body.stl',
        '10_HexTwistVase4.stl',
      };

      for (final file in files) {
        final name = file.uri.pathSegments.last;
        final stem = name.replaceAll(
          RegExp(r'\.(stl|3mf)$', caseSensitive: false),
          '',
        );
        final is3mf = name.toLowerCase().endsWith('.3mf');
        final retriesBefore = renderRetries;

        // 1. Open STL via exact Ctrl+O load path (default h=0.24, nosup)
        final tOpen = watch.elapsedMilliseconds;
        final defProfile = {
          ...profile,
          'height': 0.24,
          'fill': 15.0,
          'support': false,
          'retract': 0.0,
        };
        await load({'open': file.path, 'name': name, 'profile': defProfile});
        await settle();
        final openMs = watch.elapsedMilliseconds - tOpen;
        check(info['isStl'] == true && !blocked, 'STL 打开或切片失败: $name');

        // Inspect finished part in workpiece view
        single = false;
        color = 0;
        tab = 0;
        view(4);
        jump(t: total);
        await settle();
        if (showcase.contains(name) || is3mf) {
          await captureTo('ui_${stem}_overview');
        }

        int? rebuildMs;
        int? supportSegs;
        double? printedProgress;

        if (deepTest.contains(name) || is3mf) {
          // 2. Live UI parameter rebuild: h=0.20 + support + 0.8mm retract
          final tReb = watch.elapsedMilliseconds;
          final supProfile = {
            ...profile,
            'height': 0.20,
            'fill': 15.0,
            'support': true,
            'retract': 0.8,
          };
          await load({'rebuild': true, 'profile': supProfile, 'time': total});
          await settle();
          rebuildMs = watch.elapsedMilliseconds - tReb;
          check(info['isStl'] == true && !blocked, '支撑重切片失败: $name');
          supportSegs = (info['quality']['supportSegments'] as num).toInt();

          // Switch to Diagnostics tab + Process Color mode (cyan supports)
          change(() {
            tab = 3;
            color = 5;
            single = false;
          });
          view(4);
          jump(t: total);
          await settle();
          await captureTo('ui_${stem}_support');

          // 3. Real-time live print playback from t=0
          rate = 512;
          clockwork!.follow = 0;
          change(() {
            tab = 0;
            color = 0;
          });
          view(name == '01_3DBenchy.stl' ? 1 : 4);
          jump(t: 0);
          await settle();
          play();
          final playStart = watch.elapsedMilliseconds;
          while (playing &&
              watch.elapsedMilliseconds - playStart < 1400 &&
              time < total * 0.45) {
            await WidgetsBinding.instance.endOfFrame;
            check(error.isEmpty && errors.isEmpty, '实时打印异常: $name');
          }
          if (playing) play();
          await settle();
          check(time > 0 && through > 0, '实时打印未推进: $name');
          printedProgress = (time / total).clamp(0.0, 1.0);
          await captureTo('ui_${stem}_printing');

          // 4. Single-layer + G-code panel inspection on 3DBenchy or .3mf
          if (name == '01_3DBenchy.stl' || is3mf) {
            change(() {
              tab = 2;
              single = true;
              color = 0;
            });
            view(4);
            jump(layer: (info['layers'] as int) ~/ 2);
            await settle();
            await captureTo('ui_${stem}_layer_gcode');
            change(() => single = false);
          }
        }

        results.add({
          'model': name,
          'openMs': openMs,
          'rebuildMs': ?rebuildMs,
          'layers': info['layers'],
          'segments': info['segments'],
          'warnings': info['count'],
          'preflight': info['preflight'],
          'supportSegments': ?supportSegs,
          if (printedProgress != null)
            'printedPct': double.parse(
              (printedProgress * 100).toStringAsFixed(1),
            ),
          'gpuZeroCopy': useGpuTexture,
          'renderRetries': renderRetries - retriesBefore,
          'elapsedMs': elapsed(),
          'result': 'PASS',
        });
        await writeReport();
      }
      exit(0);
    } catch (e, st) {
      results.add({
        'result': 'FAIL',
        'error': '$e',
        'stack': '$st',
        'errors': errors,
      });
      await writeReport();
      exit(1);
    }
  }
}
