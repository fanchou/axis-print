part of 'main.dart';

extension _Journey on _ConsoleState {
  void recover() {
    if (info.isEmpty) {
      unawaited(sample(0));
      return;
    }
    unawaited(load({'rebuild': true, 'profile': profile, 'time': time}));
  }

  void showSwap(int index) {
    if (loading || clockwork == null || recheck) return;
    if (door || fault.isNotEmpty) {
      message('请先关闭前门并复位告警');
      return;
    }
    final flow = clockwork!;
    if (flow.demo == null) demoWasExecution = execution;
    execution = false;
    // An explicitly requested replay needs a view that contains the changer.
    // Automatic swaps never touch any camera settings.
    if (cam == 3 || cam == 4 || cam == 6) {
      demoCamera ??= (cam, yaw, pitch, zoom, dx, dy);
      view(0);
    }
    revision++;
    change(() {
      seek = {};
      enforcing = false;
      page = index ~/ 10;
      time = flow.begin(index, time);
      playing = true;
      previous = watch.elapsedMicroseconds;
    });
  }

  void returnFromSwap() {
    final position = clockwork!.resume;
    if (demoCamera != null) {
      final saved = demoCamera!;
      cam = saved.$1;
      yaw = saved.$2;
      pitch = saved.$3;
      zoom = saved.$4;
      dx = saved.$5;
      dy = saved.$6;
    }
    jump(t: position, restore: demoWasExecution);
  }

