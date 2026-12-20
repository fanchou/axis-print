import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;
import 'package:flutter/gestures.dart';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:file_selector/file_selector.dart';
import 'engine.dart';
import 'cycle.dart';
import 'viewport.dart';
import 'handbook.dart';
part 'panels.dart';
part 'changer.dart';
part 'calibration.dart';
part 'quality.dart';
part 'recovery.dart';
part 'validation.dart';
part 'journey.dart';
part 'stress.dart';
part 'dialogs.dart';
part 'gallery.dart';
part 'finish.dart';

const bg = Color(0xff101318),
    panel = Color(0xff191d23),
    soft = Color(0xff222831),
    line = Color(0xff303640),
    ink = Color(0xfff0f3f6),
    muted = Color(0xffa0adbb),
    mint = Color(0xff57e3b1),
    amber = Color(0xffffaf56),
    blue = Color(0xff70abff);
const views = ['腔内', '整机', '喷嘴', '俯视', '工件', '挂架', '供料仓'];
const icons = [
  Icons.view_in_ar_outlined,
  Icons.precision_manufacturing_outlined,
  Icons.center_focus_strong,
  Icons.grid_4x4,
  Icons.layers_outlined,
  Icons.view_week_outlined,
  Icons.album_outlined,
];
const materials = {
  'PLA': 1.24,
  'PETG': 1.27,
  'ABS': 1.04,
  'ASA': 1.07,
  'PA-CF': 1.16,
  'PC': 1.2,
  'PVA': 1.23,
  'TPU': 1.21,
  'TPU 75A': 1.2,
};
const rates = [0.25, 1, 4, 16, 64, 128, 256, 512];
Text txt(
  String s, {
  double size = 13,
  Color c = ink,
  bool bold = false,
  bool mono = false,
}) => Text(
  s,
  maxLines: 1,
  overflow: TextOverflow.ellipsis,
  style: TextStyle(
    fontSize: size,
    color: c,
    fontWeight: bold ? FontWeight.w600 : FontWeight.w400,
    fontFamily: mono ? 'Consolas' : null,
    fontFeatures: const [FontFeature.tabularFigures()],
  ),
);
String fmt(num n, [int k = 1]) => n.toStringAsFixed(k);
String clock(num n) => [
  n ~/ 3600,
  n ~/ 60 % 60,
  n.toInt() % 60,
].map((e) => '$e'.padLeft(2, '0')).join(':');
// Each overlay needs its own traversal parent in the Windows AX tree.
Widget button(
  IconData i,
  String label,
  VoidCallback action, {
  bool on = false,
  bool small = false,
  String? tip,
}) => Semantics(
  container: true,
  child: Tooltip(
    message: tip ?? label,
    child: TextButton(
      onPressed: action,
      style: TextButton.styleFrom(
        padding: EdgeInsets.symmetric(horizontal: small ? 7 : 11),
        foregroundColor: on ? mint : muted,
        backgroundColor: on ? mint.withValues(alpha: 0.11) : null,
        minimumSize: const Size(32, 34),
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(6)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(i, size: small ? 17 : 19),
          if (label != '') ...[
            const SizedBox(width: 6),
            txt(label, c: on ? mint : ink, size: small ? 12 : 13),
          ],
        ],
      ),
    ),
  ),
);
Widget tile(Widget child, {Color color = soft, double pad = 12}) => Container(
  decoration: BoxDecoration(
    color: color,
    borderRadius: BorderRadius.circular(8),
  ),
  padding: EdgeInsets.all(pad),
  child: child,
);
Widget gap([double n = 12]) => SizedBox(width: n, height: n);

const dialogSurface = Color(0xff14181e), dialogBorder = Color(0xff343c48);

Widget modalBadge(
  String text, {
  Color c = muted,
  Color? fill,
  bool mono = false,
}) => Container(
  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
  decoration: BoxDecoration(
    color: fill ?? c.withValues(alpha: 0.10),
    borderRadius: BorderRadius.circular(6),
    border: Border.all(color: c.withValues(alpha: 0.24)),
  ),
  child: txt(text, size: 11, c: c, mono: mono, bold: c != muted),
);

Widget modalCard({
  required Widget child,
  EdgeInsets padding = const EdgeInsets.all(14),
  Color color = dialogSurface,
  Color borderColor = line,
}) => Container(
  padding: padding,
  decoration: BoxDecoration(
    color: color,
    borderRadius: BorderRadius.circular(10),
    border: Border.all(color: borderColor),
  ),
  child: child,
);

