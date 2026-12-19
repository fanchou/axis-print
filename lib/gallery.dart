part of 'main.dart';

const samples = [
  '螺旋花器',
  '辐条传动轮',
  '九头色阶塔',
  '柔性波纹套',
  '三色苹果',
  '离心叶轮',
  '海岸灯塔',
  '交织灯罩',
  '人字齿行星轮组',
  '穹顶回廊',
  '九色山脊沙盘',
  '九色蜂巢收纳盒',
  '日冕星轨仪',
  '潮汐迷宫',
  '熔岩龙首',
  '绯色睡莲',
  '霜冠城堡',
  '三叶极光结',
  '鹦鹉螺化石',
  '远征号火箭',
  '深海水母',
  '旋纹镂空灯罩',
  '装甲圣甲虫',
  '卷须章鱼',
];
const _notes = [
  '观察双轮廓沿高度扭转，以及双色条带交接处的连续性。',
  '24 齿轮缘和辐条连接同心双环，可在俯视图检查径向空移。',
  '逐段切换九个打印头，观察预热、挂架升降和相邻色带。',
  '第 8 号直通头切入中段。对比刚性端环与柔性波纹的进料量。',
  '果身、弯梗和叶片逐层交接。观察果心支柱与顶端内凹的闭合。',
  '11 枚后弯叶片从环形底板向轴套收拢。查看变截面叶尖与中心通孔。',
  '渐缩塔身托起外挑平台，灯室立柱与暖色内壁在同层交替成型。',
  '两组各 14 根螺旋筋反向交织，接近顶圈时逐渐展宽。适合测试高密度路径。',
  '中心轮、三颗行星轮和内齿圈分别打印。齿向在中层翻转，齿形为简化演示。',
  '十组尖拱逐层合龙，檐口承托起伏的穹顶，最后由第三个打印头收口。',
  '双向扫描填充不同高度的岛屿与山脊。按高度切换九色，观察山谷断开的路径。',
  '九种颜色同层交替，往返排序减少空跑。打印头随各格高度依次退出任务。',
];
const _sculptures = [14, 12, 23, 13, 16, 15, 20, 18, 17, 19, 22, 21];
const _groups = <String, List<int>>{
  '全部': [
    14,
    12,
    23,
    5,
    8,
    11,
    13,
    16,
    15,
    6,
    7,
    9,
    20,
    18,
    17,
    10,
    4,
    0,
    19,
    22,
    21,
    1,
    2,
    3,
  ],
  'Blender': _sculptures,
  '机械': [5, 8, 1, 12, 19, 22],
  '建筑与地形': [6, 9, 10, 16],
  '生活与造型': [7, 11, 4, 0, 3, 13, 14, 15, 17, 18, 20, 21, 23],
  '九色换头': [11, 10, 2],
};

Future<List<Json>> readCatalog() async {
  final items =
      (jsonDecode(await rootBundle.loadString('assets/gallery/catalog.json'))
              as List)
          .cast<Json>();
  if (items.length != samples.length ||
      items.indexed.any((e) => e.$2['id'] != e.$1)) {
    throw const FormatException('样件索引与当前版本不匹配');
  }
  return items;
}

typedef SampleChoice = ({int id, bool print});

class SampleLibrary extends StatefulWidget {
  final List<Json> entries;
  final int selected;
  const SampleLibrary(this.entries, {super.key, this.selected = 5});
  @override
  State<SampleLibrary> createState() => _SampleLibraryState();
}

