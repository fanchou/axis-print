part of 'main.dart';

extension _Panels on _ConsoleState {
  Widget header() => Container(
    height: 59,
    padding: const EdgeInsets.symmetric(horizontal: 17),
    decoration: const BoxDecoration(
      color: panel,
      border: Border(bottom: BorderSide(color: line)),
    ),
    child: Row(
      children: [
        const Icon(Icons.layers_rounded, size: 31, color: mint),
        gap(8),
        txt('AXIS', size: 20, bold: true),
        gap(5),
        txt('PRINT', size: 20, bold: true, c: mint),
        gap(18),
        const VerticalDivider(indent: 18, endIndent: 18),
        gap(12),
        txt('H3C', bold: true, size: 15),
        gap(8),
        txt('多头打印仿真', c: muted),
        const Spacer(),
        if (state.isNotEmpty && !loading) ...[
          button(Icons.widgets_outlined, '样件库', library),
          button(
            Icons.folder_open,
            '打开',
            open,
            tip:
                'G-code / STL / 3MF / 工程    ${Platform.isMacOS ? '⌘O' : 'Ctrl+O'}',
          ),
          if (info['isStl'] == true)
            button(
              Icons.dashboard_customize_outlined,
              '排盘',
              plateDialog,
              tip: '多件追加、自动排盘与分头设置',
            ),
          button(Icons.tune, '工艺参数', settings),
          Semantics(
            container: true,
            child: PopupMenuButton<String>(
              onSelected: save,
              tooltip: '保存与导出',
              itemBuilder: (_) => [
                for (final e in {
                  'project': '保存工程   ${Platform.isMacOS ? '⌘S' : 'Ctrl+S'}',
                  if (canRecover) 'recover': '恢复上次执行',
                  'report': '导出诊断报告',
                  'code': '导出仿真 G-code',
                  'video': '导出打印动画 (MP4)',
                }.entries)
                  PopupMenuItem(value: e.key, child: Text(e.value)),
              ],
              child: Row(
                children: [
                  gap(10),
                  const Icon(Icons.save_outlined, size: 19, color: muted),
                  gap(7),
                  txt('保存'),
                  const Icon(Icons.expand_more, size: 17, color: muted),
                  gap(11),
                ],
              ),
            ),
          ),
          const VerticalDivider(indent: 18, endIndent: 18),
          button(Icons.menu_book_outlined, '设备手册', () {
            change(() => playing = false);
            handbook(context);
          }),
        ],
      ],
    ),
  );
  Widget sidebar() => Container(
    decoration: const BoxDecoration(
      color: panel,
      border: Border(left: BorderSide(color: line)),
    ),
    child: Column(
      children: [
        Row(
          children: [
            for (int i = 0; i < 4; i++)
              Expanded(
                child: InkWell(
                  onTap: () => selectPanel(i),
                  child: Container(
                    height: 49,
                    decoration: BoxDecoration(
                      border: Border(
                        bottom: BorderSide(
                          color: i == tab ? mint : line,
                          width: i == tab ? 2 : 1,
                        ),
                      ),
                    ),
                    alignment: Alignment.center,
                    child: txt(
                      ['监控', '供料', '程序', '诊断'][i],
                      c: tab == i ? mint : muted,
                      bold: tab == i,
                      size: 14,
                    ),
                  ),
                ),
              ),
          ],
        ),
        Expanded(
          child: ValueListenableBuilder<int>(
            valueListenable: frameTick,
            builder: (_, _, _) => ListView(
              key: ValueKey((tab, held != null)),
              padding: const EdgeInsets.fromLTRB(17, 15, 17, 18),
              children: switch (tab) {
                0 => monitor(),
                1 => supply(),
                2 => program(),
                _ => diagnostics(),
              },
            ),
          ),
        ),
      ],
    ),
  );
  Widget section(String title, [String detail = '']) => Padding(
    padding: const EdgeInsets.only(top: 3, bottom: 10),
    child: Row(
      children: [
        txt(title, bold: true, size: 14),
        const Spacer(),
        txt(detail, size: 12, c: muted),
      ],
    ),
  );
  Widget pair(String title, String value, {Color c = ink}) => Padding(
    padding: const EdgeInsets.symmetric(vertical: 6),
    child: Row(
      children: [
        txt(title, c: muted),
        const Spacer(),
        txt(value, c: c, mono: true, size: 14),
      ],
    ),
  );
  Widget bar(double f, Color c) => ClipRRect(
    borderRadius: BorderRadius.circular(4),
    child: LinearProgressIndicator(
      value: f.clamp(0, 1),
      minHeight: 5,
      color: c,
      backgroundColor: line,
    ),
  );
  List<Widget> monitor() {
    final now = state['time'] as double;
    final double fraction = now / total;
    return [
      Row(
        children: [
          Expanded(child: txt(info['name'], bold: true, size: 17)),
          gap(8),
          txt(
            fault.isNotEmpty || door
                ? '● 联锁暂停'
                : blocked
                ? '仅预览'
                : now >= total
                ? outcome
                : playing
                ? (execution ? '●  正在仿真' : '▷  预览回放')
                : execution
                ? 'Ⅱ  已暂停'
                : '时间轴预览',
            c: playing ? mint : muted,
            size: 12,
          ),
        ],
      ),
      gap(5),
      txt(
        '${info['span'].map((v) => fmt(v)).join(" × ")} mm   ·   ${info['segments']} 段',
        c: muted,
        size: 12,
      ),
      gap(14),
      Row(
        crossAxisAlignment: CrossAxisAlignment.end,
        children: [
          txt(
            '${fmt(now >= total ? 100 : math.min(99.9, fraction * 100))}%',
            size: 27,
            mono: true,
            bold: true,
            c: mint,
          ),
          const Spacer(),
          txt('第 ${state['layer']} / ${info['layers']} 层', c: ink),
        ],
      ),
      gap(6),
      bar(fraction, mint),
      gap(9),
      Row(
        children: [
          txt('剩余  ${clock((total - now).ceil())}', size: 12, c: muted),
          const Spacer(),
          txt(
            '换头  ${state['changes']} / ${info['changes'].length}',
            size: 12,
            c: muted,
          ),
        ],
      ),
      const Divider(height: 22),
      section('运行参数', state['mode']),
      Row(
        children: [
          for (int i = 0; i < 3; i++)
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  txt(
                    ['速度  mm/s', '流量  mm³/s', '风扇  %'][i],
                    size: 11,
                    c: muted,
                  ),
                  gap(5),
                  txt(
                    fmt(state[['speed', 'flow', 'fan'][i]]),
                    mono: true,
                    size: 20,
                  ),
                ],
              ),
            ),
        ],
      ),
      const Divider(height: 21),
      section('温度曲线', '估算 / 目标  °C'),
      Row(
        children: [
          for (int i = 0; i < 3; i++)
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  txt(
                    [
                      bare ? '● 上一头 ${tool + 1}' : '● 喷嘴 ${tool + 1}',
                      '● 热床',
                      '● 腔体',
                    ][i],
                    size: 12,
                    c: [amber, mint, blue][i],
                  ),
                  gap(4),
                  txt(
                    (state['temp'][[tool, 9, 10][i]] as List)
                        .map((v) => fmt(v, 0))
                        .join(' / '),
                    mono: true,
                    size: 15,
                  ),
                ],
              ),
            ),
        ],
      ),
      gap(10),
      SizedBox(
        height: 52,
        child: CustomPaint(painter: Graph(info['history'], fraction)),
      ),
      gap(15),
      Row(
        children: [
          txt('AMS 3H', size: 14, bold: true),
          gap(10),
          txt('9 槽', size: 12, c: muted),
          const Spacer(),
          button(
            Icons.chevron_right,
            '耗材管理',
            () => change(() => tab = 1),
            small: true,
          ),
        ],
      ),
      gap(5),
      Row(
        children: [
          for (int i = 0; i < 9; i++)
            Expanded(
              child: Semantics(
                container: true,
                child: Tooltip(
                  message: '${i + 1} 号  ${stock[i]}  Ø${profile['nozzle'][i]}',
                  child: InkWell(
                    onTap: () => change(() {
                      slot = i;
                      tab = 1;
                    }),
                    child: Container(
                      height: 35,
                      margin: const EdgeInsets.only(right: 3),
                      decoration: BoxDecoration(
                        border: Border.all(
                          color: !bare && i == tool ? mint : line,
                          width: 1.4,
                        ),
                        borderRadius: BorderRadius.circular(5),
                        color: soft,
                      ),
                      child: Column(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: [
                          Container(height: 6, width: 16, color: swatch(i)),
                          txt(
                            '${i + 1}',
                            mono: true,
                            c: !bare && i == tool ? mint : muted,
                            size: 12,
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
      gap(9),
      Row(
        children: [
          txt(
            bare
                ? '滑车空载   T${state['cycle']['from']} → T${state['cycle']['to']}'
                : 'T$tool   ${stock[tool]}  ·  Ø${profile['nozzle'][tool]} mm',
            size: 12,
          ),
          const Spacer(),
          if (!bare)
            txt(
              '${execution ? '消耗' : '预计'} ${fmt(mass(tool), 2)} g',
              c: muted,
              size: 12,
            ),
        ],
      ),
      gap(14),
      InkWell(
        onTap: () => change(() => tab = 3),
        child: tile(
          Row(
            children: [
              Icon(
                info['count'] == 0
                    ? Icons.check_circle_outline
                    : Icons.warning_amber_outlined,
                size: 17,
                color: info['count'] == 0 ? mint : amber,
              ),
              gap(7),
              txt(
                info['count'] == 0 ? '路径预检无告警' : '路径预检  ${info['count']} 条告警',
                size: 12,
              ),
              const Spacer(),
              const Icon(Icons.chevron_right, color: muted, size: 17),
            ],
          ),
          pad: 9,
        ),
      ),
    ];
  }

  List<Widget> supply() => [
    section(
      execution ? 'AMS 3H 独立进料' : 'AMS 3H 预览余量',
      profile['nine'] ? '九色换装' : '出厂配置',
    ),
    for (int i = 0; i < 9; i++)
      InkWell(
        onTap: () => change(() => slot = i),
        child: Container(
          color: i == slot ? soft : null,
          padding: const EdgeInsets.symmetric(vertical: 9, horizontal: 5),
          child: Row(
            children: [
              Icon(Icons.album, color: swatch(i), size: 23),
              gap(5),
              txt('${i + 1}', mono: true),
              gap(10),
              Expanded(
                child: txt(
                  stock[i],
                  size: 12,
                  c: !bare && i == tool ? mint : ink,
                ),
              ),
              txt('${fmt(state['temp'][i][0], 0)} °C', size: 12, c: muted),
              gap(10),
              txt(
                '${fmt(grams[i] - mass(i))} g',
                size: 12,
                c: mass(i) > grams[i] ? amber : ink,
              ),
            ],
          ),
        ),
      ),
    gap(10),
    section(
      '${slot + 1} 号  ·  ${slot == 7 && !profile['nine'] ? '2.85 mm 直通' : '1.75 mm'}',
      'Ø${profile['nozzle'][slot]} mm',
    ),
    pair(
      '沉积 / 额外送料',
      '${fmt(info['deposited'][slot] * materials[stock[slot]]! / 1000, 2)} / ${fmt(info['purge'][slot] * materials[stock[slot]]! / 1000, 2)} g',
    ),
    pair(
      '喷温参考 · 模拟',
      '${fmt(info['quality']['slots'][slot]['lo'], 0)} – ${fmt(info['quality']['slots'][slot]['hi'], 0)} °C',
    ),
    pair('超出范围', '${info['quality']['slots'][slot]['outside']} 段'),
    pair('预计用量', '${fmt(mass(slot, finalValue: true), 2)} g'),
    Row(
      children: [
        Expanded(
          child: Semantics(
            container: true,
            child: DropdownButton<String>(
              isExpanded: true,
              value: stock[slot],
              items: [
                for (final s in materials.keys.where(
                  (v) => v != 'TPU 75A' || slot == 7 && !profile['nine'],
                ))
                  DropdownMenuItem(value: s, child: Text(s)),
              ],
              onChanged: slot == 7 && !profile['nine']
                  ? null
                  : (v) => materialChanged(slot, v!),
            ),
          ),
        ),
        gap(10),
        button(Icons.refresh, '设置卷重', weight, small: true),
      ],
    ),
    gap(14),
    section('双槽烘干', '示意位 8 / 9  ·  °C'),
    for (int i = 0; i < 2; i++)
      Row(
        children: [
          txt(
            '槽 ${i + 8}   ${fmt(dry[i] == 0 ? 25 : math.min(dry[i], 25 + state['time'] * 0.12), 0)} °C',
          ),
          Expanded(
            child: Semantics(
              container: true,
              child: Slider(
                value: dry[i].toDouble(),
                max: 85,
                divisions: 17,
                onChanged: (v) => change(() => dry[i] = v < 25 ? 0 : v.round()),
              ),
            ),
          ),
          txt(dry[i] == 0 ? '关闭' : '${dry[i]}°'),
        ],
      ),
    const Text(
      '卷重按任务开始时计。烘干曲线从任务起点估算，不计算含水率。',
      style: TextStyle(fontSize: 12, color: muted),
    ),
    if (held != null)
      button(Icons.build_outlined, '处理换头故障', () => selectPanel(3), on: true)
    else if (fault.isNotEmpty)
      button(Icons.restart_alt, '复位告警', reset, on: true),
  ];
  List<Widget> program() => [
    section('G-code', '${info['lines']} 行'),
    tile(
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          for (int i = 0; i < state['code'].length; i++)
            InkWell(
              onTap: () => jump(ln: state['lo'] + i + 1),
              child: Container(
                width: double.infinity,
                padding: const EdgeInsets.symmetric(vertical: 10),
                child: Text(
                  '${state['lo'] + i + 1}  ${state['code'][i]}',
                  style: TextStyle(
                    fontFamily: 'Consolas',
                    fontSize: 13,
                    color: state['lo'] + i + 1 == state['line'] ? mint : muted,
                  ),
                ),
              ),
            ),
        ],
      ),
    ),
    gap(12),
    button(Icons.pin_outlined, '定位程序行', gotoLine),
    gap(15),
    ...changesPanel(),
  ];
  void reset() {
    if (recheck) {
      selectPanel(3);
      return;
    }
    if (held != null) {
      selectPanel(3);
      message('请恢复换头信号并复检');
      return;
    }
    if (door) {
      message('请先在整机视图关闭前门');
      return;
    }
    if (exhausted != null && grams[exhausted!] <= exhaustedMass + 0.000001) {
      message('请先增加 ${exhausted! + 1} 号槽卷重');
      return;
    }
    if (exhausted != null && !execution) resumePoint();
    change(() {
      fault = '';
      exhausted = null;
    });
  }

  List<Widget> diagnostics() => [
    ...recoveryPanel(),
    if (!recheck) ...[
      ...changerPanel(),
      if (held == null && fault.isEmpty) ...[
        if (!blocked) ...processPanel(),
        ...calibrationPanel(),
      ],
    ],
    section('任务预检', info['preflight']),
    pair('几何采样', '${info["coverage"]["samples"]} 点'),
    pair('已执行 / 总时长', '${clock(through)} / ${clock(total)}'),
    if (blocked)
      const Text(
        '预检存在阻断项，仅可回放路径。请核对下方告警并修改源文件。',
        style: TextStyle(color: amber, height: 1.5),
      )
    else if (held == null && !execution && clockwork!.demo == null)
      button(
        Icons.restore,
        through == 0 ? '回到起点' : '返回执行位置',
        resumePoint,
        small: true,
      ),
    pair('运动段', '${info['segments']}'),
    pair('请求峰值流量', '${fmt(info['peak'], 2)} mm³/s'),
    pair(
      '预计耗材',
      '${fmt(List.generate(9, (i) => mass(i, finalValue: true)).reduce((a, b) => a + b), 2)} g',
    ),
    pair('任务时长', clock(total)),
    gap(10),
    if (recoveryEnabled && !recheck) ...recoveryControls(),
    if (held == null && !recheck) ...[
      section('故障演练', fault == '' ? '正常' : fault),
      for (final s in ['前门打开', '断料', '喷嘴堵塞', '裹头'])
        ListTile(
          dense: true,
          title: txt(s),
          trailing: const Icon(Icons.play_circle_outline, size: 18),
          onTap: () => change(() {
            playing = false;
            if (exhausted != null) return;
            enforcing = false;
            fault = s;
            door = s == '前门打开';
            if (door) {
              cam = 1;
              zoom = 1;
              dx = 0;
              dy = 0;
            }
          }),
        ),
      if (fault != '' || door) ...[
        if (door)
          button(
            Icons.door_front_door_outlined,
            '关闭前门',
            () => change(() => door = false),
          ),
        Text(
          door
              ? '关闭模拟门并复位。'
              : fault.contains('断料')
              ? '在供料页核对卷重并补料，随后复位。'
              : '暂停并核对挤出通道、喷嘴与材料参数，再复位。',
          style: const TextStyle(color: amber),
        ),
        button(Icons.restart_alt, '复位告警', reset, on: true),
      ],
      const Divider(height: 25),
    ],
    section('路径告警', '${info['count']} 条'),
    if (info['count'] == 0)
      const Text(
        '未触发预检规则。已检查换头和收尾轨迹。0.5 mm 网格及简化包络仅供筛查，不能排除所有干涉。',
        style: TextStyle(color: muted, height: 1.6),
      ),
    for (final a in info['warnings'])
      ListTile(
        contentPadding: EdgeInsets.zero,
        title: Text(a[1], style: const TextStyle(fontSize: 13, color: amber)),
        subtitle: Text('第 ${a[0]} 行'),
        onTap: () {
          if (a[1].contains('悬空') || a[1].contains('干涉')) {
            view(4);
            color = 4;
            single = false;
          }
          jump(ln: a[0], end: true);
        },
      ),
    if (info['count'] > 160) txt('仅显示前 160 条', c: muted),
    gap(16),
    button(Icons.download_outlined, '导出 JSON 报告', () => save('report')),
  ];
  Widget timeline() => Container(
    height: 77,
    color: panel,
    padding: const EdgeInsets.symmetric(horizontal: 16),
    child: Row(
      children: [
        button(Icons.first_page, '', () => jump(t: 0), tip: '回到起点  Home'),
        button(
          Icons.skip_previous_rounded,
          '',
          () => jump(step: state['i'] - 1),
          tip: '上一段  ←',
        ),
        gap(4),
        Semantics(
          container: true,
          child: IconButton.filled(
            onPressed: play,
            tooltip: playing
                ? '暂停  Space'
                : blocked || !execution && time > 0 && !atEnd
                ? '预览回放  Space'
                : '执行仿真  Space',
            style: IconButton.styleFrom(
              backgroundColor: mint,
              foregroundColor: bg,
            ),
            icon: Icon(
              playing ? Icons.pause_rounded : Icons.play_arrow_rounded,
              size: 27,
            ),
          ),
        ),
        gap(4),
        button(Icons.skip_next_rounded, '', nextStep, tip: '下一段  →'),
        button(Icons.last_page, '', () => jump(t: total), tip: '跳至末尾  End'),
        gap(9),
        Semantics(
          container: true,
          child: DropdownButton<double>(
            underline: const SizedBox.shrink(),
            value: rate,
            items: [
              for (final n in rates)
                DropdownMenuItem(
                  value: n.toDouble(),
                  child: txt('$n×', mono: true, bold: true),
                ),
            ],
            onChanged: (v) => change(() => rate = v!),
          ),
        ),
        gap(16),
        Expanded(
          child: ValueListenableBuilder<int>(
            valueListenable: frameTick,
            builder: (_, _, _) => Row(
              children: [
                txt(clock(time), mono: true),
                Expanded(
                  child: Semantics(
                    container: true,
                    child: Slider(
                      value: time.clamp(0, total),
                      max: total,
                      onChanged: (v) => jump(t: v),
                    ),
                  ),
                ),
                txt(clock(total), c: muted, mono: true),
                gap(20),
                const VerticalDivider(indent: 21, endIndent: 21),
                gap(6),
                button(
                  Icons.keyboard_arrow_down,
                  '',
                  () => jump(layer: state['layer'] - 1),
                  tip: '上一层  ↓',
                ),
                InkWell(
                  onTap: gotoLayer,
                  child: txt('层  ${state['layer']} / ${info['layers']}'),
                ),
                button(
                  Icons.keyboard_arrow_up,
                  '',
                  () => jump(layer: state['layer'] + 1),
                  tip: '下一层  ↑',
                ),
              ],
            ),
          ),
        ),
      ],
    ),
  );
  Widget status() => Container(
    height: 28,
    padding: const EdgeInsets.symmetric(horizontal: 18),
    child: Row(
      children: [
        txt('●  离线仿真', c: mint, size: 11),
        gap(19),
        txt('H3C    /    330 × 320 × 325 mm', size: 11, c: muted),
        gap(19),
        ValueListenableBuilder<int>(
          valueListenable: frameTick,
          builder: (_, _, _) => txt(
            '行  ${state['line']}    ·    ${state['cycle']?['empty'] == true ? '滑车空载' : 'T$tool'}    ·    ${state['mode']}',
            size: 11,
            c: muted,
          ),
        ),
        const Spacer(),
        txt('左键旋转    右键平移    滚轮缩放    双击复位    空格播放', c: muted, size: 11),
      ],
    ),
  );
}

class Graph extends CustomPainter {
  final List points;
  final double progress;
  Graph(this.points, this.progress);
  @override
  bool shouldRepaint(Graph old) =>
      old.progress != progress || points != old.points;
  @override
  void paint(Canvas canvas, Size size) {
    final p = Paint()
      ..color = line
      ..strokeWidth = 1;
    for (int i = 0; i <= 3; i++) {
      final y = i * size.height / 3;
      canvas.drawLine(Offset(0, y), Offset(size.width, y), p);
    }
    for (int k = 0; k < 3; k++) {
      final path = Path();
      for (int i = 0; i < points.length; i++) {
        final double y = size.height * (1 - points[i][k] / 350);
        if (i == 0) {
          path.moveTo(0, y);
        } else {
          path.lineTo(size.width * i / (points.length - 1), y);
        }
      }
      canvas.drawPath(
        path,
        p
          ..style = PaintingStyle.stroke
          ..color = [amber, mint, blue][k]
          ..strokeWidth = 1.6,
      );
    }
    canvas.drawRect(
      Rect.fromLTRB(size.width * progress, 0, size.width, size.height),
      Paint()..color = panel.withValues(alpha: 0.64),
    );
    canvas.drawLine(
      Offset(size.width * progress, 0),
      Offset(size.width * progress, size.height),
      p
        ..color = ink
        ..strokeWidth = 1,
    );
  }
}