  Widget phaseTrack(List names, int phase, Color accent) {
    return Row(
      children: [
        for (int i = 0; i < names.length; i++)
          Expanded(
            child: Padding(
              padding: const EdgeInsets.only(right: 4),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Container(
                    height: 3,
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(3),
                      color: i < phase
                          ? mint.withValues(alpha: .48)
                          : i == phase
                          ? accent
                          : soft,
                    ),
                  ),
                  gap(6),
                  FittedBox(
                    fit: BoxFit.scaleDown,
                    child: txt(
                      names[i],
                      size: 11,
                      c: i == phase ? accent : muted,
                      bold: i == phase,
                    ),
                  ),
                ],
              ),
            ),
          ),
      ],
    );
  }

  Widget journey() {
    final f = clockwork!;
    final Json? cycle = state['cycle'];
    final swapping = cycle?['kind'] == 'swap';
    final done = atEnd;
    final ending = cycle?['kind'] == 'finish';
    final i = f.next(time);
    final index = i < f.start.length ? i : 0;
    final route = f.routes.isEmpty ? null : f.routes[index];
    final nextText = route == null ? '单头任务' : 'T${route[0]} → T${route[1]}';
    final demo = f.demo != null;
    final active = swapping || ending;
    final accent = swapping || blocked ? amber : mint;
    final label = fault.isNotEmpty
        ? '告警暂停'
        : door
        ? '前门联锁'
        : blocked
        ? info['preflight'] as String
        : demo
        ? '换头演示'
        : swapping
        ? '自动换头'
        : ending
        ? '任务收尾'
        : done
        ? outcome
        : execution
        ? phase
        : '预览 · $phase';
    return Container(
      height: 56,
      padding: const EdgeInsets.symmetric(horizontal: 18),
      decoration: const BoxDecoration(
        color: Color(0xff151a21),
        border: Border(
          top: BorderSide(color: line),
          bottom: BorderSide(color: line),
        ),
      ),
      child: Row(
        children: [
          Icon(
            blocked
                ? Icons.warning_amber_rounded
                : completed
                ? Icons.check_circle_outline
                : swapping
                ? Icons.swap_horiz
                : ending
                ? Icons.thermostat
                : Icons.precision_manufacturing_outlined,
            color: accent,
            size: 19,
          ),
          gap(9),
          txt(label, bold: true, c: accent, size: 13),
          gap(14),
          if (swapping) ...[
            for (final n in [cycle!['from'], cycle['to']]) ...[
              if (n == cycle['to'])
                const Padding(
                  padding: EdgeInsets.symmetric(horizontal: 6),
                  child: Icon(Icons.arrow_forward, size: 14, color: muted),
                ),
              Icon(Icons.circle, size: 10, color: swatch(n)),
              gap(4),
              txt('T$n', bold: true, mono: true),
            ],
            gap(16),
          ],
          if (active)
            Expanded(
              child: phaseTrack(
                info[swapping ? 'phaseNames' : 'endNames'],
                cycle!['phase'],
                accent,
              ),
            )
          else if (done)
            Expanded(
              child: txt(
                '${info["layers"]} 层     ·     ${info["changes"].length} 次换头     ·     ${fmt(List.generate(9, (k) => mass(k)).reduce((a, b) => a + b), 2)} g     ·     ${clock(total)}',
                size: 12,
              ),
            )
          else
            Expanded(
              child: phaseTrack(
                ['归零与预热', '分层打印', '停靠与降温', '完成'],
                state['layer'] == 0 ? 0 : 1,
                mint,
              ),
            ),
          gap(14),
          if (demo) ...[
            txt(f.demoDone ? '演示结束' : '1×', c: amber, size: 12),
            gap(9),
            button(Icons.replay, '再看一次', () => showSwap(f.demo!), small: true),
            button(
              Icons.keyboard_return,
              '返回任务',
              returnFromSwap,
              on: true,
              small: true,
            ),
          ] else if (ending) ...[
            txt(
              '剩余 ${clock((cycle!["left"] as num).ceil())}',
              c: mint,
              mono: true,
              size: 12,
            ),
            gap(12),
            button(Icons.skip_next, '查看完成件', finishedView, small: true),
          ] else ...[
            if (done && (cam != 4 || single || color != 0 || trails))
              button(Icons.layers_outlined, '查看完成件', finishedView, small: true),
            if (done)
              button(
                Icons.download_outlined,
                '导出报告',
                () => save('report'),
                small: true,
              ),
            if (f.start.isNotEmpty) ...[
              gap(8),
              if (!done)
                Semantics(
                  container: true,
                  child: DropdownButton<int>(
                    value: f.follow,
                    isDense: true,
                    underline: const SizedBox.shrink(),
                    items: [
                      for (int n = 0; n < 3; n++)
                        DropdownMenuItem(
                          value: n,
                          child: txt(
                            ['原速播放', '首次降速', '逐次降速'][n],
                            size: 12,
                            c: muted,
                          ),
                        ),
                    ],
                    onChanged: (n) => change(() {
                      if (n != null) {
                        f.follow = n;
                      }
                    }),
                  ),
                ),
              gap(12),
              if (!swapping)
                button(
                  Icons.swap_horiz,
                  cam == 3 || cam == 4 || cam == 6
                      ? '腔内演示换头  $nextText'
                      : '演示换头  $nextText',
                  () => showSwap(index),
                  small: true,
                  on: true,
                )
              else
                txt(
                  '${cycle!["index"] + 1} / ${f.start.length}   ·   ${fmt(cycle["left"])} s',
                  c: amber,
                  size: 12,
                  mono: true,
                ),
            ],
            if (done) ...[
              gap(7),
              button(
                Icons.replay,
                blocked
                    ? '回放路径'
                    : completed
                    ? '重新打印'
                    : '从头打印',
                play,
                on: true,
                small: true,
              ),
            ],
          ],
        ],
      ),
    );
  }

  List<Widget> changesPanel() {
    final f = clockwork!;
    final count = f.start.length;
    if (count == 0) return [section('换头事件', '单头任务')];
    final pages = (count + 9) ~/ 10;
    final offset = page * 10;
    final active = f.current(state['time']);
    return [
      section(
        '换头事件',
        '${offset + 1} – ${math.min(offset + 10, count)} / $count',
      ),
      Row(
        children: [
          button(
            Icons.chevron_left,
            '',
            () => change(() => page = math.max(0, page - 1)),
            tip: '上页',
            small: true,
          ),
          Expanded(
            child: button(Icons.pin_outlined, '定位第几次', () async {
              final target = await number(
                '换头序号',
                1,
                count,
                math.min(f.next(time) + 1, count),
              );
              if (mounted && target != null && clockwork == f) {
                showSwap(target - 1);
              }
            }, small: true),
          ),
          button(
            Icons.chevron_right,
            '',
            () => change(() => page = math.min(pages - 1, page + 1)),
            tip: '下页',
            small: true,
          ),
        ],
      ),
      for (int i = offset; i < math.min(offset + 10, count); i++)
        ListTile(
          contentPadding: EdgeInsets.zero,
          dense: true,
          leading: Icon(
            Icons.play_circle_outline,
            color: i == active ? amber : mint,
          ),
          title: txt(
            '#${i + 1}   T${f.routes[i][0]} → T${f.routes[i][1]}',
            size: 13,
            c: i == active ? amber : ink,
            mono: true,
          ),
          trailing: txt(clock(f.start[i]), size: 12, mono: true, c: muted),
          onTap: () => showSwap(i),
        ),
    ];
  }
}