Widget modalShell({
  required double width,
  double? height,
  required IconData icon,
  required String title,
  Widget? subtitle,
  Widget? headerTrailing,
  required Widget body,
  Widget? footer,
  required VoidCallback onClose,
  EdgeInsets insetPadding = const EdgeInsets.symmetric(
    horizontal: 28,
    vertical: 22,
  ),
}) => Dialog(
  backgroundColor: panel,
  surfaceTintColor: Colors.transparent,
  elevation: 24,
  shadowColor: Colors.black.withValues(alpha: 0.72),
  insetPadding: insetPadding,
  clipBehavior: Clip.antiAlias,
  shape: RoundedRectangleBorder(
    borderRadius: BorderRadius.circular(14),
    side: const BorderSide(color: dialogBorder),
  ),
  child: ConstrainedBox(
    constraints: BoxConstraints(maxWidth: width, maxHeight: height ?? 760),
    child: SizedBox(
      width: width,
      height: height,
      child: Column(
        mainAxisSize: height == null ? MainAxisSize.min : MainAxisSize.max,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            padding: const EdgeInsets.fromLTRB(18, 13, 12, 13),
            decoration: const BoxDecoration(
              color: dialogSurface,
              border: Border(bottom: BorderSide(color: line)),
            ),
            child: Row(
              children: [
                Container(
                  width: 30,
                  height: 30,
                  decoration: BoxDecoration(
                    color: mint.withValues(alpha: 0.12),
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(color: mint.withValues(alpha: 0.28)),
                  ),
                  child: Icon(icon, color: mint, size: 17),
                ),
                gap(11),
                Expanded(
                  child: Row(
                    children: [
                      Flexible(child: txt(title, size: 16, bold: true)),
                      if (subtitle != null) ...[gap(10), subtitle],
                    ],
                  ),
                ),
                if (headerTrailing != null) ...[gap(12), headerTrailing],
                gap(6),
                button(Icons.close, '', onClose, tip: '关闭', small: true),
              ],
            ),
          ),
          if (height != null) Expanded(child: body) else Flexible(child: body),
          if (footer != null)
            Container(
              padding: const EdgeInsets.fromLTRB(18, 12, 18, 12),
              decoration: const BoxDecoration(
                color: dialogSurface,
                border: Border(top: BorderSide(color: line)),
              ),
              child: footer,
            ),
        ],
      ),
    ),
  ),
);
void main(List<String> args) {
  if (args.contains('--print-apple') ||
      args.contains('--stress') ||
      args.any((a) => a.startsWith('--stl-batch='))) {
    WidgetsFlutterBinding.ensureInitialized();
    SemanticsBinding.instance.ensureSemantics();
  }
  runApp(
    MaterialApp(
      debugShowCheckedModeBanner: false,
      locale: const Locale('zh', 'CN'),
      supportedLocales: const [Locale('zh', 'CN')],
      // ignore: deprecated_member_use
      localizationsDelegates: GlobalMaterialLocalizations.delegates,
      theme: ThemeData.dark(useMaterial3: true).copyWith(
        scaffoldBackgroundColor: bg,
        dividerColor: line,
        dividerTheme: const DividerThemeData(color: line, thickness: 1),
        colorScheme: const ColorScheme.dark(
          primary: mint,
          onPrimary: bg,
          surface: panel,
        ),
        dialogTheme: DialogThemeData(
          backgroundColor: panel,
          surfaceTintColor: Colors.transparent,
          elevation: 24,
          shadowColor: Colors.black.withValues(alpha: 0.72),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(14),
            side: const BorderSide(color: dialogBorder),
          ),
        ),
        popupMenuTheme: PopupMenuThemeData(
          color: panel,
          surfaceTintColor: Colors.transparent,
          elevation: 16,
          shadowColor: Colors.black.withValues(alpha: 0.72),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(10),
            side: const BorderSide(color: dialogBorder),
          ),
          textStyle: const TextStyle(color: ink, fontSize: 13),
        ),
        filledButtonTheme: FilledButtonThemeData(
          style: FilledButton.styleFrom(
            backgroundColor: mint,
            foregroundColor: bg,
            disabledBackgroundColor: line,
            disabledForegroundColor: muted,
            minimumSize: const Size(84, 38),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
            textStyle: const TextStyle(
              fontSize: 13,
              fontWeight: FontWeight.w600,
            ),
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(8),
            ),
          ),
        ),
        outlinedButtonTheme: OutlinedButtonThemeData(
          style: OutlinedButton.styleFrom(
            foregroundColor: ink,
            side: const BorderSide(color: dialogBorder),
            minimumSize: const Size(84, 38),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
            textStyle: const TextStyle(
              fontSize: 13,
              fontWeight: FontWeight.w500,
            ),
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(8),
            ),
          ),
        ),
        inputDecorationTheme: InputDecorationTheme(
          filled: true,
          fillColor: dialogSurface,
          contentPadding: const EdgeInsets.symmetric(
            horizontal: 14,
            vertical: 12,
          ),
          border: OutlineInputBorder(
            borderRadius: BorderRadius.circular(8),
            borderSide: const BorderSide(color: line),
          ),
          enabledBorder: OutlineInputBorder(
            borderRadius: BorderRadius.circular(8),
            borderSide: const BorderSide(color: line),
          ),
          focusedBorder: OutlineInputBorder(
            borderRadius: BorderRadius.circular(8),
            borderSide: const BorderSide(color: mint, width: 1.5),
          ),
          errorBorder: OutlineInputBorder(
            borderRadius: BorderRadius.circular(8),
            borderSide: const BorderSide(color: amber),
          ),
          focusedErrorBorder: OutlineInputBorder(
            borderRadius: BorderRadius.circular(8),
            borderSide: const BorderSide(color: amber, width: 1.5),
          ),
          helperStyle: const TextStyle(color: muted, fontSize: 12),
          errorStyle: const TextStyle(color: amber, fontSize: 12),
        ),
        switchTheme: SwitchThemeData(
          thumbColor: WidgetStateProperty.resolveWith(
            (s) => s.contains(WidgetState.selected) ? bg : muted,
          ),
          trackColor: WidgetStateProperty.resolveWith(
            (s) => s.contains(WidgetState.selected) ? mint : soft,
          ),
          trackOutlineColor: WidgetStateProperty.resolveWith(
            (s) => s.contains(WidgetState.selected) ? mint : line,
          ),
        ),
        sliderTheme: SliderThemeData(
          trackHeight: 4,
          activeTrackColor: mint,
          inactiveTrackColor: line,
          tickMarkShape: SliderTickMarkShape.noTickMark,
          thumbShape: const RoundSliderThumbShape(enabledThumbRadius: 6),
          overlayShape: const RoundSliderOverlayShape(overlayRadius: 12),
        ),
      ),
      home: Console(args),
    ),
  );
}

class Console extends StatefulWidget {
  final List<String> args;
  const Console(this.args, {super.key});
  @override
  State<Console> createState() => _ConsoleState();
}