class _SampleLibraryState extends State<SampleLibrary> {
  late String group = _sculptures.contains(widget.selected) ? 'Blender' : '全部';
  late int id = widget.selected;
  void finish(bool print) =>
      Navigator.pop<SampleChoice>(context, (id: id, print: print));
  Widget picture(int n) => Image.asset(
    'assets/gallery/$n.png',
    fit: BoxFit.contain,
    excludeFromSemantics: true,
    filterQuality: FilterQuality.medium,
  );
  Widget card(int n) {
    final selected = n == id;
    return Material(
      color: dialogSurface,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(10),
        side: BorderSide(
          color: selected ? mint : line,
          width: selected ? 1.5 : 1,
        ),
      ),
      child: InkWell(
        key: ValueKey('model-$n'),
        onTap: () => setState(() => id = n),
        child: Column(
          children: [
            Expanded(
              child: Stack(
                fit: StackFit.expand,
                children: [
                  picture(n),
                  if (selected)
                    Positioned(
                      top: 8,
                      right: 8,
                      child: Container(
                        padding: const EdgeInsets.all(2),
                        decoration: BoxDecoration(
                          color: bg.withValues(alpha: 0.78),
                          shape: BoxShape.circle,
                        ),
                        child: const Icon(
                          Icons.check_circle,
                          size: 16,
                          color: mint,
                        ),
                      ),
                    ),
                ],
              ),
            ),
            Container(
              height: 34,
              padding: const EdgeInsets.symmetric(horizontal: 10),
              decoration: BoxDecoration(
                color: selected ? mint.withValues(alpha: 0.14) : soft,
                border: Border(
                  top: BorderSide(
                    color: selected ? mint.withValues(alpha: 0.35) : line,
                  ),
                ),
              ),
              child: Row(
                children: [
                  Expanded(
                    child: txt(
                      samples[n],
                      size: 12,
                      bold: selected,
                      c: selected ? mint : ink,
                    ),
                  ),
                  gap(4),
                  txt(
                    '${widget.entries[n]['colors'].length} 色',
                    size: 11,
                    c: selected ? mint.withValues(alpha: 0.85) : muted,
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget detail() {
    final m = widget.entries[id];
    Widget row(String name, String value) => Padding(
      padding: const EdgeInsets.symmetric(vertical: 4.5),
      child: Row(
        children: [
          txt(name, c: muted, size: 12),
          const Spacer(),
          txt(value, mono: true, size: 12.5),
        ],
      ),
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Expanded(
          child: ListView(
            key: ValueKey('detail-$id'),
            padding: const EdgeInsets.fromLTRB(18, 16, 18, 12),
            children: [
              Container(
                decoration: BoxDecoration(
                  color: dialogSurface,
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(color: line),
                ),
                clipBehavior: Clip.antiAlias,
                child: AspectRatio(aspectRatio: 512 / 352, child: picture(id)),
              ),
              gap(14),
              txt(samples[id], size: 19, bold: true),
              gap(7),
              Text(
                m['note'] ?? _notes[id],
                style: const TextStyle(
                  color: muted,
                  fontSize: 12.5,
                  height: 1.55,
                ),
              ),
              gap(12),
              Row(
                children: [
                  for (int col in m['colors'])
                    Container(
                      width: 13,
                      height: 13,
                      margin: const EdgeInsets.only(right: 6),
                      decoration: BoxDecoration(
                        shape: BoxShape.circle,
                        color: Color(0xff000000 | col),
                        border: Border.all(
                          color: Colors.white.withValues(alpha: 0.16),
                        ),
                      ),
                    ),
                  const Spacer(),
                  if (m['stl'] != null) modalBadge('Blender · STL'),
                  gap(6),
                  modalBadge('${m['colors'].length} 个打印头'),
                ],
              ),
              gap(14),
              modalCard(
                padding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 8,
                ),
                child: Column(
                  children: [
                    row('成型尺寸', "${m['size'].join(' × ')} mm"),
                    row('层数', "${m['layers']}"),
                    row('运动段', "${m['segments']}"),
                    row('换头次数', "${m['changes']}"),
                    row('预估用时', clock(m['time'])),
                  ],
                ),
              ),
            ],
          ),
        ),
        Container(
          padding: const EdgeInsets.fromLTRB(18, 12, 18, 14),
          decoration: const BoxDecoration(
            color: dialogSurface,
            border: Border(top: BorderSide(color: line)),
          ),
          child: Row(
            children: [
              Expanded(
                child: OutlinedButton(
                  onPressed: () => finish(false),
                  child: const Text('查看成品'),
                ),
              ),
              gap(10),
              Expanded(
                child: FilledButton.icon(
                  onPressed: () => finish(true),
                  icon: const Icon(Icons.play_arrow_rounded, size: 18),
                  label: const Text('从头打印'),
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final ids = _groups[group]!;
    return modalShell(
      width: 1110,
      height: 740,
      insetPadding: const EdgeInsets.symmetric(vertical: 20, horizontal: 30),
      icon: Icons.widgets_outlined,
      title: '样件库',
      subtitle: modalBadge('${ids.length} 件', c: mint),
      headerTrailing: Container(
        padding: const EdgeInsets.all(3),
        decoration: BoxDecoration(
          color: bg,
          borderRadius: BorderRadius.circular(8),
          border: Border.all(color: line),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            for (final key in _groups.keys)
              InkWell(
                borderRadius: BorderRadius.circular(6),
                onTap: () => setState(() {
                  group = key;
                  if (!_groups[key]!.contains(id)) {
                    id = _groups[key]!.first;
                  }
                }),
                child: AnimatedContainer(
                  duration: const Duration(milliseconds: 120),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 5,
                  ),
                  decoration: BoxDecoration(
                    color: key == group
                        ? mint.withValues(alpha: 0.15)
                        : Colors.transparent,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(
                      color: key == group
                          ? mint.withValues(alpha: 0.55)
                          : Colors.transparent,
                    ),
                  ),
                  child: Text(
                    key,
                    style: TextStyle(
                      fontSize: 12.5,
                      fontWeight: key == group
                          ? FontWeight.w600
                          : FontWeight.w400,
                      color: key == group ? mint : muted,
                    ),
                  ),
                ),
              ),
          ],
        ),
      ),
      onClose: () => Navigator.pop(context),
      body: Row(
        children: [
          Expanded(
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 16),
              child: LayoutBuilder(
                builder: (context, box) {
                  final tileHeight = math.max(139.0, (box.maxHeight - 30) / 4);
                  return GridView.builder(
                    padding: const EdgeInsets.symmetric(horizontal: 18),
                    key: ValueKey(group),
                    gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
                      crossAxisCount: 3,
                      mainAxisSpacing: 10,
                      crossAxisSpacing: 12,
                      mainAxisExtent: tileHeight,
                    ),
                    itemCount: ids.length,
                    itemBuilder: (_, i) => card(ids[i]),
                  );
                },
              ),
            ),
          ),
          const VerticalDivider(width: 1),
          SizedBox(width: 344, child: detail()),
        ],
      ),
    );
  }
}
