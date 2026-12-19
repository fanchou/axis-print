part of 'main.dart';

extension _Dialogs on _ConsoleState {
  Future<void> open() async {
    change(() => playing = false);
    final f = await openFile(
      acceptedTypeGroups: const [
        XTypeGroup(
          label: '打印任务',
          extensions: ['aprint', 'gcode', 'gco', 'gc', 'stl', '3mf', 'txt'],
        ),
      ],
    );
    if (f != null && mounted) {
      await load({'open': f.path, 'name': f.name, 'profile': profile});
    }
  }

  Future<void> save(String kind) async {
    if (kind == 'recover') {
      await restorePoint();
      return;
    }
    change(() => playing = false);
    if (seeking || seek.isNotEmpty) {
      message('正在定位，请稍后保存');
      return;
    }
    if (kind == 'video') {
      final file = await getSaveLocation(
        suggestedName: 'AXIS-Print.mp4',
        acceptedTypeGroups: const [
          XTypeGroup(label: 'MP4 视频', extensions: ['mp4']),
        ],
      );
      if (file == null || !mounted) return;
      message('正在渲染导出 120 帧打印动画，请稍候…');
      try {
        final r = await engine.call({
          'op': 'export_video',
          'path': file.path,
          'w': 1280,
          'h': 720,
          'frames': 120,
          'fps': 30,
          'camera': {
            'view': cam,
            'surface': surface,
            'finish': finish,
            'pixels': 720.0,
            'fast': false,
            'yaw': yaw,
            'pitch': pitch,
            'zoom': zoom,
            'dx': dx,
            'dy': dy,
            'color': color,
            'trails': trails,
            'dry': dry,
            'single': false,
            'door': door,
            'ams': ams,
            'rack_open': rackOpen,
            'rack_inside': rackInside,
          },
        });
        if (mounted) {
          final modeLabel = r['mode'] == 'mp4' ? 'MP4 动画' : '帧序列';
          message('已导出 $modeLabel（${r['frames']} 帧）  ${r['path']}');
        }
      } catch (e) {
        if (mounted) message(e);
      }
      return;
    }
    final ext = {'project': 'aprint', 'report': 'json', 'code': 'gcode'}[kind]!;
    final file = await getSaveLocation(
      suggestedName: 'AXIS-Print.$ext',
      acceptedTypeGroups: [
        XTypeGroup(label: ext, extensions: [ext]),
      ],
    );
    if (file == null) return;
    try {
      await engine.call({
        'op': 'save',
        'path': file.path,
        'kind': kind,
        'time': time,
        'extra': extra,
        if (kind == 'report') ...runContext,
      });
      message('已保存  ${file.path}');
    } catch (e) {
      message(e);
    }
  }