class _ConsoleState extends State<Console> with SingleTickerProviderStateMixin {
  late Engine engine;
  Engine? candidate;
  Engine? standby;
  Json original = {};
  CycleClock? clockwork;
  int page = 0;
  bool seeking = false;
  (int, double, double, double, double, double)? demoCamera;
  int frameView = 0;
  bool rackOpen = false, rackInside = false;
  bool enforcing = false, changing = false;
  bool canRecover = false,
      writing = false,
      recheck = false,
      testRecovery = false;
  int lastSave = 0;
  double? savedAt;
  String previousPoint = '', saveError = '';
  String scenario = 'return';
  Json? get held => state['changer']?['hold'];
  bool execution = false, demoWasExecution = false;
  bool get blocked => info['blocked'] == true;
  bool get bare => state['cycle']?['empty'] == true;
  bool get completed =>
      execution && state['completed'] == true && fault.isEmpty && !door;
  double get through => (state['executedThrough'] as num?)?.toDouble() ?? 0;
  String get outcome => blocked
      ? info['preflight']
      : completed
      ? '仿真完成'
      : '预览结束';
  Json get runContext => {
    'execution': execution,
    'density': [for (final name in stock) materials[name]!],
    'fault': fault,
    'door': door,
  };
  void resumePoint() {
    if (blocked || loading) return;
    jump(t: through, restore: true);
  }

  int ticket = 0;
  int revision = 0;
  int? exhausted;
  double exhaustedMass = 0;
  int frameCount = 0;
  String get phase => state['mode'] ?? '';
  bool get atEnd => state['cycle']?['kind'] == 'done';
  void abandon() {
    gen++;
    candidate?.dispose();
    candidate = null;
    setState(() {
      loading = false;
      dirty = info.isNotEmpty;
      if (info.isEmpty) error = '已取消载入';
    });
  }

  static const _textureChannel = MethodChannel('axis_print/texture');
  final key = GlobalKey();
  final watch = Stopwatch()..start();
  final frameTick = ValueNotifier<int>(0);
  final cameraTick = ValueNotifier<int>(0);
  late final Ticker ticker;
  Json info = {}, state = {}, seek = {};
  ui.Image? image;
  int? gpuTextureId;
  int? pixelTextureId;
  bool useGpuTexture = false;
  int sinkPtr = 0;
  bool hasTextureFrame = false;
  int? get activeTextureId =>
      useGpuTexture ? (gpuTextureId ?? pixelTextureId) : pixelTextureId;
  bool get hasFrame => (gpuTextureId != null || pixelTextureId != null)
      ? hasTextureFrame
      : image != null;
  bool busy = false,
      dirty = false,
      playing = false,
      loading = false,
      door = false,
      ams = true,
      single = false,
      trails = false;
  int surface = 1, finish = 0;
  int cam = 0, color = 0, tab = 0, gen = 0, previous = 0, slot = 0;
  static const chamberYaw = 0.0, chamberPitch = 0.0;
  double yaw = chamberYaw,
      pitch = chamberPitch,
      zoom = 1,
      dx = 0,
      dy = 0,
      time = 0,
      rate = 64;
  String error = '', fault = '';
  Size size = Size.zero, renderSize = Size.zero;
  int resizeSettleAt = 0;
  List<String> stock = List.filled(9, 'PLA')..[7] = 'TPU 75A';
  List<double> grams = List.filled(9, 1000.0);
  List<int> dry = [0, 0];
  double get total => info['total'] ?? 1.0;
  int get tool => state['tool'] ?? 0;
  Json get profile => info['profile'];
  Json get extra => {
    'cycleVersion': 2,
    'stock': stock,
    'grams': grams,
    'dry': dry,
  };
  Color swatch(int k) => Color(0xff000000 | info['colors'][k]);
  double mass(int i, {bool finalValue = false}) =>
      ((finalValue ? info['usage'] : state['used'])[i] as num) *
      materials[stock[i]]! /
      1000.0;
  @override
  void initState() {
    super.initState();
    unawaited(_initTexture());
    ticker = createTicker((_) => tick())..start();
    final apple =
        widget.args.contains('--apple') ||
        widget.args.contains('--print-apple');
    if (apple) {
      cam = 4;
      pitch = 0.25;
      yaw = 0.4;
      zoom = 1.19;
    }
    if (widget.args.contains('--octopus')) {
      unawaited(sample(23, startPrint: false));
    } else {
      unawaited(sample(apple ? 4 : 0));
    }
    unawaited(discoverRecovery());
  }

  Future<void> _initTexture() async {
    _textureChannel.setMethodCallHandler((call) async {
      if (call.method == 'fileDropped' && call.arguments is String) {
        final path = call.arguments as String;
        final lower = path.toLowerCase();
        const exts = ['.stl', '.3mf', '.gcode', '.gco', '.gc', '.aprint', '.txt'];
        if (!exts.any(lower.endsWith)) {
          message('暂不支持拖入该格式，请拖入 STL / 3MF / G-code / 工程文件');
          return;
        }
        final name = File(path).uri.pathSegments.last;
        if (mounted && !loading) {
          change(() => playing = false);
          unawaited(load({'open': path, 'name': name, 'profile': profile}));
        }
      }
    });
    try {
      final result = await _textureChannel.invokeMapMethod<String, dynamic>(
        'create',
      );
      if (!mounted || result == null) return;
      final gpuId = result['gpuId'] as int?;
      final pxId = result['id'] as int?;
      final sink = result['sink'] as int?;
      if (sink != null && sink != 0) {
        if (gpuId != null && gpuId >= 0) gpuTextureId = gpuId;
        if (pxId != null && pxId >= 0) pixelTextureId = pxId;
        if (gpuTextureId != null || pixelTextureId != null) {
          sinkPtr = sink;
        }
      }
    } catch (_) {
      // Headless tests or unsupported hosts cleanly fall back to RawImage.
    }
  }

  @override
  void dispose() {
    ticker.dispose();
    frameTick.dispose();
    cameraTick.dispose();
    image?.dispose();
    candidate?.dispose();
    standby?.dispose();
    if (info.isNotEmpty) engine.dispose();
    super.dispose();
  }

  void message(Object s) {
    if (mounted) {
      ScaffoldMessenger.of(context)
        ..clearSnackBars()
        ..showSnackBar(SnackBar(content: Text('$s')));
    }
  }

