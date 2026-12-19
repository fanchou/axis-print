part of 'main.dart';

const _surfaceNames = ['真实打印', '精细成品', '原始模型'];
const _finishNames = ['标准', '消光 PLA', '丝绸 PLA', 'PETG'];

extension _FinishControls on _ConsoleState {
  Widget surfacePanel() {
    final mesh = info['surface'] != null;
    final ready = mesh && atEnd && color == 0 && !single && !trails;
    final shown = ready && (surface == 2 || !blocked) ? surface : 0;
    return tile(
      Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (mesh) ...[
            PopupMenuButton<int>(
              key: const ValueKey('surface-mode'),
              tooltip: '成品模式仅用于完整网格。分析与回放期间显示挤出路径。',
              initialValue: shown,
              onSelected: (i) => change(() {
                surface = i;
                if (i != 0) {
                  color = 0;
                  single = false;
                  trails = false;
                }
              }),
              itemBuilder: (_) => [
                for (var i = 0; i < 3; i++)
                  PopupMenuItem(
                    value: i,
                    enabled: i == 0 || atEnd && (i == 2 || !blocked),
                    child: Row(
                      children: [
                        Icon(
                          i == shown ? Icons.check : Icons.layers_outlined,
                          size: 16,
                          color: i == shown ? mint : muted,
                        ),
                        gap(9),
                        Text(
                          ['真实打印 · 实际挤出路径', '精细成品 · 去支撑外观估算', '原始模型 · 导入网格'][i],
                        ),
                      ],
                    ),
                  ),
                if (!atEnd)
                  const PopupMenuItem(
                    enabled: false,
                    child: Text('到达终点后可对照成品'),
                  ),
              ],
              child: _finishLabel(_surfaceNames[shown], Icons.layers_outlined),
            ),
            if (shown != 2 && color == 0 && !single)
              Container(width: 1, height: 15, color: line),
          ],
          if (shown != 2 && color == 0 && !single)
            PopupMenuButton<int>(
              key: const ValueKey('material-finish'),
              tooltip: '显示材质，不更改供料和切片参数',
              initialValue: finish,
              onSelected: (i) => change(() => finish = i),
              itemBuilder: (_) => [
                for (var i = 0; i < _finishNames.length; i++)
                  CheckedPopupMenuItem(
                    value: i,
                    checked: finish == i,
                    child: Text(i == 3 ? 'PETG · 不透明' : _finishNames[i]),
                  ),
              ],
              child: _finishLabel(
                _finishNames[finish],
                Icons.tonality_outlined,
              ),
            ),
        ],
      ),
      color: bg.withValues(alpha: .93),
      pad: 3,
    );
  }

  Widget _finishLabel(String text, IconData icon) => Padding(
    padding: const EdgeInsets.symmetric(vertical: 5, horizontal: 8),
    child: Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Icon(icon, size: 15, color: mint),
        gap(6),
        txt(text, size: 12),
        const Icon(Icons.expand_more, size: 15, color: muted),
      ],
    ),
  );
}
