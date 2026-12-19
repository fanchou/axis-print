part of 'main.dart';

const _scenarios = {
  'return': ('旧头未到位', '检查旧头是否完全进入托座。归位信号恢复前，锁销保持闭合。', '恢复在位信号'),
  'identity': ('目标头身份不符', '核对目标泊位的头号。身份一致后滑车才能进入泊位。', '模拟纠正头号'),
  'lock': ('锁销行程异常', '滑车已接入新头，锁销停在半程。恢复行程反馈后才能继续锁紧。', '恢复行程信号'),
  'thermal': ('温度信号丢失', '新头已锁紧，温度读数无效。恢复测温后方可离座，升温按程序执行。', '恢复温度信号'),
};

extension _ChangerPanel on _ConsoleState {
  Future<void> changerAction(String action) async {
    if (changing || loading) return;
    if (door) {
      message('请先关闭前门');
      return;
    }
    if (fault.isNotEmpty && held == null) {
      message('请先处理当前故障并复位');
      return;
    }
    final id = gen;
    changing = true;
    change(() {
      playing = false;
      enforcing = false;
    });
    try {
      // Read the last committed position, including any in-flight frame.
      while (busy && mounted && gen == id) {
        await WidgetsBinding.instance.endOfFrame;
      }
      if (!mounted || id != gen || door || (fault.isNotEmpty && held == null)) {
        return;
      }
      final status = await engine.call({
        'op': 'changer',
        'action': action,
        'gate': scenario,
        'door': door,
      });
      if (!mounted || id != gen) return;
      change(() {
        state['changer'] = status;
        if (action == 'retry' && held == null) fault = '';
      });
      if (action == 'arm' || action == 'retry' && held == null) {
        jump(t: through, restore: true);
        seek = {};
        if (!door) play();
      } else if (action == 'retry') {
        message('复检未通过，滑车保持停止');
      }
    } catch (e) {
      if (mounted && gen == id) message(e);
    } finally {
      changing = false;
    }
  }

  List<Widget> changerPanel() {
    final Json? stop = held;
    final Json? armed = state['changer']?['armed'];
    final key = stop?['gate'] ?? armed?['gate'] ?? scenario;
    final scenarioInfo = _scenarios[key]!;
    final Json? current = state['cycle'];
    final count = state['changer']?['recovered'] ?? 0;
    final schedule = clockwork!;
    final hasNext = schedule.start.isNotEmpty && schedule.start.last >= through;
    if (schedule.start.isEmpty || blocked) return [];
    final atStop =
        stop != null && (time - through).abs() < 0.000001 && execution;
    return [
      section(
        '换头联锁',
        stop != null
            ? '暂停  ·  第 ${stop['index'] + 1} 次'
            : armed != null
            ? '已设定  ·  第 ${armed['index'] + 1} 次'
            : '模拟反馈',
      ),
      gap(9),
      if (stop != null) ...[
        tile(
          Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  const Icon(
                    Icons.warning_amber_rounded,
                    size: 19,
                    color: amber,
                  ),
                  gap(7),
                  txt(stop['label'], bold: true, c: amber),
                  const Spacer(),
                  txt('T${stop['from']} → T${stop['to']}', mono: true),
                ],
              ),
              gap(8),
              txt(
                '第 ${stop['line']} 行   ·   ${stop['tool'] + 1} 号泊位   ·   ${clock(through)}',
                size: 12,
                c: muted,
              ),
              gap(10),
              Text(
                scenarioInfo.$2,
                style: const TextStyle(fontSize: 13, height: 1.5, color: ink),
              ),
              gap(8),
              pair('锁销行程', '${fmt(stop['pin'] * 100, 0)} %'),
              bar(stop['pin'].toDouble(), stop['signalOk'] ? mint : amber),
              if (key == 'identity')
                pair('读取 / 目标', 'T${stop['readId']} / T${stop['to']}'),
              if (key == 'thermal')
                pair(
                  '测温 / 目标',
                  stop['temperature'] == null
                      ? '无信号'
                      : '${fmt(stop['temperature'][0])} / ${fmt(stop['temperature'][1])} °C',
                ),
              pair(
                '复检 ${stop['attempts']} 次',
                stop['signalOk'] ? '信号已恢复' : '信号异常',
                c: stop['signalOk'] ? mint : amber,
              ),
              if (door)
                button(
                  Icons.door_front_door_outlined,
                  '关闭前门',
                  () => change(() => door = false),
                  on: true,
                )
              else if (!atStop)
                button(Icons.restore, '返回故障位置', resumePoint, on: true)
              else
                Wrap(
                  spacing: 6,
                  runSpacing: 4,
                  children: [
                    if (!stop['signalOk'] && stop['injected'])
                      button(
                        Icons.build_outlined,
                        scenarioInfo.$3,
                        () => changerAction('restore'),
                        small: true,
                        on: true,
                      ),
                    button(
                      Icons.sync,
                      stop['signalOk'] ? '复检并继续' : '复检',
                      () => changerAction('retry'),
                      small: true,
                      on: stop['signalOk'],
                    ),
                  ],
                ),
            ],
          ),
        ),
      ] else if (armed != null) ...[
        pair(scenarioInfo.$1, 'T${armed['from']} → T${armed['to']}'),
        button(
          Icons.cancel_outlined,
          '取消演练并暂停',
          () => changerAction('cancel'),
          small: true,
        ),
      ] else if (hasNext && schedule.demo == null) ...[
        Row(
          children: [
            Expanded(
              child: DropdownButton<String>(
                value: scenario,
                isExpanded: true,
                isDense: true,
                style: const TextStyle(color: ink, fontSize: 13),
                items: [
                  for (final e in _scenarios.entries)
                    DropdownMenuItem(value: e.key, child: Text(e.value.$1)),
                ],
                onChanged: (s) {
                  if (s != null) change(() => scenario = s);
                },
              ),
            ),
            gap(8),
            button(
              Icons.play_arrow,
              '开始演练',
              () => changerAction('arm'),
              on: true,
              small: true,
            ),
          ],
        ),
        gap(5),
        txt(
          through == 0 ? '从起点执行，在首次换头时触发。' : '从执行位置继续，在下次换头时触发。',
          size: 12,
          c: muted,
        ),
      ] else
        txt(
          schedule.demo != null ? '返回任务后可设置故障。' : '本次执行已无后续换头。',
          size: 12,
          c: muted,
        ),
      if (stop == null && current?['kind'] == 'swap') ...[
        pair(
          execution ? '锁销行程' : '锁销行程 · 预览',
          '${fmt(current!['lock'] * 100, 0)} %',
        ),
        bar(current['lock'].toDouble(), mint),
        pair('挂架下降', '${fmt(current['down'] * 100, 0)} %'),
      ],
      if (count > 0) pair('已恢复', '$count 次', c: mint),
      const Divider(height: 24),
    ];
  }
}