  bool choosing = false;
  final libraryKey = GlobalKey();
  final calibrationFrame = GlobalKey();
  final dialogFrame = GlobalKey();
  final calibrationKey = GlobalKey<_CalibrationState>();
  late final Future<List<Json>> catalog = readCatalog();
  late int lastSelection = widget.args.contains('--sculptures') ? 14 : 5;

  String _sculptureAssetPath(String stl) {
    final exeDir = File(Platform.resolvedExecutable).parent.path;
    if (Platform.isMacOS) {
      return '$exeDir/../Frameworks/App.framework/Resources/flutter_assets/assets/sculptures/$stl';
    }
    return '$exeDir/data/flutter_assets/assets/sculptures/$stl';
  }

  Future<void> sample(int id, {bool? startPrint}) async {
    if (loading) return;
    final old = clockwork;
    final stamp = gen;
    final Json? mesh = _sculptures.contains(id) ? (await catalog)[id] : null;
    if (!mounted || gen != stamp || loading) return;
    // Desktop bundles ship these meshes as ordinary files. Let the native worker
    // read the binary STL and retain its bytes for rebuild/save/recovery.
    await load({
      if (mesh == null)
        'source': {'id': id}
      else ...{
        'open': _sculptureAssetPath('${mesh['stl']}'),
        'profile': mesh['profile'],
      },
      'name': samples[id],
      'fraction': startPrint == true
          ? 0.0
          : startPrint == false || id >= 4
          ? 1.0
          : id == 0
          ? 0.728
          : 0.71,
    });
    if (!mounted || clockwork == old || startPrint == null) return;
    lastSelection = id;
    final entry = (await catalog)[id];
    if (!mounted) return;
    view(startPrint ? 0 : 4);
    color = 0;
    trails = false;
    if (!startPrint) {
      yaw = entry['yaw'];
      pitch = entry['pitch'];
      zoom = entry['zoom'];
    } else {
      play();
    }
  }

  Future<void> load(Json q) async {
    if (loading) return;
    final id = ++gen;
    final worker = standby ?? Engine();
    standby = null;
    candidate = worker;
    final spec = q['rebuild'] == true ? {...original, ...q} : q;
    ticket++;
    busy = false;
    seeking = false;
    setState(() {
      loading = true;
      playing = false;
      enforcing = false;
      error = '';
    });
    try {
      final r = await worker.call({'op': 'load', 'stock': stock, ...spec});
      if (!mounted || id != gen) return;
      final next = CycleClock(r);
      next.follow = clockwork?.follow ?? 1;
      if (info.isNotEmpty) {
        await engine.disposeAndWait();
        if (!mounted || id != gen) return;
      }
      engine = worker;
      candidate = null;
      original = {'snapshot': r['snapshot'], 'name': r['name']};
      clockwork = next;
      execution = false;
      demoWasExecution = false;
      page = 0;
      demoCamera = null;
      enforcing = false;
      exhausted = null;
      info = r;
      if (q['rebuild'] != true) {
        surface = (r['quality']?['supportSegments'] ?? 0) > 0 ? 0 : 1;
      } else if ((r['quality']?['supportSegments'] ?? 0) > 0) {
        surface = 0;
      }
      profile['nozzle'] = [
        for (num v in profile['nozzle']) double.parse(fmt(v)),
      ];
      final e = r['extra'];
      if (e is Map) {
        if (e['stock'] is List &&
            e['stock'].length == 9 &&
            e['stock'].every((v) => materials.containsKey(v))) {
          stock = List<String>.from(e['stock']);
        }
        if (e['grams'] is List &&
            e['grams'].length == 9 &&
            e['grams'].every((v) => v is num && v >= 0)) {
          grams = [for (num v in e['grams']) v.toDouble()];
        }
        if (e['dry'] is List &&
            e['dry'].length == 2 &&
            e['dry'].every((v) => v is int && v >= 0 && v <= 85)) {
          dry = List<int>.from(e['dry']);
        }
      }
      stock[7] = profile['nine']
          ? (stock[7] == 'TPU 75A' ? 'PLA' : stock[7])
          : 'TPU 75A';
      time = r['initial'];
      state = r.remove('initialStats');
      image?.dispose();
      image = null;
      hasTextureFrame = false;
      seek = {};
      fault = '';
      single = false;
      dirty = true;
      tab = 0;
      recheck = r['recovery'] != null;
      savedAt = recheck ? through : null;
      saveError = '';
      previousPoint = '';
      lastSave = 0;
      if (recheck) {
        final Json saved = r['recovery'];
        execution = true;
        door = door || saved['door'] == true;
        exhausted = saved['empty'];
        fault = held?['label'] ?? saved['fault'] ?? '';
        if (exhausted != null) {
          exhaustedMass = mass(exhausted!);
          slot = exhausted!;
          fault = '${slot + 1} 号槽断料';
        }
        tab = 3;
      }
    } catch (e) {
      if (!mounted || id != gen) return;
      dirty = info.isNotEmpty;
      if (info.isEmpty) {
        error = '$e';
      } else {
        message(e);
      }
    } finally {
      if (candidate == worker) {
        worker.dispose();
        candidate = null;
      }
      if (mounted && id == gen) {
        setState(() {
          loading = false;
        });
        if (standby == null &&
            !widget.args.contains('--preview') &&
            !widget.args.contains('--gallery')) {
          standby = Engine();
        }
      }
    }
  }

  int refineAt = 0;
  int renderRetries = 0, fastUntil = 0;
  void moveCamera(VoidCallback update) {
    if (loading) return;
    final prevZoom = zoom;
    update();
    dirty = true;
    if (!useGpuTexture) {
      refineAt = watch.elapsedMicroseconds + 165000;
    }
    if ((zoom - prevZoom).abs() > 1e-6) {
      cameraTick.value++;
    }
  }