  Future<void> plateDialog() async {
    if (loading || info['isStl'] != true) return;
    change(() => playing = false);
    final List<dynamic> items = List<dynamic>.from(
      info['plate'] as List? ?? [
        {'name': info['name'] ?? '当前模型', 'tool': 0},
      ],
    );
    final colors = [
      for (final c in profile['colors'] as List)
        Color(0xff000000 | (c as int)),
    ];
    await showDialog<void>(
      context: context,
      barrierColor: const Color(0xaa07090d),
      builder: (c) => modalShell(
        width: 560,
        icon: Icons.dashboard_customize_outlined,
        title: '多件排盘管理',
        subtitle: modalBadge('${items.length} 件', c: mint, mono: true),
        onClose: () => Navigator.pop(c),
        body: SingleChildScrollView(
          padding: const EdgeInsets.all(18),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              for (int i = 0; i < items.length; i++) ...[
                if (i > 0) gap(8),
                modalCard(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 12,
                    vertical: 10,
                  ),
                  child: Row(
                    children: [
                      Container(
                        width: 10,
                        height: 10,
                        decoration: BoxDecoration(
                          shape: BoxShape.circle,
                          color: colors[((items[i]['tool'] as num?)?.toInt() ?? 0)
                              .clamp(0, 8)],
                        ),
                      ),
                      gap(10),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            txt(
                              '${items[i]['name'] ?? '模型 ${i + 1}'}',
                              bold: true,
                              size: 13,
                            ),
                            gap(2),
                            txt(
                              '打印头 T${((items[i]['tool'] as num?)?.toInt() ?? 0) + 1}',
                              c: muted,
                              size: 11.5,
                              mono: true,
                            ),
                          ],
                        ),
                      ),
                      for (int t = 0; t < 9; t++)
                        Padding(
                          padding: const EdgeInsets.only(left: 4),
                          child: InkWell(
                            borderRadius: BorderRadius.circular(5),
                            onTap: () async {
                              Navigator.pop(c);
                              await load({
                                'snapshot': original['snapshot'],
                                'baseName': info['name'],
                                'plateOp': 'set_tool',
                                'index': i,
                                'tool': t,
                                'profile': profile,
                                'fraction': 1.0,
                              });
                            },
                            child: Container(
                              width: 22,
                              height: 22,
                              alignment: Alignment.center,
                              decoration: BoxDecoration(
                                color:
                                    ((items[i]['tool'] as num?)?.toInt() ?? 0) ==
                                        t
                                    ? colors[t].withValues(alpha: 0.28)
                                    : bg,
                                borderRadius: BorderRadius.circular(5),
                                border: Border.all(
                                  color:
                                      ((items[i]['tool'] as num?)?.toInt() ??
                                              0) ==
                                          t
                                      ? colors[t]
                                      : line,
                                ),
                              ),
                              child: txt(
                                '${t + 1}',
                                size: 10.5,
                                mono: true,
                                bold:
                                    ((items[i]['tool'] as num?)?.toInt() ?? 0) ==
                                    t,
                              ),
                            ),
                          ),
                        ),
                      if (items.length > 1) ...[
                        gap(6),
                        IconButton(
                          tooltip: '移出热床',
                          icon: const Icon(
                            Icons.delete_outline,
                            size: 18,
                            color: muted,
                          ),
                          onPressed: () async {
                            Navigator.pop(c);
                            await load({
                              'snapshot': original['snapshot'],
                              'baseName': info['name'],
                              'plateOp': 'remove',
                              'index': i,
                              'profile': profile,
                              'fraction': 1.0,
                            });
                          },
                        ),
                      ],
                    ],
                  ),
                ),
              ],
              gap(10),
              txt(
                '支持在同一热床上追加多个 STL / 3MF 并分别指派 1–9 号打印头，自动按 12 mm 间距排盘居中。',
                c: muted,
                size: 12,
              ),
            ],
          ),
        ),
        footer: Row(
          children: [
            OutlinedButton.icon(
              onPressed: () async {
                Navigator.pop(c);
                final f = await openFile(
                  acceptedTypeGroups: const [
                    XTypeGroup(label: '3D 模型', extensions: ['stl', '3mf']),
                  ],
                );
                if (f != null && mounted) {
                  await load({
                    'snapshot': original['snapshot'],
                    'baseName': info['name'],
                    'append': f.path,
                    'appendName': f.name,
                    'profile': profile,
                    'fraction': 1.0,
                  });
                }
              },
              icon: const Icon(Icons.add, size: 16),
              label: const Text('追加模型'),
            ),
            gap(8),
            OutlinedButton.icon(
              onPressed: () async {
                Navigator.pop(c);
                await load({
                  'snapshot': original['snapshot'],
                  'baseName': info['name'],
                  'plateOp': 'auto_arrange',
                  'profile': profile,
                  'fraction': 1.0,
                });
              },
              icon: const Icon(Icons.grid_view_rounded, size: 15),
              label: const Text('自动排盘'),
            ),
            const Spacer(),
            FilledButton(
              onPressed: () => Navigator.pop(c),
              child: const Text('完成'),
            ),
          ],
        ),
      ),
    );
  }

  Future<void> library() async {
    if (choosing || loading) return;
    choosing = true;
    change(() => playing = false);
    try {
      final items = await catalog;
      if (!mounted) return;
      final choice = await showDialog<SampleChoice>(
        context: context,
        barrierColor: const Color(0xaa07090d),
        builder: (_) => RepaintBoundary(
          key: libraryKey,
          child: SampleLibrary(items, selected: lastSelection),
        ),
      );
      if (choice != null && mounted) {
        await sample(choice.id, startPrint: choice.print);
      }
    } catch (e) {
      message(e);
    } finally {
      choosing = false;
    }
  }

  Future<int?> number(String title, int min, int max, int value) async {
    change(() => playing = false);
    final input = TextEditingController(text: '$value');
    input.selection = TextSelection(
      baseOffset: 0,
      extentOffset: input.text.length,
    );
    try {
      return await showDialog<int>(
        context: context,
        barrierColor: const Color(0xaa07090d),
        builder: (c) => StatefulBuilder(
          builder: (c, set) {
            final parsed = int.tryParse(input.text.trim());
            final valid = parsed != null && parsed >= min && parsed <= max;
            void submit() {
              if (valid) Navigator.pop(c, parsed);
            }

            void step(int delta) {
              final next = ((parsed ?? value) + delta).clamp(min, max);
              input.text = '$next';
              input.selection = TextSelection.collapsed(
                offset: input.text.length,
              );
              set(() {});
            }

            return RepaintBoundary(
              key: dialogFrame,
              child: modalShell(
                width: 396,
                icon: Icons.pin_outlined,
                title: title,
                subtitle: modalBadge('$min – $max', mono: true),
                onClose: () => Navigator.pop(c),
                body: Padding(
                  padding: const EdgeInsets.all(18),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      Row(
                        children: [
                          Expanded(
                            child: TextField(
                              autofocus: true,
                              controller: input,
                              keyboardType: TextInputType.number,
                              style: const TextStyle(
                                fontFamily: 'Consolas',
                                fontSize: 16,
                                fontWeight: FontWeight.w600,
                                color: ink,
                                fontFeatures: [FontFeature.tabularFigures()],
                              ),
                              decoration: InputDecoration(
                                hintText: '$value',
                                hintStyle: const TextStyle(color: muted),
                                errorText: input.text.isEmpty || valid
                                    ? null
                                    : '请输入 $min – $max 之间的整数',
                              ),
                              onChanged: (_) => set(() {}),
                              onSubmitted: (_) => submit(),
                            ),
                          ),
                          gap(8),
                          Container(
                            decoration: BoxDecoration(
                              color: dialogSurface,
                              borderRadius: BorderRadius.circular(8),
                              border: Border.all(color: line),
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                InkWell(
                                  borderRadius: const BorderRadius.horizontal(
                                    left: Radius.circular(7),
                                  ),
                                  onTap: () => step(-1),
                                  child: const SizedBox(
                                    width: 36,
                                    height: 44,
                                    child: Icon(
                                      Icons.remove,
                                      size: 16,
                                      color: muted,
                                    ),
                                  ),
                                ),
                                Container(width: 1, height: 22, color: line),
                                InkWell(
                                  borderRadius: const BorderRadius.horizontal(
                                    right: Radius.circular(7),
                                  ),
                                  onTap: () => step(1),
                                  child: const SizedBox(
                                    width: 36,
                                    height: 44,
                                    child: Icon(
                                      Icons.add,
                                      size: 16,
                                      color: muted,
                                    ),
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ],
                      ),
                      gap(10),
                      Row(
                        children: [
                          const Icon(
                            Icons.keyboard_return,
                            size: 13,
                            color: muted,
                          ),
                          gap(6),
                          txt(
                            '允许范围 $min – $max，按 Enter 确认',
                            size: 12,
                            c: muted,
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
                footer: Row(
                  mainAxisAlignment: MainAxisAlignment.end,
                  children: [
                    OutlinedButton(
                      onPressed: () => Navigator.pop(c),
                      child: const Text('取消'),
                    ),
                    gap(10),
                    FilledButton(
                      onPressed: valid ? submit : null,
                      child: const Text('确定'),
                    ),
                  ],
                ),
              ),
            );
          },
        ),
      );
    } finally {
      input.dispose();
    }
  }

  Future<void> gotoLayer() async {
    final n = await number('定位层', 1, info['layers'], state['layer']);
    if (n != null) jump(layer: n);
  }

  Future<void> gotoLine() async {
    final n = await number('定位到该行或随后第一段', 1, info['lines'], state['line']);
    if (n != null) jump(ln: n);
  }

  Future<void> weight() async {
    final n = await number('初始净料重  ·  g', 0, 5000, grams[slot].round());
    if (n != null) {
      change(() {
        final used =
            state['executedUsed'][slot] * materials[stock[slot]]! / 1000;
        if (n < used - 0.000001) {
          message('初始卷重不能小于本次已消耗量');
          return;
        }
        grams[slot] = n.toDouble();
      });
    }
  }

  Future<void> settings() async {
    change(() => playing = false);
    final Json p = jsonDecode(jsonEncode(profile));
    final bool code = info['isCode'];
    int k = tool;
    const palette = [
      0xff7435,
      0xf2e7cf,
      0x25c4ba,
      0x4688f7,
      0xffca42,
      0xe65365,
      0x9761ee,
      0x90cf47,
      0x535e70,
      0x222528,
      0xc4758c,
      0x734931,
    ];
    final ok = await showDialog<bool>(
      context: context,
      barrierColor: const Color(0xaa07090d),
      builder: (c) => StatefulBuilder(
        builder: (c, set) {
          Widget toggleRow({
            required String title,
            required String subtitle,
            required bool value,
            required ValueChanged<bool> onChanged,
            String? badge,
          }) => Material(
            color: value ? mint.withValues(alpha: 0.06) : dialogSurface,
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(10),
              side: BorderSide(
                color: value ? mint.withValues(alpha: 0.35) : line,
              ),
            ),
            child: InkWell(
              borderRadius: BorderRadius.circular(10),
              onTap: () => onChanged(!value),
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 14,
                  vertical: 11,
                ),
                child: Row(
                  children: [
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
                            children: [
                              Flexible(
                                child: txt(title, bold: true, size: 13.5),
                              ),
                              if (badge != null) ...[
                                gap(8),
                                modalBadge(
                                  badge,
                                  c: value ? mint : muted,
                                  mono: true,
                                ),
                              ],
                            ],
                          ),
                          gap(3),
                          Text(
                            subtitle,
                            style: const TextStyle(
                              color: muted,
                              fontSize: 12,
                              height: 1.35,
                            ),
                          ),
                        ],
                      ),
                    ),
                    gap(14),
                    AnimatedContainer(
                      duration: const Duration(milliseconds: 140),
                      width: 40,
                      height: 22,
                      padding: const EdgeInsets.all(2.5),
                      decoration: BoxDecoration(
                        borderRadius: BorderRadius.circular(11),
                        color: value ? mint : bg,
                        border: Border.all(color: value ? mint : dialogBorder),
                      ),
                      child: AnimatedAlign(
                        duration: const Duration(milliseconds: 140),
                        alignment: value
                            ? Alignment.centerRight
                            : Alignment.centerLeft,
                        child: Container(
                          width: 15,
                          height: 15,
                          decoration: BoxDecoration(
                            shape: BoxShape.circle,
                            color: value ? bg : muted,
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          );

          Widget sliderRow({
            required String label,
            required String unit,
            required double value,
            required double min,
            required double max,
            required int divisions,
            required ValueChanged<double> onChanged,
            int digits = 0,
          }) => Padding(
            padding: const EdgeInsets.symmetric(vertical: 3),
            child: Row(
              children: [
                SizedBox(width: 118, child: txt(label, c: muted, size: 12.5)),
                Expanded(
                  child: Semantics(
                    container: true,
                    child: Slider(
                      value: value.clamp(min, max),
                      min: min,
                      max: max,
                      divisions: divisions,
                      onChanged: onChanged,
                    ),
                  ),
                ),
                gap(8),
                Container(
                  width: 86,
                  padding: const EdgeInsets.symmetric(
                    horizontal: 8,
                    vertical: 4,
                  ),
                  decoration: BoxDecoration(
                    color: bg,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: line),
                  ),
                  child: Row(
                    mainAxisAlignment: MainAxisAlignment.end,
                    children: [
                      txt(fmt(value, digits), mono: true, size: 12.5),
                      gap(3),
                      txt(unit, size: 10.5, c: muted),
                    ],
                  ),
                ),
              ],
            ),
          );

          Widget option(
            String key,
            String label,
            String unit,
            double min,
            double max,
            int n, {
            int digits = 0,
          }) => sliderRow(
            label: label,
            unit: unit,
            value: (p[key] as num).toDouble(),
            min: min,
            max: max,
            divisions: n,
            digits: digits,
            onChanged: (v) => set(() => p[key] = double.parse(fmt(v, digits))),
          );

          final bool t7Locked = k == 7 && !p['nine'];

          return RepaintBoundary(
            key: dialogFrame,
            child: modalShell(
              width: 608,
              icon: Icons.tune,
              title: '工艺参数',
              subtitle: modalBadge(
                code
                    ? '导入 G-code'
                    : info['isStl'] == true
                    ? 'STL / 3MF 切片'
                    : '样件配置',
                c: code ? blue : mint,
              ),
              onClose: () => Navigator.pop(c),
              body: SingleChildScrollView(
                padding: const EdgeInsets.all(18),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    toggleRow(
                      title: '8 号头换装 1.75 mm  ·  九色配置',
                      subtitle: '关闭时使用 2.85 mm TPU 直通头',
                      badge: p['nine'] ? '1.75 mm' : '2.85 mm',
                      value: p['nine'],
                      onChanged: (v) => set(() {
                        p['nine'] = v;
                        p['nozzle'][7] = 0.4;
                        p['hot'][7] = v ? 220.0 : 235.0;
                      }),
                    ),
                    gap(12),
                    modalCard(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
                            children: [
                              txt('挤出头与料色', bold: true, size: 13.5),
                              const Spacer(),
                              modalBadge(
                                'T$k  ·  Ø${p['nozzle'][k]} mm',
                                c: mint,
                                mono: true,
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
                            child: Row(
                              children: [
                                for (int i = 0; i < 9; i++)
                                  Expanded(
                                    child: InkWell(
                                      borderRadius: BorderRadius.circular(6),
                                      onTap: () => set(() => k = i),
                                      child: AnimatedContainer(
                                        duration: const Duration(
                                          milliseconds: 120,
                                        ),
                                        height: 32,
                                        margin: const EdgeInsets.symmetric(
                                          horizontal: 1,
                                        ),
                                        decoration: BoxDecoration(
                                          color: k == i
                                              ? mint.withValues(alpha: 0.16)
                                              : Colors.transparent,
                                          borderRadius: BorderRadius.circular(
                                            6,
                                          ),
                                          border: Border.all(
                                            color: k == i
                                                ? mint.withValues(alpha: 0.7)
                                                : Colors.transparent,
                                          ),
                                        ),
                                        child: Row(
                                          mainAxisAlignment:
                                              MainAxisAlignment.center,
                                          children: [
                                            Container(
                                              width: 7,
                                              height: 7,
                                              decoration: BoxDecoration(
                                                shape: BoxShape.circle,
                                                color: Color(
                                                  0xff000000 |
                                                      (p['colors'][i] as int),
                                                ),
                                              ),
                                            ),
                                            gap(4),
                                            txt(
                                              'T$i',
                                              size: 11.5,
                                              mono: true,
                                              bold: k == i,
                                              c: k == i ? mint : muted,
                                            ),
                                          ],
                                        ),
                                      ),
                                    ),
                                  ),
                              ],
                            ),
                          ),
                          gap(12),
                          Row(
                            children: [
                              SizedBox(
                                width: 96,
                                child: txt('喷嘴口径', c: muted, size: 12.5),
                              ),
                              Expanded(
                                child: Container(
                                  padding: const EdgeInsets.all(3),
                                  decoration: BoxDecoration(
                                    color: bg,
                                    borderRadius: BorderRadius.circular(8),
                                    border: Border.all(color: line),
                                  ),
                                  child: Row(
                                    children: [
                                      for (final double v in [
                                        0.2,
                                        0.4,
                                        0.6,
                                        0.8,
                                      ])
                                        Expanded(
                                          child: InkWell(
                                            borderRadius: BorderRadius.circular(
                                              6,
                                            ),
                                            onTap: t7Locked
                                                ? null
                                                : () => set(
                                                    () => p['nozzle'][k] = v,
                                                  ),
                                            child: AnimatedContainer(
                                              duration: const Duration(
                                                milliseconds: 120,
                                              ),
                                              height: 28,
                                              alignment: Alignment.center,
                                              decoration: BoxDecoration(
                                                color: p['nozzle'][k] == v
                                                    ? (t7Locked
                                                          ? soft
                                                          : mint.withValues(
                                                              alpha: 0.16,
                                                            ))
                                                    : Colors.transparent,
                                                borderRadius:
                                                    BorderRadius.circular(6),
                                                border: Border.all(
                                                  color: p['nozzle'][k] == v
                                                      ? (t7Locked
                                                            ? line
                                                            : mint.withValues(
                                                                alpha: 0.7,
                                                              ))
                                                      : Colors.transparent,
                                                ),
                                              ),
                                              child: txt(
                                                '$v mm',
                                                size: 12,
                                                mono: true,
                                                bold: p['nozzle'][k] == v,
                                                c: t7Locked
                                                    ? muted.withValues(
                                                        alpha: 0.5,
                                                      )
                                                    : p['nozzle'][k] == v
                                                    ? mint
                                                    : ink,
                                              ),
                                            ),
                                          ),
                                        ),
                                    ],
                                  ),
                                ),
                              ),
                              if (t7Locked) ...[
                                gap(8),
                                modalBadge('直通固定', c: amber),
                              ],
                            ],
                          ),
                          gap(12),
                          Row(
                            crossAxisAlignment: CrossAxisAlignment.center,
                            children: [
                              SizedBox(
                                width: 96,
                                child: txt('耗材显示色', c: muted, size: 12.5),
                              ),
                              Expanded(
                                child: Row(
                                  children: [
                                    for (int ci = 0; ci < palette.length; ci++)
                                      () {
                                        final rgb = palette[ci];
                                        final colorVal = Color(
                                          0xff000000 | rgb,
                                        );
                                        final selected = p['colors'][k] == rgb;
                                        final bright =
                                            colorVal.computeLuminance() > 0.35;
                                        return Expanded(
                                          child: Padding(
                                            padding: EdgeInsets.only(
                                              right: ci == palette.length - 1
                                                  ? 0
                                                  : 6,
                                            ),
                                            child: InkWell(
                                              borderRadius:
                                                  BorderRadius.circular(6),
                                              onTap: () => set(
                                                () => p['colors'][k] = rgb,
                                              ),
                                              child: AnimatedContainer(
                                                duration: const Duration(
                                                  milliseconds: 120,
                                                ),
                                                height: 26,
                                                decoration: BoxDecoration(
                                                  color: colorVal,
                                                  borderRadius:
                                                      BorderRadius.circular(6),
                                                  border: Border.all(
                                                    width: selected ? 2 : 1,
                                                    color: selected
                                                        ? Colors.white
                                                        : Colors.white
                                                              .withValues(
                                                                alpha: 0.14,
                                                              ),
                                                  ),
                                                  boxShadow: selected
                                                      ? [
                                                          BoxShadow(
                                                            color: colorVal
                                                                .withValues(
                                                                  alpha: 0.45,
                                                                ),
                                                            blurRadius: 8,
                                                          ),
                                                        ]
                                                      : null,
                                                ),
                                                child: selected
                                                    ? Icon(
                                                        Icons.check,
                                                        size: 14,
                                                        color: bright
                                                            ? bg
                                                            : Colors.white,
                                                      )
                                                    : null,
                                              ),
                                            ),
                                          ),
                                        );
                                      }(),
                                  ],
                                ),
                              ),
                            ],
                          ),
                        ],
                      ),
                    ),
                    gap(12),
                    if (code)
                      modalCard(
                        color: blue.withValues(alpha: 0.07),
                        borderColor: blue.withValues(alpha: 0.28),
                        child: Row(
                          children: [
                            const Icon(
                              Icons.info_outline,
                              size: 18,
                              color: blue,
                            ),
                            gap(10),
                            const Expanded(
                              child: Text(
                                '导入程序保留原始温度、进给和层高。换头配置仅参与线径换算及路径检查。',
                                style: TextStyle(
                                  color: ink,
                                  fontSize: 12.5,
                                  height: 1.45,
                                ),
                              ),
                            ),
                          ],
                        ),
                      )
                    else ...[
                      modalCard(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Row(
                              children: [
                                txt('温度与运动参数', bold: true, size: 13.5),
                                const Spacer(),
                                txt('离线切片仿真', size: 11.5, c: muted),
                              ],
                            ),
                            gap(8),
                            sliderRow(
                              label: 'T$k 喷嘴温度',
                              unit: '°C',
                              value: (p['hot'][k] as num).toDouble(),
                              min: 0,
                              max: 350,
                              divisions: 350,
                              onChanged: (v) =>
                                  set(() => p['hot'][k] = v.roundToDouble()),
                            ),
                            option(
                              'height',
                              info['isStl'] == true && p['adaptive'] == true
                                  ? '最大层高'
                                  : '打印层高',
                              'mm',
                              0.06,
                              0.5,
                              44,
                              digits: 2,
                            ),
                            option('speed', '目标进给', 'mm/s', 1, 1400, 1399),
                            option('bed', '热床温度', '°C', 0, 120, 120),
                            option('chamber', '主动腔温', '°C', 0, 65, 65),
                            option('fan', '部件风扇', '%', 0, 100, 100),
                          ],
                        ),
                      ),
                      if (info['isStl'] == true) ...[
                        gap(12),
                        modalCard(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              txt('STL / 3MF 切片与支撑', bold: true, size: 13.5),
                              gap(8),
                              toggleRow(
                                title: '自适应层高',
                                subtitle: '缓坡和曲面减小层高，陡壁使用设定上限。重新切片后生效。',
                                value: p['adaptive'] == true,
                                onChanged: (v) => set(() => p['adaptive'] = v),
                              ),
                              gap(8),
                              Row(
                                children: [
                                  SizedBox(
                                    width: 118,
                                    child: txt('外壁圈数', c: muted, size: 12.5),
                                  ),
                                  for (final w in [1, 2, 3, 4]) ...[
                                    if (w > 1) gap(6),
                                    Expanded(
                                      child: _segButton(
                                        label: '$w 层',
                                        selected:
                                            ((p['walls'] as num?)?.toInt() ?? 1) ==
                                            w,
                                        onTap: () => set(() => p['walls'] = w),
                                      ),
                                    ),
                                  ],
                                ],
                              ),
                              gap(8),
                              option('fill', '内部填充', '%', 0, 100, 100),
                              gap(6),
                              Row(
                                children: [
                                  SizedBox(
                                    width: 118,
                                    child: txt('填充图案', c: muted, size: 12.5),
                                  ),
                                  for (final pat in const [
                                    (0, '直线'),
                                    (1, '网格'),
                                    (2, '三角形'),
                                    (3, '陀螺仪'),
                                  ]) ...[
                                    if (pat.$1 > 0) gap(6),
                                    Expanded(
                                      child: _segButton(
                                        label: pat.$2,
                                        selected:
                                            ((p['infill_pattern'] as num?)
                                                        ?.toInt() ??
                                                    0) ==
                                                pat.$1,
                                        onTap: () => set(
                                          () => p['infill_pattern'] = pat.$1,
                                        ),
                                      ),
                                    ),
                                  ],
                                ],
                              ),
                              gap(8),
                              option(
                                'retract',
                                '空移回抽',
                                'mm',
                                0,
                                3,
                                30,
                                digits: 1,
                              ),
                              gap(8),
                              toggleRow(
                                title: '桥接自适应提风降速',
                                subtitle: '悬空桥接段自动降速至 45 mm/s 并将部件风扇拉满 100%。',
                                value: p['bridge_cool'] == true,
                                onChanged: (v) =>
                                    set(() => p['bridge_cool'] = v),
                              ),
                              gap(8),
                              Row(
                                children: [
                                  SizedBox(
                                    width: 118,
                                    child: txt('自动支撑', c: muted, size: 12.5),
                                  ),
                                  for (final item in const [
                                    (0, '关闭'),
                                    (1, '仅热床'),
                                    (2, '全局含模型面'),
                                  ]) ...[
                                    if (item.$1 > 0) gap(6),
                                    Expanded(
                                      child: _segButton(
                                        label: item.$2,
                                        selected:
                                            (p['support'] != true
                                                ? 0
                                                : ((p['support_mode'] as num?)
                                                                ?.toInt() ??
                                                            0) ==
                                                        1
                                                    ? 2
                                                    : 1) ==
                                            item.$1,
                                        onTap: () => set(() {
                                          p['support'] = item.$1 > 0;
                                          p['support_mode'] =
                                              item.$1 == 2 ? 1 : 0;
                                        }),
                                      ),
                                    ),
                                  ],
                                ],
                              ),
                              if (p['support'] == true) ...[
                                gap(8),
                                Row(
                                  children: [
                                    SizedBox(
                                      width: 118,
                                      child: txt('支撑专用头', c: muted, size: 12.5),
                                    ),
                                    for (int t = 0; t < 9; t++) ...[
                                      if (t > 0) gap(4),
                                      Expanded(
                                        child: _segButton(
                                          label: '${t + 1}',
                                          selected:
                                              ((p['support_tool'] as num?)
                                                          ?.toInt() ??
                                                      0) ==
                                                  t,
                                          onTap: () => set(
                                            () => p['support_tool'] = t,
                                          ),
                                        ),
                                      ),
                                    ],
                                  ],
                                ),
                              ],
                              gap(8),
                              toggleRow(
                                title: '多色擦料塔  ·  Prime Tower',
                                subtitle: '多头换色时在热床空角自动生成 20 × 20 mm 擦料塔稳压清料。',
                                value: p['prime_tower'] == true,
                                onChanged: (v) =>
                                    set(() => p['prime_tower'] = v),
                              ),
                              gap(10),
                              const Divider(height: 1),
                              gap(10),
                              txt('摆放、缩放与镜像', bold: true, size: 13),
                              gap(6),
                              toggleRow(
                                title: 'X 轴镜像翻转',
                                subtitle: '左右镜像翻转模型并自动修正三角面法向。',
                                value: p['mirror_x'] == true,
                                onChanged: (v) => set(() => p['mirror_x'] = v),
                              ),
                              gap(6),
                              sliderRow(
                                label: '模型缩放',
                                unit: '%',
                                value:
                                    (((p['scale'] as num?)?.toDouble() ?? 1.0) *
                                            100)
                                        .clamp(10, 300),
                                min: 10,
                                max: 300,
                                divisions: 58,
                                onChanged: (v) => set(
                                  () => p['scale'] = double.parse(
                                    (v / 100.0).toStringAsFixed(2),
                                  ),
                                ),
                              ),
                              gap(6),
                              Row(
                                children: [
                                  SizedBox(
                                    width: 118,
                                    child: txt(
                                      '旋转  ${((p['rot'] as List?)?[0] as num? ?? 0).round()}°/${((p['rot'] as List?)?[1] as num? ?? 0).round()}°/${((p['rot'] as List?)?[2] as num? ?? 0).round()}°',
                                      c: muted,
                                      size: 12,
                                      mono: true,
                                    ),
                                  ),
                                  for (final axis in const [
                                    (0, 'X +90°'),
                                    (1, 'Y +90°'),
                                    (2, 'Z +90°'),
                                  ]) ...[
                                    if (axis.$1 > 0) gap(6),
                                    Expanded(
                                      child: _segButton(
                                        label: axis.$2,
                                        selected: false,
                                        onTap: () => set(() {
                                          final rot = List<double>.from(
                                            (p['rot'] as List? ?? [0, 0, 0])
                                                .map((e) => (e as num).toDouble()),
                                          );
                                          rot[axis.$1] =
                                              (rot[axis.$1] + 90.0) % 360.0;
                                          p['rot'] = rot;
                                        }),
                                      ),
                                    ),
                                  ],
                                  gap(6),
                                  SizedBox(
                                    width: 64,
                                    child: _segButton(
                                      label: '复位',
                                      selected: false,
                                      onTap: () => set(() {
                                        p['scale'] = 1.0;
                                        p['rot'] = [0.0, 0.0, 0.0];
                                        p['mirror_x'] = false;
                                      }),
                                    ),
                                  ),
                                ],
                              ),
                            ],
                          ),
                        ),
                      ],
                      gap(10),
                      Row(
                        children: [
                          const Icon(
                            Icons.info_outline,
                            size: 14,
                            color: muted,
                          ),
                          gap(6),
                          const Expanded(
                            child: Text(
                              '样件和 STL 会重新生成路径。仅用于离线分析，未做实机标定。',
                              style: TextStyle(color: muted, fontSize: 12),
                            ),
                          ),
                        ],
                      ),
                    ],
                  ],
                ),
              ),
              footer: Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: [
                  OutlinedButton(
                    onPressed: () => Navigator.pop(c),
                    child: const Text('取消'),
                  ),
                  gap(10),
                  FilledButton.icon(
                    onPressed: () => Navigator.pop(c, true),
                    icon: Icon(
                      code ? Icons.refresh_rounded : Icons.auto_awesome_motion,
                      size: 16,
                    ),
                    label: Text(code ? '重新解析' : '重新切片'),
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );
    if (ok == true && mounted) {
      if (p['nine'] != profile['nine'] ||
          p['nozzle'].toString() != profile['nozzle'].toString()) {
        p['setup']['align'] = false;
      }
      if (p['bed'] != profile['bed']) p['setup']['level'] = false;
      await load({
        'profile': p,
        'fraction': (time / clockwork!.programEnd).clamp(0.0, 1.0),
        'rebuild': true,
      });
    }
  }

  Widget _segButton({
    required String label,
    required bool selected,
    required VoidCallback onTap,
  }) => Material(
    color: selected ? mint.withValues(alpha: 0.14) : bg,
    shape: RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(8),
      side: BorderSide(color: selected ? mint.withValues(alpha: 0.65) : line),
    ),
    child: InkWell(
      borderRadius: BorderRadius.circular(8),
      onTap: onTap,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
        child: Center(
          child: txt(
            label,
            size: 12,
            bold: selected,
            c: selected ? mint : ink,
          ),
        ),
      ),
    ),
  );
}
