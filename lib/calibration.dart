part of 'main.dart';

extension _SetupDialog on _ConsoleState {
  void inspectFirst() {
    view(3);
    color = 4;
    single = true;
    jump(t: info['survey']['end']);
  }

  Future<void> calibrate() async {
    if (loading || changing) return;
    if (fault.isNotEmpty || door || recheck) {
      message('请先处理故障、关门并完成续打核对');
      return;
    }
    change(() => playing = false);
    final next = await showDialog<Json>(
      context: context,
      barrierColor: const Color(0xaa07090d),
      builder: (_) => RepaintBoundary(
        key: calibrationFrame,
        child: _Calibration(
          engine,
          profile['setup'],
          info['survey'],
          tool,
          through > 0,
          key: calibrationKey,
        ),
      ),
    );
    if (next != null && mounted) {
      await load({
        'rebuild': true,
        'profile': {...profile, 'setup': next},
        'time': time,
      });
      if (mounted && !loading) {
        selectPanel(3);
      }
    }
  }

  List<Widget> calibrationPanel() {
    final Json result = info['survey'];
    final bool pass = result['pass'];
    return [
      section(
        '校准与首层',
        pass
            ? '间隙通过'
            : result['complete']
            ? '偏差超限'
            : '检查不完整',
      ),
      pair(
        '首层间隙',
        '${fmt(result['min'], 3)} – ${fmt(result['max'], 3)} mm',
        c: pass ? mint : amber,
      ),
      pair('最大 XY 偏移', '${fmt(result['xy'], 3)} mm'),
      Row(
        children: [
          button(Icons.tune, '九头校准与调平', calibrate, on: true, small: true),
          gap(8),
          button(Icons.layers_outlined, '查看首层', inspectFirst, small: true),
        ],
      ),
      const Divider(height: 22),
    ];
  }
}

class _Calibration extends StatefulWidget {
  final Engine engine;
  final Json setup, survey;
  final int tool;
  final bool started;
  const _Calibration(
    this.engine,
    this.setup,
    this.survey,
    this.tool,
    this.started, {
    super.key,
  });
  @override
  State<_Calibration> createState() => _CalibrationState();
}

class _CalibrationState extends State<_Calibration> {
  late Json draft = jsonDecode(jsonEncode(widget.setup));
  late Json data = widget.survey;
  late int selected = widget.tool;
  bool pending = false;
  String failure = '';
  int revision = 0;
  Future<void> measure() async {
    final seq = ++revision;
    setState(() {
      pending = true;
      failure = '';
    });
    try {
      final result = await widget.engine.call({'op': 'survey', 'setup': draft});
      if (mounted && revision == seq) {
        setState(() {
          data = result;
          pending = false;
        });
      }
    } catch (e) {
      if (mounted && revision == seq) {
        setState(() {
          failure = e.toString();
          pending = false;
        });
      }
    }
  }

  Future<void> toggle(String flag) async {
    draft[flag] = !draft[flag];
    await measure();
  }

  void accept() {
    if (!pending && failure.isEmpty) Navigator.pop(context, draft);
  }

  void preset(bool tilted) {
    draft = {
      'align': false,
      'level': false,
      'offsets': [
        for (int n = 0; n < 9; n++)
          tilted
              ? [
                  .192 - (n % 3) * .155,
                  .118 - (n ~/ 3) * .104,
                  n.isEven ? .081 : -.062,
                ]
              : [0.0, 0.0, 0.0],
      ],
      'bed': tilted ? [.124, -.092, .082] : [0.0, 0.0, 0.0],
    };
    measure();
  }

  Widget adjust(String title, List values, int index, String flag) {
    final value = (values[index] as num).toDouble();
    final bound = flag == 'align' ? 1.0 : .5;
    return SizedBox(
      height: 36,
      child: Row(
        children: [
          SizedBox(width: 60, child: txt(title, size: 12, c: muted)),
          Expanded(
            child: Slider(
              value: value.clamp(-bound, bound),
              min: -bound,
              max: bound,
              divisions: (bound * 400).round(),
              onChanged: (d) => setState(() {
                revision++;
                pending = true;
                values[index] = d;
                draft[flag] = false;
              }),
              onChangeEnd: (_) => measure(),
            ),
          ),
          gap(6),
          Container(
            width: 64,
            padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
            alignment: Alignment.centerRight,
            decoration: BoxDecoration(
              color: bg,
              borderRadius: BorderRadius.circular(5),
              border: Border.all(color: line),
            ),
            child: txt(fmt(value, 3), mono: true, size: 12),
          ),
        ],
      ),
    );
  }