  void magnify(double factor) {
    final next = zoomBy(zoom, factor);
    if (next != zoom) moveCamera(() => zoom = next);
  }

  void tick() {
    final now = watch.elapsedMicroseconds;
    if (writing ||
        changing ||
        loading ||
        info.isEmpty ||
        size.isEmpty ||
        busy) {
      return;
    }
    if (!playing && !dirty && refineAt == 0 && resizeSettleAt == 0) return;
    final dt = ((now - previous) * .000001).clamp(0.0, .12);
    previous = now;
    final flow = clockwork!;
    final from = time;
    if (playing && seek.isEmpty) {
      time = flow.advance(time, dt, rate);
      dirty = true;
      if (time >= total || flow.demoDone) playing = false;
    }
    if (refineAt != 0 && now >= refineAt) {
      refineAt = 0;
      dirty = true;
    }
    if (resizeSettleAt != 0 && now >= resizeSettleAt) {
      resizeSettleAt = 0;
      if (renderSize != size) {
        renderSize = size;
        dirty = true;
      }
    }
    if (!dirty || busy) return;
    busy = true;
    dirty = false;
    final camera = cam;
    final bool gpuNative =
        (useGpuTexture || (!hasTextureFrame && gpuTextureId != null)) &&
        now >= fastUntil;
    final moving = gpuNative
        ? false
        : refineAt != 0 ||
              seek.isNotEmpty && !playing ||
              playing && now < fastUntil;
    final thisFrame = ++ticket;
    final desired = revision;
    final checkStock = enforcing && seek.isEmpty && flow.demo == null;
    final started = watch.elapsedMilliseconds;
    final targetSize = renderSize.isEmpty ? size : renderSize;
    final (w, h) = gpuNative
        ? gpuFrameSize(targetSize)
        : frameSize(targetSize, moving: moving, playing: playing);
    final request = {
      'op': 'draw',
      'w': w,
      'h': h,
      if (sinkPtr != 0) 'sink': sinkPtr,
      'execution': execution,
      if (checkStock) 'from': from,
      if (checkStock)
        'budget': [
          for (int n = 0; n < 9; n++) grams[n] * 1000 / materials[stock[n]]!,
        ],
      'camera': {
        'view': camera,
        'surface': surface,
        'finish': finish,
        'pixels': math.min(targetSize.height, h.toDouble()),
        'fast': moving,
        'yaw': yaw,
        'pitch': pitch,
        'zoom': zoom,
        'dx': dx,
        'dy': dy,
        'color': color,
        'trails': trails,
        'playing': playing,
        'dry': dry,
        'single': single,
        'door': door,
        'ams': ams,
        'rack_open': rackOpen,
        'rack_inside': rackInside,
      },
      'time': time,
      ...seek,
    };
    final before = gen;
    final jumping = seek.isNotEmpty;
    seeking = jumping;
    seek = {};
    drawFrame(
          engine.call,
          request,
          () =>
              mounted &&
              before == gen &&
              thisFrame == ticket &&
              desired == revision,
          () {
            renderRetries++;
            fastUntil = watch.elapsedMicroseconds + 2000000;
          },
        )
        .then((r) {
          final ui.Image? next = r.remove('image') as ui.Image?;
          final bool presented = r.remove('presented') == true;
          final bool usedGpu = r.remove('gpu') == true;
          if (!mounted ||
              before != gen ||
              // During continuous scrubbing show intermediate previews without changing the newest target.
              (desired != revision && !(jumping && seek.isNotEmpty)) ||
              thisFrame != ticket) {
            next?.dispose();
            return;
          }
          final old = image;
          final wasHasTex = hasTextureFrame;
          final wasUseGpu = useGpuTexture;
          final wasPlaying = playing;
          final wasExec = execution;
          final wasFault = fault;
          final wasTab = tab;
          final wasError = error;
          final wasHeld = held != null;
          final wasFrameView = frameView;
          final prevTime = state['time'];
          final prevI = state['i'];
          final prevLayer = state['layer'];

          void applyFrame() {
            if (presented) {
              useGpuTexture = usedGpu && gpuTextureId != null;
              hasTextureFrame = true;
              image = null;
            } else {
              image = next;
            }
            state = r;
            frameCount++;
            frameView = camera;
            if (!playing && moving && refineAt == 0) dirty = true;
            if (moving && watch.elapsedMilliseconds - started > 70) {
              refineAt = watch.elapsedMicroseconds + 150000;
            }
            error = '';
            if (jumping && seek.isEmpty) time = r['time'];
            if (checkStock && r['execution'] != true) execution = false;
            if (held != null) {
              if (checkStock) time = r['time'];
              if (fault != held!['label']) tab = 3;
              fault = held!['label'];
              playing = false;
              enforcing = false;
            } else if (r['empty'] != null && checkStock) {
              exhausted = r['empty'];
              exhaustedMass = mass(exhausted!);
              time = r['time'];
              playing = false;
              enforcing = false;
              fault = '${exhausted! + 1} 号槽断料';
              slot = exhausted!;
              tab = 1;
              dirty = true;
            } else if (!playing) {
              enforcing = false;
            }
          }

          applyFrame();
          final structuralChange =
              !presented ||
              !wasHasTex ||
              wasUseGpu != useGpuTexture ||
              wasPlaying != playing ||
              wasExec != execution ||
              wasFault != fault ||
              wasTab != tab ||
              wasError != error ||
              wasHeld != (held != null) ||
              wasFrameView != frameView;
          if (structuralChange) {
            setState(() {});
          }
          if (structuralChange ||
              jumping ||
              prevTime != state['time'] ||
              prevI != state['i'] ||
              prevLayer != state['layer']) {
            frameTick.value++;
          }
          old?.dispose();
          if (recoveryEnabled && through > 0 && (checkStock || !playing)) {
            unawaited(savePoint());
          }
          if (widget.args.contains('--gallery') && !captured) {
            captured = true;
            unawaited(library());
          }
          if (widget.args.contains('--stress') && !captured) {
            captured = true;
            unawaited(stress());
          }
          if (widget.args.any((a) => a.startsWith('--stl-batch=')) &&
              !captured) {
            captured = true;
            unawaited(stlBatchTest());
          }
          if (widget.args.contains('--print-apple') && !captured) {
            captured = true;
            unawaited(printApple());
          }
          if (widget.args.contains('--preview') && !captured) {
            captured = true;
            unawaited(capture());
          }
        })
        .catchError((e) {
          if (mounted &&
              before == gen &&
              thisFrame == ticket &&
              revision == desired) {
            setState(() {
              error = '$e';
              dirty = false;
              enforcing = false;
              refineAt = 0;
              playing = false;
            });
          }
        })
        .whenComplete(() {
          if (thisFrame == ticket) {
            busy = false;
            seeking = false;
          }
        });
  }

