part of 'main.dart';

const _fixtures = {
  'bridge': '跨桥',
  'cantilever': '悬臂',
  'four-post': '四柱框架',
  'straight-wall': '直壁对照',
};

extension _Quality on _ConsoleState {
  Future<void> fixture(String name) async {
    if (loading || changing) return;
    final id = gen;
    change(() => playing = false);
    try {
      final bytes = await rootBundle.load('examples/$name.stl');
      if (!mounted || gen != id) return;
      await load({
        'source': {'stl': base64Encode(Uint8List.sublistView(bytes))},
        'name': '${_fixtures[name]} · STL',
        'profile': {'support': true, 'height': .2, 'retract': .8},
        'fraction': 1.0,
      });
      if (!mounted || !info['isStl'] || gen != id + 1) return;
      view(4);
      change(() {
        tab = 3;
        color = 5;
        pitch = .32;
        zoom = 1.16;
      });
    } catch (e) {
      if (mounted) message(e);
    }
  }

  Future<void> materialChanged(int index, String material) async {
    if (changing || loading) return;
    if (through > 0 || enforcing || recheck) {
      message('本次执行已锁定材料，请重新载入任务后调整');
      return;
    }
    final id = gen;
    final next = [...stock]..[index] = material;
    changing = true;
    try {
      final q = await engine.call({'op': 'material', 'stock': next});
      if (mounted && gen == id) {
        change(() {
          stock = next;
          info['quality'] = q;
        });
      }
    } catch (e) {
      if (mounted && gen == id) message(e);
    } finally {
      changing = false;
    }
  }

  void processView(int mode, {int? programLine}) {
    if (cam == 5 || cam == 6) view(0);
    change(() {
      color = mode;
      trails = false;
      single = false;
    });
    if (programLine != null && programLine > 0) {
      jump(ln: programLine, end: true);
    }
  }

  List<Widget> processPanel() {
    final Json q = info['quality'];
    final bool stl = info['isStl'];
    final List peaks = q['peaks'], lines = q['lines'], counts = q['counts'];
    final double grams = List.generate(
      9,
      (k) => (q['support'][k] as num) * materials[stock[k]]! / 1000,
    ).reduce((a, b) => a + b);
    Widget metric(int i, String name, String detail) {
      final int ln = lines[i];
      final active = color == 6 + i;
      return InkWell(
        onTap: () => processView(6 + i),
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Row(
            children: [
              Icon(
                Icons.layers_outlined,
                color: active ? mint : muted,
                size: 16,
              ),
              gap(6),
              txt(name, size: 12, c: active ? mint : ink),
              const Spacer(),
              txt(
                detail,
                mono: true,
                size: 13,
                c: i != 0 && peaks[i] >= 60 ? amber : ink,
              ),
              gap(4),
              if (ln > 0)
                button(
                  Icons.my_location,
                  '',
                  () => processView(6 + i, programLine: ln),
                  small: true,
                  tip: '定位峰值 · 第 $ln 行',
                )
              else
                gap(32),
            ],
          ),
        ),
      );
    }

    return [
      section('成型分析', '全程估算'),
      gap(7),
      metric(0, '沉积 5 秒后峰温', '${fmt(peaks[0], 1)} °C'),
      metric(1, '翘曲倾向', '${fmt(peaks[1], 0)} / 100'),
      metric(2, '空移拉丝', '${fmt(peaks[2], 0)} / 100'),
      pair('高指数段 · 翘曲 / 拉丝', '${counts[1]} / ${counts[2]}'),
      pair('喷温超出参考范围', '${q['outside']} 段', c: q['outside'] > 0 ? amber : mint),
      if (q['outside'] > 0)
        button(
          Icons.my_location,
          '定位首段温度偏差',
          () => jump(ln: q['firstTemp'], end: true),
          small: true,
        ),
      gap(4),
      const Text(
        '点击指标着色，点右侧准星定位峰值。相对指数 ≥ 60 高亮，仅供工艺对照。',
        style: TextStyle(color: muted, fontSize: 12, height: 1.5),
      ),
      gap(12),
      Row(
        children: [
          txt('STL 对照件', bold: true),
          const Spacer(),
          PopupMenuButton<String>(
            onSelected: fixture,
            tooltip: '载入新任务，当前修改不会自动保存',
            itemBuilder: (_) => [
              for (final e in _fixtures.entries)
                PopupMenuItem(value: e.key, child: Text(e.value)),
            ],
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 8),
              child: Row(
                children: [
                  txt('载入试件', c: mint),
                  const Icon(Icons.expand_more, size: 17, color: mint),
                ],
              ),
            ),
          ),
        ],
      ),
      if (stl || q['supportSegments'] > 0) ...[
        if (info['surface'] != null)
          pair(
            profile['adaptive'] == true ? '自适应层高' : '固定层高',
            profile['adaptive'] == true
                ? '${fmt(info['surface']['min'], 2)} – ${fmt(info['surface']['max'], 2)} mm'
                : '${fmt(profile['height'], 2)} mm',
          ),
        pair('支撑路径', '${q['supportSegments']} 段'),
        pair(
          '支撑用量 / 用时',
          '${fmt(grams, 2)} g  /  ${clock(q['supportSeconds'])}',
        ),
        Row(
          children: [
            if (stl) button(Icons.tune, '支撑与回抽', settings, small: true),
            if (q['supportSegments'] > 0)
              button(
                Icons.view_in_ar,
                '查看支撑',
                () {
                  processView(5);
                  view(4);
                  jump(t: q['supportEnd']);
                },
                small: true,
                on: true,
              ),
          ],
        ),
      ],
      const Divider(height: 22),
    ];
  }
}
