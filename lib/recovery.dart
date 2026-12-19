part of 'main.dart';

extension _Recovery on _ConsoleState {
  String get recoveryDir {
    if (widget.args.contains('--stress')) {
      return '${File(Platform.resolvedExecutable).parent.path}/recovery-test';
    }
    if (Platform.isMacOS) {
      final home = Platform.environment['HOME'] ?? Directory.systemTemp.path;
      return '$home/Library/Application Support/AxisPrint/recovery';
    }
    if (Platform.isLinux) {
      final xdg = Platform.environment['XDG_DATA_HOME'];
      final base =
          xdg ??
          '${Platform.environment['HOME'] ?? Directory.systemTemp.path}/.local/share';
      return '$base/AxisPrint/recovery';
    }
    return '${Platform.environment['LOCALAPPDATA'] ?? Directory.systemTemp.path}/AxisPrint/recovery';
  }
  bool get recoveryEnabled =>
      widget.args.isEmpty ||
      widget.args.length == 1 && widget.args.first == '--octopus' ||
      widget.args.contains('--stress') && testRecovery;
  Future<void> discoverRecovery() async {
    if (!recoveryEnabled) return;
    final exists = await File('$recoveryDir/current.json').exists();
    if (mounted && exists) refresh(() => canRecover = true);
  }

  Future<void> savePoint({bool manual = false}) async {
    if (!recoveryEnabled || writing || loading || through <= 0 || recheck) {
      return;
    }
    final now = watch.elapsedMilliseconds;
    if (!manual && playing && now - lastSave < 3000 && lastSave != 0) return;
    final stamp = (
      through,
      door,
      fault,
      held?['attempts'],
      held?['restored'],
      grams.toString(),
      state['changer']?['armed']?['index'],
    ).toString();
    if (!manual && stamp == previousPoint) return;
    final id = gen;
    writing = true;
    lastSave = now;
    try {
      final r = await engine.call({
        'op': 'checkpoint',
        'dir': recoveryDir,
        'door': door,
        'fault': fault,
        'extra': extra,
      });
      if (!mounted || gen != id) return;
      previousPoint = stamp;
      refresh(() {
        canRecover = r['finished'] != true;
        savedAt = r['saved'];
        saveError = '';
      });
      if (manual) message(canRecover ? '已保存续打位置  ${clock(savedAt!)}' : '任务已完成');
    } catch (e) {
      if (mounted && gen == id) {
        if (saveError.isEmpty) message('续打记录写入失败  ${e.toString()}');
        refresh(() => saveError = e.toString());
        previousPoint = stamp;
      }
    } finally {
      writing = false;
    }
  }

  Future<void> restorePoint() async {
    if (loading || changing || writing || playing || busy) {
      message('请先暂停并等待当前画面保存完成');
      return;
    }
    await load({'op': 'recover', 'dir': recoveryDir});
  }

  void acknowledgePosition() {
    if (!recheck || door || loading) return;
    change(() {
      recheck = false;
      tab = held == null && exhausted != null ? 1 : 3;
    });
    resumePoint();
  }

  List<Widget> recoveryPanel() {
    final Json? r = info['recovery'];
    if (recheck && r != null) {
      return [
        section('续打核对', '已暂停'),
        gap(9),
        tile(
          Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              txt(info['name'], bold: true),
              gap(7),
              txt(
                '第 ${r['layer']} 层  ·  第 ${r['line']} 行  ·  ${clock(through)}',
                size: 12,
                c: muted,
              ),
              pair('停机阶段', r['mode']),
              pair(
                '机位 XYZ',
                (r['position'] as List).map((v) => fmt(v, 2)).join(' / '),
              ),
              pair('挂载', r['bare'] ? '滑车空载' : 'T${r['tool']}'),
              if (held != null)
                pair('锁销行程', '${fmt(held!['pin'] * 100, 0)} %', c: amber),
              pair('九路余料', '已核对', c: mint),
              pair('前门', door ? '开启' : '关闭', c: door ? amber : mint),
              if (fault.isNotEmpty) pair('告警', fault, c: amber),
              gap(7),
              button(
                door
                    ? Icons.door_front_door_outlined
                    : Icons.check_circle_outline,
                door ? '关闭前门' : '确认机位与余料',
                door ? () => change(() => door = false) : acknowledgePosition,
                on: true,
              ),
            ],
          ),
        ),
        const Divider(height: 22),
      ];
    }
    return [];
  }

  List<Widget> recoveryControls() => [
    section(
      '本机续打',
      writing
          ? '正在保存'
          : saveError.isNotEmpty
          ? '保存失败'
          : savedAt != null
          ? '已存 ${clock(savedAt!)}'
          : canRecover
          ? '有可用记录'
          : '等待执行',
    ),
    gap(6),
    Text(
      '执行时约每 3 秒保存一次。保留最近一个未完任务，恢复后需核对机位。',
      style: const TextStyle(color: muted, fontSize: 12, height: 1.5),
    ),
    if (saveError.isNotEmpty)
      Text(saveError, style: const TextStyle(color: amber, fontSize: 12)),
    gap(4),
    Wrap(
      children: [
        if (through > 0 && through < total)
          button(
            Icons.save_outlined,
            '保存续打点',
            () => savePoint(manual: true),
            small: true,
          ),
        if (canRecover)
          button(Icons.restore, '恢复上次执行', restorePoint, small: true, on: true),
      ],
    ),
    const Divider(height: 22),
  ];
}