  bool captured = false;
  Future<void> capture() async {
    await WidgetsBinding.instance.endOfFrame;
    final img =
        await (key.currentContext!.findRenderObject() as RenderRepaintBoundary)
            .toImage();
    final bytes = await img.toByteData(format: ui.ImageByteFormat.png);
    img.dispose();
    final file = File(
      '${File(Platform.resolvedExecutable).parent.path}/console.png',
    );
    await file.writeAsBytes(bytes!.buffer.asUint8List());
    if (widget.args.contains('--verify')) {
      final dir = file.parent;
      final results = <String>[];
      Future<void> frame(String name) async {
        do {
          await Future<void>.delayed(const Duration(milliseconds: 40));
        } while (dirty || busy || loading || refineAt != 0);
        await WidgetsBinding.instance.endOfFrame;
        if (error.isNotEmpty) throw StateError(error);
        final img =
            await (key.currentContext!.findRenderObject()
                    as RenderRepaintBoundary)
                .toImage();
        final data = await img.toByteData(format: ui.ImageByteFormat.png);
        img.dispose();
        await File(
          '${dir.path}/$name.png',
        ).writeAsBytes(data!.buffer.asUint8List());
        results.add(
          '$name ${state["time"]} ${state["layer"]} ${state["mode"]}',
        );
      }

      view(1);
      tab = 1;
      await frame('machine');
      view(5);
      tab = 2;
      jump(t: info['changes'][2] + 2.5);
      await frame('rack');
      view(2);
      tab = 3;
      jump(layer: 112);
      await frame('tip');
      view(3);
      single = true;
      tab = 0;
      jump(t: total);
      await frame('layer');
      await sample(2);
      view(6);
      tab = 1;
      await frame('feed');
      view(4);
      tab = 0;
      jump(t: 0);
      await frame('start');
      play();
      await Future<void>.delayed(const Duration(milliseconds: 800));
      play();
      await frame('play');
      if (time <= 0 || playing || state['layer'] == null) {
        throw StateError('Playback failed');
      }
      await File('${dir.path}/check.txt').writeAsString(results.join('\n'));
    }
    exit(0);
  }

  void jump({
    double? t,
    int? layer,
    int? step,
    int? ln,
    bool end = false,
    bool restore = false,
  }) {
    if (loading || info.isEmpty) return;
    revision++;
    demoCamera = null;
    clockwork!.release();
    execution = restore;
    enforcing = false;
    setState(() {
      playing = false;
      time = (t ?? time).clamp(0, total);
      seek = {
        'layer': ?layer,
        if (step != null) 'step': math.max(step, 0),
        'line': ?ln,
        'end': end,
      };
      dirty = true;
    });
  }

  void nextStep() {
    if (state['i'] >= info['segments'] - 1) {
      jump(t: total);
    } else {
      jump(step: state['i'] + 1);
    }
  }

  void finishedView() {
    single = false;
    trails = false;
    color = 0;
    view(4);
    jump(t: total);
  }

  void play() {
    if (loading || info.isEmpty) return;
    if (recheck) {
      selectPanel(3);
      message('请先核对续打机位和余料');
      return;
    }
    if (door || fault.isNotEmpty) {
      message(
        door
            ? '模拟联锁已触发，请先关门'
            : held != null
            ? '请在诊断页恢复换头信号并复检'
            : '请先处理故障或补料，并复位告警',
      );
      return;
    }
    setState(() {
      if (clockwork!.demoDone) {
        time = clockwork!.begin(clockwork!.demo!, time);
      } else if (time >= total && seek.isEmpty && !seeking) {
        time = 0;
      }
      playing = !playing;
      if (playing && clockwork!.demo == null) {
        execution =
            !blocked &&
            seek.isEmpty &&
            !seeking &&
            (time == 0 || (execution && time <= through + 0.0000001));
      }
      enforcing = playing && execution && clockwork!.demo == null;
      dirty = true;
      previous = watch.elapsedMicroseconds;
    });
  }

  void refresh(VoidCallback fn) => setState(fn);
  void selectPanel(int n) => setState(() => tab = n);
  void change(VoidCallback fn) {
    setState(fn);
    dirty = true;
  }

  void toggleInside() {
    rackOpen = false;
    rackInside = !rackInside;
    view(5);
  }

  void toggleRack() {
    rackInside = false;
    rackOpen = !rackOpen;
    view(5);
  }