  Widget metric(String title, String value, bool ok) => Expanded(
    child: modalCard(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
      borderColor: ok
          ? mint.withValues(alpha: 0.25)
          : amber.withValues(alpha: 0.3),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Container(
                width: 6,
                height: 6,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: ok ? mint : amber,
                ),
              ),
              gap(6),
              Expanded(child: txt(title, size: 11.5, c: muted)),
            ],
          ),
          gap(6),
          txt(value, bold: true, mono: true, c: ok ? mint : amber, size: 14.5),
        ],
      ),
    ),
  );
  @override
  Widget build(BuildContext context) {
    final Json s = draft;
    final List bed = s['bed'], offsets = s['offsets'], table = data['grid'];
    final List residual = data['residual'][selected];
    return modalShell(
      width: 788,
      icon: Icons.grid_on_rounded,
      title: '九头校准与热床调平',
      subtitle: modalBadge('模拟测量  /  mm', mono: true),
      headerTrailing: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          button(
            Icons.science_outlined,
            '模拟装配偏差',
            () => preset(true),
            small: true,
          ),
          button(
            Icons.restart_alt,
            '理想机位',
            () => preset(false),
            small: true,
          ),
        ],
      ),
      onClose: () => Navigator.pop(context),
      body: SingleChildScrollView(
        padding: const EdgeInsets.all(18),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          mainAxisSize: MainAxisSize.min,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(
                  child: modalCard(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          children: [
                            txt('喷嘴偏移', bold: true, size: 13.5),
                            const Spacer(),
                            modalBadge(
                              s['align'] ? '已补偿' : '原始偏移',
                              c: s['align'] ? mint : muted,
                            ),
                          ],
                        ),
                        gap(10),
                        Container(
                          padding: const EdgeInsets.all(2),
                          decoration: BoxDecoration(
                            color: bg,
                            borderRadius: BorderRadius.circular(7),
                            border: Border.all(color: line),
                          ),
                          child: Row(
                            children: [
                              for (int n = 0; n < 9; n++)
                                Expanded(
                                  child: InkWell(
                                    borderRadius: BorderRadius.circular(5),
                                    onTap: () => setState(() => selected = n),
                                    child: AnimatedContainer(
                                      duration: const Duration(
                                        milliseconds: 120,
                                      ),
                                      alignment: Alignment.center,
                                      height: 28,
                                      margin: const EdgeInsets.all(1),
                                      decoration: BoxDecoration(
                                        color: n == selected
                                            ? mint
                                            : Colors.transparent,
                                        borderRadius: BorderRadius.circular(5),
                                      ),
                                      child: txt(
                                        'T$n',
                                        mono: true,
                                        size: 11.5,
                                        bold: n == selected,
                                        c: n == selected
                                            ? bg
                                            : data['used'][n]
                                            ? ink
                                            : muted.withValues(alpha: 0.65),
                                      ),
                                    ),
                                  ),
                                ),
                            ],
                          ),
                        ),
                        gap(10),
                        for (int i = 0; i < 3; i++)
                          adjust(
                            ['X 轴', 'Y 轴', 'Z 轴'][i],
                            offsets[selected],
                            i,
                            'align',
                          ),
                        gap(10),
                        Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 10,
                            vertical: 8,
                          ),
                          decoration: BoxDecoration(
                            color: bg,
                            borderRadius: BorderRadius.circular(7),
                            border: Border.all(color: line),
                          ),
                          child: Row(
                            children: [
                              txt('有效偏移  X / Y / Z', size: 11.5, c: muted),
                              const Spacer(),
                              txt(
                                residual.map((e) => fmt(e, 3)).join(' / '),
                                mono: true,
                                size: 12,
                              ),
                            ],
                          ),
                        ),
                        gap(12),
                        SizedBox(
                          width: double.infinity,
                          child: OutlinedButton.icon(
                            style: OutlinedButton.styleFrom(
                              foregroundColor: s['align'] ? muted : mint,
                              backgroundColor: s['align']
                                  ? null
                                  : mint.withValues(alpha: 0.08),
                              side: BorderSide(
                                color: s['align']
                                    ? line
                                    : mint.withValues(alpha: 0.45),
                              ),
                            ),
                            onPressed: () => toggle('align'),
                            icon: const Icon(
                              Icons.center_focus_strong,
                              size: 16,
                            ),
                            label: Text(
                              s['align'] ? '取消九头补偿' : '校准全部九头',
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
                gap(12),
                Expanded(
                  child: modalCard(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          children: [
                            txt('热床测点   5 × 5', bold: true, size: 13.5),
                            const Spacer(),
                            modalBadge(
                              s['level'] ? '网格补偿开启' : '原始高度',
                              c: s['level'] ? mint : muted,
                            ),
                          ],
                        ),
                        gap(10),
                        Container(
                          padding: const EdgeInsets.all(3),
                          decoration: BoxDecoration(
                            color: bg,
                            borderRadius: BorderRadius.circular(8),
                            border: Border.all(color: line),
                          ),
                          child: Column(
                            children: [
                              for (final row in table.reversed)
                                Row(
                                  children: [
                                    for (final double v in row)
                                      Expanded(
                                        child: Container(
                                          height: 23,
                                          margin: const EdgeInsets.all(1.5),
                                          alignment: Alignment.center,
                                          decoration: BoxDecoration(
                                            borderRadius: BorderRadius.circular(
                                              4,
                                            ),
                                            color:
                                                (v < 0
                                                        ? const Color(
                                                            0xff55aaff,
                                                          )
                                                        : amber)
                                                    .withValues(
                                                      alpha:
                                                          .08 +
                                                          .52 *
                                                              (v.abs() / .32)
                                                                  .clamp(0, 1),
                                                    ),
                                          ),
                                          child: txt(
                                            fmt(v, 3),
                                            mono: true,
                                            size: 11,
                                          ),
                                        ),
                                      ),
                                  ],
                                ),
                            ],
                          ),
                        ),
                        gap(6),
                        txt('前侧   ·   蓝色偏低，橙色偏高', size: 11, c: muted),
                        gap(6),
                        for (int i = 0; i < 3; i++)
                          adjust(
                            ['左右倾斜', '前后倾斜', '中心起伏'][i],
                            bed,
                            i,
                            'level',
                          ),
                        gap(8),
                        SizedBox(
                          width: double.infinity,
                          child: OutlinedButton.icon(
                            style: OutlinedButton.styleFrom(
                              foregroundColor: s['level'] ? muted : mint,
                              backgroundColor: s['level']
                                  ? null
                                  : mint.withValues(alpha: 0.08),
                              side: BorderSide(
                                color: s['level']
                                    ? line
                                    : mint.withValues(alpha: 0.45),
                              ),
                            ),
                            onPressed: () => toggle('level'),
                            icon: const Icon(Icons.grid_view, size: 16),
                            label: Text(s['level'] ? '取消网格补偿' : '自动调平'),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ],
            ),
            gap(12),
            Row(
              children: [
                metric('最大 XY 偏移', fmt(data['xy'], 3), data['xy'] <= .1),
                gap(10),
                metric(
                  '首层间隙范围',
                  '${fmt(data['min'], 3)} – ${fmt(data['max'], 3)}',
                  data['pass'],
                ),
                gap(10),
                metric('最大间隙偏差', fmt(data['peak'], 3), data['pass']),
                gap(10),
                metric(
                  '首层采样  ${data['samples']} 点',
                  pending
                      ? '测量中'
                      : !data['complete']
                      ? '未查完'
                      : data['pass']
                      ? '通过'
                      : '仅可预览',
                  data['pass'],
                ),
              ],
            ),
            gap(12),
            Row(
              children: [
                Icon(
                  failure.isNotEmpty
                      ? Icons.warning_amber_rounded
                      : Icons.info_outline,
                  size: 15,
                  color: failure.isNotEmpty ? amber : muted,
                ),
                gap(7),
                Expanded(
                  child: Text(
                    failure.isNotEmpty
                        ? failure
                        : '模拟容差为 XY 0.10 mm、Z 0.05 mm，首层间隙偏差不超过层高的 25%。修改偏差会取消对应补偿。',
                    style: TextStyle(
                      color: failure.isNotEmpty ? amber : muted,
                      fontSize: 12,
                    ),
                  ),
                ),
              ],
            ),
            if (widget.started) ...[
              gap(8),
              modalCard(
                padding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 8,
                ),
                color: amber.withValues(alpha: 0.08),
                borderColor: amber.withValues(alpha: 0.35),
                child: Row(
                  children: [
                    const Icon(
                      Icons.warning_amber_rounded,
                      size: 16,
                      color: amber,
                    ),
                    gap(8),
                    const Text(
                      '应用会重建任务并清空本次执行进度。',
                      style: TextStyle(color: amber, fontSize: 12),
                    ),
                  ],
                ),
              ),
            ],
          ],
        ),
      ),
      footer: Row(
        mainAxisAlignment: MainAxisAlignment.end,
        children: [
          OutlinedButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('取消'),
          ),
          gap(10),
          FilledButton.icon(
            onPressed: pending || failure.isNotEmpty ? null : accept,
            icon: const Icon(Icons.check_rounded, size: 17),
            label: const Text('应用并重新预检'),
          ),
        ],
      ),
    );
  }
}