  void view(int n) => change(() {
    refineAt = 0;

    cam = n;
    zoom = 1;
    dx = 0;
    dy = 0;
    yaw = [
      chamberYaw,
      0.4,
      0.38,
      0.0,
      0.48,
      rackInside
          ? math.pi
          : rackOpen
          ? 0.09
          : 0.0,
      0.64,
    ][n];
    pitch = [
      chamberPitch,
      0.084,
      0.22,
      1.5706,
      0.45,
      rackInside
          ? 0.16
          : rackOpen
          ? 0.92
          : 0.0,
      0.55,
    ][n];
  });
  @override
  Widget build(BuildContext context) {
    final ready = state.isNotEmpty;
    return RepaintBoundary(
      key: key,
      child: Scaffold(
        body: CallbackShortcuts(
          bindings: !ready || loading
              ? {}
              : {
                  const SingleActivator(LogicalKeyboardKey.space): play,
                  const SingleActivator(LogicalKeyboardKey.arrowLeft): () =>
                      jump(step: state['i'] - 1),
                  const SingleActivator(LogicalKeyboardKey.arrowRight):
                      nextStep,
                  const SingleActivator(LogicalKeyboardKey.arrowUp): () =>
                      jump(layer: state['layer'] + 1),
                  const SingleActivator(LogicalKeyboardKey.arrowDown): () =>
                      jump(layer: state['layer'] - 1),
                  const SingleActivator(LogicalKeyboardKey.home): () =>
                      jump(t: 0),
                  const SingleActivator(LogicalKeyboardKey.end): () =>
                      jump(t: total),
                  const SingleActivator(LogicalKeyboardKey.keyO, control: true):
                      open,
                  const SingleActivator(LogicalKeyboardKey.keyO, meta: true):
                      open,
                  const SingleActivator(
                    LogicalKeyboardKey.keyS,
                    control: true,
                  ): () =>
                      save('project'),
                  const SingleActivator(LogicalKeyboardKey.keyS, meta: true):
                      () => save('project'),
                },
          child: Focus(
            autofocus: true,
            child: Column(
              children: [
                header(),
                Expanded(
                  child: Row(
                    children: [
                      Expanded(child: viewport()),
                      if (ready)
                        SizedBox(
                          width: MediaQuery.sizeOf(context).width >= 1280
                              ? 349
                              : 310,
                          child: RepaintBoundary(
                            child: AbsorbPointer(
                              absorbing: loading,
                              child: sidebar(),
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
                if (ready)
                  RepaintBoundary(
                    child: AbsorbPointer(
                      absorbing: loading,
                      child: ValueListenableBuilder<int>(
                        valueListenable: frameTick,
                        builder: (_, _, _) => journey(),
                      ),
                    ),
                  ),
                if (ready)
                  RepaintBoundary(
                    child: AbsorbPointer(absorbing: loading, child: timeline()),
                  ),
                if (ready) status(),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget viewport() => LayoutBuilder(
    builder: (_, box) {
      if (size != box.biggest) {
        size = box.biggest;
        if (renderSize.isEmpty || !hasFrame) {
          renderSize = size;
          resizeSettleAt = 0;
          dirty = true;
        } else if (useGpuTexture) {
          // Keep existing DXGI/Metal GPU surface & render targets intact while
          // dragging the window edge; resize cleanly once 220 ms after settling.
          resizeSettleAt = watch.elapsedMicroseconds + 220000;
        } else {
          renderSize = size;
          refineAt = watch.elapsedMicroseconds + 165000;
          dirty = true;
        }
      }
      return ClipRect(
        child: Stack(
          fit: StackFit.expand,
          children: [
            Listener(
              onPointerSignal: (e) {
                if (e is PointerScrollEvent) {
                  magnify(math.exp(-e.scrollDelta.dy * 0.0014));
                } else if (e is PointerScaleEvent) {
                  magnify(e.scale);
                }
              },
              onPointerMove: (e) {
                if (e.buttons == 0) return;
                moveCamera(() {
                  if (e.buttons != 1 ||
                      HardwareKeyboard.instance.isShiftPressed) {
                    dx -= e.delta.dx / size.height;
                    dy += e.delta.dy / size.height;
                  } else {
                    yaw -= e.delta.dx * 0.007;
                    pitch = (pitch + e.delta.dy * 0.007).clamp(-1.5, 1.5706);
                  }
                });
              },
              child: GestureDetector(
                onDoubleTap: () => view(cam),
                child: (gpuTextureId != null || pixelTextureId != null)
                    ? (hasTextureFrame && activeTextureId != null
                          ? RepaintBoundary(
                              child: Texture(
                                textureId: activeTextureId!,
                                filterQuality: FilterQuality.medium,
                              ),
                            )
                          : const SizedBox.expand())
                    : RawImage(
                        image: image,
                        fit: BoxFit.fill,
                        filterQuality: FilterQuality.medium,
                      ),
              ),
            ),
            if (state.isNotEmpty) ...[
              Positioned(
                top: 14,
                left: 16,
                right: 16,
                child: Row(
                  children: [
                    tile(
                      Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          for (int i = 0; i < views.length; i++)
                            button(
                              icons[i],
                              size.width > 850 || cam == i ? views[i] : '',
                              () => view(i),
                              tip: views[i],
                              on: cam == i,
                              small: true,
                            ),
                        ],
                      ),
                      color: bg.withValues(alpha: 0.93),
                      pad: 4,
                    ),
                    const Spacer(),
                    tile(
                      Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          ValueListenableBuilder<int>(
                            valueListenable: cameraTick,
                            builder: (_, _, _) =>
                                size.width > 930 && (zoom - 1).abs() > 0.01
                                ? Padding(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 6,
                                    ),
                                    child: txt(
                                      '${zoom.toStringAsFixed(2)}×',
                                      mono: true,
                                      size: 11,
                                      c: mint,
                                    ),
                                  )
                                : const SizedBox.shrink(),
                          ),
                          button(
                            Icons.fit_screen,
                            '',
                            () => view(cam),
                            tip: '重置相机',
                            small: true,
                          ),
                          button(
                            Icons.add,
                            '',
                            () => magnify(1.2),
                            tip: '放大',
                            small: true,
                          ),
                          button(
                            Icons.remove,
                            '',
                            () => magnify(1 / 1.2),
                            tip: '缩小',
                            small: true,
                          ),
                        ],
                      ),
                      color: bg.withValues(alpha: 0.93),
                      pad: 4,
                    ),
                  ],
                ),
              ),
              if (cam == 4 &&
                  (info['surface'] != null || color == 0 && !single))
                Positioned(top: 58, left: 16, child: surfacePanel()),
              Positioned(
                bottom: 15,
                left: 16,
                child: tile(
                  ValueListenableBuilder<int>(
                    valueListenable: frameTick,
                    builder: (_, _, _) => Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        for (int i = 0; i < 3; i++) ...[
                          txt(
                            'XYZ'[i],
                            c: [const Color(0xffff8674), mint, blue][i],
                            bold: true,
                            mono: true,
                          ),
                          gap(6),
                          txt(fmt(state['pos'][i], 2), mono: true),
                          gap(14),
                        ],
                        txt('mm', c: muted, size: 11),
                      ],
                    ),
                  ),
                  color: bg.withValues(alpha: 0.91),
                ),
              ),
              Positioned(
                right: 14,
                bottom: 14,
                child: tile(
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      if (cam == 1) ...[
                        button(
                          Icons.door_front_door_outlined,
                          door ? '关门' : '开门',
                          () => change(() {
                            door = !door;
                            playing = false;
                          }),
                          small: true,
                          on: door,
                        ),
                        button(
                          Icons.view_in_ar,
                          'AMS',
                          () => change(() => ams = !ams),
                          tip: ams ? '隐藏供料仓和上部管束，仅查看主机' : '显示供料仓与管束外罩',
                          on: ams,
                          small: true,
                        ),
                      ] else if (cam < 5) ...[
                        button(
                          Icons.stacked_line_chart,
                          '空移',
                          () => change(() => trails = !trails),
                          on: trails,
                          small: true,
                        ),
                        button(
                          Icons.layers,
                          '单层',
                          () => change(() => single = !single),
                          on: single,
                          small: true,
                        ),
                        Semantics(
                          container: true,
                          child: PopupMenuButton<int>(
                            tooltip: '路径着色',
                            initialValue: color,
                            onSelected: (k) => change(() => color = k),
                            itemBuilder: (_) => [
                              for (int i = 0; i < 9; i++)
                                PopupMenuItem(
                                  value: i,
                                  child: Text(
                                    [
                                      '耗材颜色',
                                      '速度  0–300 mm/s',
                                      '高度  0–最大 Z',
                                      '流量  0–40 mm³/s',
                                      '几何预检  ·  红色风险段',
                                      '支撑  ·  青色路径',
                                      '冷却  ·  沉积 5 秒后温度',
                                      '翘曲  ·  相对指数',
                                      '拉丝  ·  空移风险',
                                    ][i],
                                  ),
                                ),
                            ],
                            child: Padding(
                              padding: const EdgeInsets.all(7),
                              child: Row(
                                children: [
                                  txt(
                                    [
                                      '耗材',
                                      '速度',
                                      '高度',
                                      '流量',
                                      '预检',
                                      '支撑',
                                      '冷却',
                                      '翘曲',
                                      '拉丝',
                                    ][color],
                                    size: 12,
                                  ),
                                  const Icon(Icons.expand_more, size: 16),
                                ],
                              ),
                            ),
                          ),
                        ),
                      ] else if (cam == 5) ...[
                        button(
                          Icons.flip_camera_android_outlined,
                          '泊位内侧',
                          toggleInside,
                          small: true,
                          on: rackInside,
                        ),
                        button(
                          Icons.layers_outlined,
                          '机构剖视',
                          toggleRack,
                          small: true,
                          on: rackOpen,
                        ),
                        gap(6),
                        ValueListenableBuilder<int>(
                          valueListenable: frameTick,
                          builder: (_, _, _) => txt(
                            state['cycle']?['empty'] == true
                                ? '滑车空载'
                                : 'T$tool',
                            c: mint,
                            mono: true,
                          ),
                        ),
                      ] else
                        txt('AMS 3H   /   9 SLOTS', c: mint, mono: true),
                    ],
                  ),
                  color: bg.withValues(alpha: 0.93),
                  pad: 4,
                ),
              ),
              if (color != 0 && cam < 5)
                Positioned(
                  right: 16,
                  bottom: 67,
                  child: tile(
                    Column(
                      children: [
                        txt(
                          [
                            '',
                            '0 – 300 mm/s',
                            '0 – 最大 Z',
                            '0 – 40 mm³/s',
                            '红色 · 风险段',
                            '青色 · 支撑',
                            '5 秒后 0–250 °C',
                            '翘曲 0–100',
                            '拉丝 0–100',
                          ][color],
                          size: 11,
                        ),
                        gap(5),
                        if (color != 4 && color != 5)
                          Container(
                            width: 110,
                            height: 4,
                            decoration: const BoxDecoration(
                              gradient: LinearGradient(
                                colors: [
                                  Color(0xff003cff),
                                  Color(0xff80dc80),
                                  Color(0xffff3c00),
                                ],
                              ),
                            ),
                          ),
                      ],
                    ),
                    color: bg,
                  ),
                ),
              if (recheck || door || fault.isNotEmpty)
                Positioned(
                  left: 18,
                  top: 72,
                  child: tile(
                    txt(
                      recheck
                          ? '续打暂停  ·  请在诊断页核对机位'
                          : door
                          ? '前门已开  ·  暂停联锁'
                          : '故障  ·  $fault',
                      c: amber,
                    ),
                  ),
                ),
            ],
            if (loading)
              const ModalBarrier(dismissible: false, color: Colors.black38),
            if (error != '')
              Center(
                child: tile(
                  Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(error),
                      gap(),
                      button(Icons.refresh, '重新载入任务', recover),
                    ],
                  ),
                ),
              ),
            if (loading || !hasFrame && error == '')
              Center(
                child: tile(
                  Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      const CircularProgressIndicator(),
                      gap(),
                      txt(loading ? '正在解析任务并预检' : '正在生成首帧'),
                      if (loading) button(Icons.close, '取消载入', abandon),
                    ],
                  ),
                ),
              ),
          ],
        ),
      );
    },
  );
}
