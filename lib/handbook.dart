// ignore: deprecated_member_use
import 'package:flutter/material.dart';

const sections = <String, Map<String, String>>{
  '产品概览': {
    '拓竹 H3C  ·  FDM':
        '封闭式熔融沉积。成型包络 330 × 320 × 325 mm，钢铝机架、塑料与玻璃外壳。搭配 AMS 3H 的组合外形 493 × 571 × 1016 mm，净重 36.28 kg。',
    'Swaptek  ·  九头':
        '打印头分别供电、通信、加热和进料。主动控温，接触测温。挂架在玻璃门内侧贴着前框升降，打印时升起，换头时下降。九路管束穿过主机顶部，收在 AMS 3H 下部的烟色观察窗和两侧磁吸板内。T0 到 T8 分别对应实体 1 到 9 号头。',
    '打印头如何固定':
        '打印时，工具头通过轴承沿 X 轴导轨移动，锁紧电机驱动锁销和弹片，将打印头拉紧到定位锥面。换头时升降挂架落下，泊位承托并吸住旧头后，工具头才松锁退出。接入新头时，先锁紧再退出泊位。锁销、托座和磁吸位置为原理示意。绿色表示锁紧，琥珀色表示解锁中、空载或锁紧中。',
    '挂架观察':
        '「整机」显示完整外罩，AMS 按钮仅切换展示层，隐藏时以示意顶板封住穿管口。「腔内」剖去前门，保留上框。「挂架」单独展示九个泊位和管束。「泊位内侧」从腔内朝前门看，左右顺序与正面相反。此视角隐藏横梁和滑车，只展示泊位及已就位的打印头。上方管束按仿真耗材颜色区分。白灯表示停靠，暗灯表示空位，换头时琥珀色与绿色分别指示归还位和接入位。下沿短线指示空载滑车位置。选择「挂架」后，可用右下角「机构剖视」打开或还原面板。灯语与背部走线为仿真示意。',
    '泊位与热床结构':
        '每个泊位有橙色挂钩、成对的磁吸面和黑色堵嘴硅胶。人工装入时定位框略倾斜对准挂钩，磁吸贴合后喷嘴抵住硅胶。自动换头沿用滑车直进直出示意。热床由左、右、后三个滑块支撑。工具头顶上的分节拖链通向后盖，与九路打印头管线分开。',
    '标配与扩展':
        '标配硬化钢 0.4 mm、纹理 PEI 弹性钢板。8 号为 2.85 mm 柔性耗材直通头，顶部直进，支撑料管固定在侧槽。切换九色配置需要将其换装为 1.75 mm。平面加工与俯视相机为选配。',
    '换头联锁演练':
        '「诊断」可模拟旧头未到位、目标头身份不符、锁销行程异常或温度信号丢失。演练从当前执行记录继续，在下一次换头时暂停。红灯标记对应泊位。核对状态，恢复模拟信号，再点「复检并继续」。温度信号有效只表示读数可用，目标温度由程序另行控制。重新载入会清空演练记录。',
    '校准与首层':'「诊断」可分别设定九头偏移和床面起伏。点「模拟装配偏差」后，对照九头校准、自动调平前后的首层间隙。应用会重新预检并清空本次执行进度。XY 偏移影响沉积路径，Z 只用于估算首层间隙。更换喷嘴或直通配置需重新校准，修改床温需重新调平。',
    '本机续打':'正常启动后，执行时约每 3 秒保存一次最近任务。暂停或联锁时也会保存。通过「保存 → 恢复上次执行」载入，核对机位、前门和余料，处理故障后按播放。普通工程重开只显示预览。续打不估算断电期间降温、工件脱落或电机失步。',
    '成型分析':'诊断页可查看沉积后 5 秒估计温度、翘曲倾向、空移拉丝指数。点指标选择着色，点准星定位峰值。材料与喷温参考区间在供料页。相对指数用于比较，不代表概率或变形尺寸。模型采用局部换热近似，未做材料实测标定。',
    'STL / 3MF 切片与多件排盘':'支持直接打开或拖拽导入 STL 与原生 3MF（含多部件色号与表面涂色 paint_color 自动映射至 H3C 九头），顶部「排盘」可追加多件模型、指派头号并自动排布。工艺参数支持 1–4 层外壁、直线/网格/三角形/陀螺仪填充、桥接自动提风降速、独立支撑头、全局含模型面支撑、多色擦料塔以及缩放/旋转/镜像；保存菜单支持一键导出 MP4 打印动画。',
    '本机仿真范围':
        '拖动时间轴检查实际解析到的挤出段，切换视角检查运动机构。从起点连续播放才记录执行进度。拖动、查看成品、重开工程只看预览，可在「诊断」返回执行位置。温度按分段升降速率估算，连续运动按路径方向和加速度规划速度。无实机接口，未对固件、结构、公差和热物性做实测标定。',
    '资料来源':
        'https://wiki.bambulab.com/zh/h3c/maintenance/replace-swaptek-rack\nhttps://wiki.bambulab.com/zh/h3c/maintenance/replace-ams3\nhttps://wiki.bambulab.com/zh/h3c/manual/unboxing-h3c-ams-combo\nhttps://wiki.bambulab.com/zh/h3c/maintenance/replace-printtool\nhttps://bambulab.cn/zh-cn/h3c#overview\nhttps://bambulab.cn/zh-cn/h3c#diveIn\nhttps://bambulab.cn/zh-cn/h3c/showcase\nhttps://bambulab.cn/zh-cn/h3c/specs\nhttps://bambulab.cn/zh-cn/h3c/faq\nhttps://cnckitchen.com/blog/bambu-lab-h3c-review\nhttps://www.igo3d.com/en/bambu-lab-h3c-toollock-assembly-en',
  },
  '深入了解': {
    '01   换头与预热':
        '演示用时 6 秒，含往返定位各 1.3 秒及中间机械切换 3.4 秒。实际随材料、阶段和切片而变。独立 M104 Tn 允许提前加热，M109 等待目标。0.038 g 是实验室低损耗示例，未计入消耗。凸轮由独立永磁同步电机驱动，适配两类线径。',
    '多口径与叠色':
        '官方混合口径功能要求相应热端及 Bambu Studio ≥ 2.9.1.70。CMYKW 需要调色盘系列耗材。仿真按头显示独立颜色，以 G-code 中 Z 和 E 为准，不求解光学混色。',
    '02   AMS 3H':
        '双排九槽，密封防湿，官方耗材自动识别与装载。双槽 85 °C 为内置传感器读值，只有满足热稳定性条件的材料适合边烘边打。1 号头可并联至多 4 台前代 AMS，最多 24 色，不支持 AMS lite。此处模拟内置九路。',
    '03   运动与冷却':
        '工具头与 X 组件较 H2D 减重 40%。视觉编码板选配，厂家标称校准后运动偏差可控制在 50 μm 内。贯穿气流包括部件风、双侧辅助风、腔体散热和挂架散热。主动双区腔温控制。这里只跟踪风扇指令及等效腔温。',
    '04   校准与监测':
        '官方校准包含工具位置、喷嘴偏移及热床调平。三路视觉用于首层前检查和异常识别，涉及炒面、通道及喷嘴堵塞。俯视增强监测按官网为规划项。HMS 提供诊断和 MiniWiki。仿真采用规则预检及手动故障演练，不运行厂家 AI。',
    '05   配件与平面加工':
        '工作站 L 提供收纳和维护高度。选配 E1 有预滤、高效滤层、40 mm 活性炭及 PM2.5 监测，厂家描述覆盖 0.3 μm 微塑料与 VOC。刀切、绘画、压印、冷烫金为平面工艺扩展，本程序只计算 FDM。',
  },
  '展示': {
    '多材料案例导读': '以下是官方展示的工艺要点。模拟器的「样件库」提供 12 个参数化样件和 12 个 Blender 网格样件。Blender 分类从 STL 实时切片，可调整填充、回抽与支撑。',
    '叠色花瓣相框  /  Zoe': '木质 PLA 框体、CMYKW 叠色图案和 PVA 水溶支撑组合，涉及九头。',
    '脊线束绳包  /  riccky.svg': '75A 柔性包身和 90A 耐磨包底分区。',
    'X 弹力莓运动鞋  /  Cloudberry': '柔性鞋面与高回弹中底在同一任务里成型。',
    '铰链灯  /  Wuguigui': '刚性外层夹 TPU 75A，精细齿轮使用 0.2 mm 口径。',
    '创客腕表  /  MakerWorld': '细口径表盘、增强材料表壳与柔性表带。机芯另装。',
    '霜脊仿生机械龙  /  Yikisue': 'PLA、90A 与 75A 对应骨架、球关节与韧带。',
    '机甲锤头鲨  /  Kiva': '减速传动件配合外部电机，实现头尾摆动。',
  },
  '技术参数': {
    '机身  /  mm':
        '主机 493 × 571 × 587，包装 600 × 630 × 700、36.8 kg。供料器 480 × 562 × 460、净重 9 kg，包装 550 × 615 × 500、11.9 kg。组合及预留见常见问题。',
    '工具头':
        '硬化钢挤出齿轮及喷嘴，硬度 HRC 55+。无刷伺服电机与行星减速。头上内置切刀。热端上限 350 °C。口径 0.2 / 0.4 / 0.6 / 0.8 mm。线径 1.75 mm 或直通 2.85 mm。',
    '运动与流量':
        '最大 1400 mm/s，25000 mm/s²。40 mm³/s 来自 250 mm 圆形单外墙、拓竹 ABS、280 °C。模拟以此作为统一上限。TPU 75A 三倍流量是对比前代 1.75 mm 线材的特定测试。',
    '平台与温控':
        '120 °C 热床，可选纹理 PEI、增稳低温或工程板。主动控腔最高 65 °C。H11 HEPA 与椰壳活性炭处理颗粒和 VOC。部件、热端、主板、腔体加热循环、辅助部件及外排风扇采用闭环控制。',
    '常规及支撑材料':
        'PLA、PETG、PCTG、TPU、EVA、PE、PP、PHA、PVA、BVOH、支撑专用耗材。PLA / PETG 有碳纤或玻纤增强选项。',
    '工程及增强材料': 'ABS、ASA、HIPS、PA、PAHT、PC、PET、PPA、PPS，含相应碳纤、玻纤增强材料。支持干燥。',
    '传感与恢复':
        '实况与工具头摄像头各 1920 × 1080。选配俯视 3264 × 2448。开门、缺料、裹头、用量与余料监测，断电续打。初始重量可由官方耗材 RFID 或手动提供，第三方需手填。',
    '供电与环境':
        '高压版 200–240 VAC，220 V 时峰值 2250 W。低压版 100–120 VAC，110 V 时峰值 1850 W。50/60 Hz。低功率模式 1050 W，加热变慢。25 °C 下 PLA 约 240 W、PC 约 540 W。Wi-Fi 离线待机 11.7–12.2 W，联网 12.2–12.7 W。环境 10–30 °C。峰值加热常见 3–5 分钟。',
    '电子与软件':
        '5 英寸触控屏 854 × 480。64 GB eMMC，可接 U 盘。运动控制 Cortex-M4 与 M7 各一颗，应用处理器四核及独立 NPU。触屏、手机、电脑操作。支持 Bambu Studio 和输出标准 G-code 的第三方切片器，智能功能可能受限。',
    '网络':
        'Wi-Fi 6，IEEE 802.11 a/b/g/n/ac/ax。不支持以太网、物理开关、可拆网卡或 802.1X。FCC / CE 为 2412–2472 MHz，SRRC 为 2400–2483.5 MHz。5 GHz 为 5150–5850 MHz。EIRP 上界（dBm，均不含上界）2.4 GHz FCC 23，CE / SRRC / MIC 20。5 GHz Band 1/2 四地 23，Band 3 CE 30、FCC 24，Band 4 FCC / SRRC 23、CE 14。',
    'AMS 3H  /  容量与电气':
        '9 卷，PC/ABS 壳，料盘直径 197–202 mm，宽 50–68 mm。双烘干槽，最高 85 °C，主动排湿、密封、温湿度监测。支持 RFID。交流 200–240 V 或 100–120 V，50/60 Hz，峰值 200 W、稳态 70 W。',
    'AMS 3H  /  进料':
        '常规口支持 PLA、PETG、PCTG、AMS TPU、EVA、PE、PP、PHA、PVA、BVOH、支撑料、ABS、ASA、HIPS、PC、PA、PET、PPS。增强料包括 PLA、PETG、PA、PET、PC、ABS、ASA、PPS。直通口用于 TPU。外挂支持常规口材料及 TPU、PAHT、PPA，增强类另列 PPA，2.85 mm 仅限直通。',
  },
  '常见问题': {
    '01   组合尺寸与打印范围':
        '整机 493 × 571 × 1016 mm，含 AMS 3H 共 36.28 kg。打印包络 330 × 320 × 325 mm，主机和供料器有安装重叠。',
    '02   安装空间':
        '建议至少 593 × 1056 × 1306 mm。前 385 mm 供开门，左右各 50 mm 供拆板，后 100 mm 供走线和排气，顶部 290 mm 供开盖。',
    '03   搭配工作站 L': '预留 593 × 1056 × 1900 mm。',
    '04   哪些需要选配': '常规九色需更换 8 号头。平面加工需要升级套件；刀切或画笔另配对应头和垫板，可配俯视相机。',
    '05   闪切结构': '独立温控及供电、主动夹持、升降耦合。预热可与前一个打印头的工作重叠。',
    '06   喷嘴硬度': '各口径均为 HRC 55+ 硬化钢，面向含纤维或夜光颗粒的磨蚀环境。',
    '07   两种线径能否互换':
        '基座、热端入口、刀片与刀柄角度不同。1.75 mm 从顶部插管，有释放按钮。2.85 mm 侧槽管用于支撑线缆，顶部直接送丝，不拆管。',
    '08   出厂直通头位置': '第 8 位，对应 T7。仿真中可在工艺设置切换 1.75 mm 九色配置。',
    '09   直通材料': '2.85 mm 头限柔性线材，官网列出 TPU 75A 与 Generic TPU 两项 2.85 mm 预设。',
    '10   后续材料': '更多 2.85 mm 柔性耗材处于研发阶段。未发布的预设未计入仿真。',
  },
};

Future<void> handbook(BuildContext context, {GlobalKey? boundaryKey}) =>
    showDialog(
      context: context,
      barrierColor: const Color(0xaa07090d),
      builder: (context) {
        final dialog = Dialog(
          backgroundColor: const Color(0xff191d23),
    surfaceTintColor: Colors.transparent,
    elevation: 24,
    shadowColor: Colors.black.withValues(alpha: 0.72),
    insetPadding: const EdgeInsets.symmetric(horizontal: 28, vertical: 22),
    clipBehavior: Clip.antiAlias,
    shape: RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(14),
      side: const BorderSide(color: Color(0xff343c48)),
    ),
    child: SizedBox(
      width: 820,
      height: 670,
      child: DefaultTabController(
        length: sections.length,
        child: Column(
          children: [
            Container(
              padding: const EdgeInsets.fromLTRB(18, 13, 12, 13),
              decoration: const BoxDecoration(
                color: Color(0xff14181e),
                border: Border(bottom: BorderSide(color: Color(0xff303640))),
              ),
              child: Row(
                children: [
                  Container(
                    width: 30,
                    height: 30,
                    decoration: BoxDecoration(
                      color: const Color(0xff57e3b1).withValues(alpha: 0.12),
                      borderRadius: BorderRadius.circular(8),
                      border: Border.all(
                        color: const Color(0xff57e3b1).withValues(alpha: 0.28),
                      ),
                    ),
                    child: const Icon(
                      Icons.menu_book_outlined,
                      color: Color(0xff57e3b1),
                      size: 17,
                    ),
                  ),
                  const SizedBox(width: 11),
                  const Text(
                    'H3C    /    设备手册',
                    style: TextStyle(
                      color: Color(0xfff0f3f6),
                      fontSize: 16,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                  const Spacer(),
                  Tooltip(
                    message: '关闭',
                    child: IconButton(
                      onPressed: () => Navigator.pop(context),
                      style: IconButton.styleFrom(
                        foregroundColor: const Color(0xffa0adbb),
                        shape: RoundedRectangleBorder(
                          borderRadius: BorderRadius.circular(6),
                        ),
                      ),
                      icon: const Icon(Icons.close, size: 18),
                    ),
                  ),
                ],
              ),
            ),
            Container(
              color: const Color(0xff14181e),
              child: TabBar(
                labelColor: const Color(0xff57e3b1),
                unselectedLabelColor: const Color(0xffa0adbb),
                indicatorColor: const Color(0xff57e3b1),
                indicatorWeight: 2,
                dividerColor: const Color(0xff303640),
                labelStyle: const TextStyle(
                  fontSize: 13,
                  fontWeight: FontWeight.w600,
                ),
                unselectedLabelStyle: const TextStyle(
                  fontSize: 13,
                  fontWeight: FontWeight.w400,
                ),
                tabs: sections.keys.map((k) => Tab(text: k)).toList(),
              ),
            ),
            Expanded(
              child: TabBarView(
                children: sections.values
                    .map(
                      (s) => ListView.separated(
                        padding: const EdgeInsets.all(20),
                        itemCount: s.length,
                        separatorBuilder: (_, _) => const SizedBox(height: 12),
                        itemBuilder: (_, index) {
                          final e = s.entries.elementAt(index);
                          return Container(
                            padding: const EdgeInsets.fromLTRB(16, 13, 16, 14),
                            decoration: BoxDecoration(
                              color: const Color(0xff14181e),
                              borderRadius: BorderRadius.circular(10),
                              border: Border.all(
                                color: const Color(0xff2c333e),
                              ),
                            ),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Row(
                                  children: [
                                    Container(
                                      width: 3,
                                      height: 14,
                                      decoration: BoxDecoration(
                                        color: const Color(0xff57e3b1),
                                        borderRadius: BorderRadius.circular(2),
                                      ),
                                    ),
                                    const SizedBox(width: 8),
                                    Expanded(
                                      child: Text(
                                        e.key,
                                        style: const TextStyle(
                                          color: Color(0xff78dfc1),
                                          fontWeight: FontWeight.w600,
                                          fontSize: 14,
                                        ),
                                      ),
                                    ),
                                  ],
                                ),
                                const SizedBox(height: 8),
                                SelectableText(
                                  e.value,
                                  style: const TextStyle(
                                    color: Color(0xffd5dde6),
                                    fontSize: 13,
                                    height: 1.65,
                                  ),
                                ),
                              ],
                            ),
                          );
                        },
                      ),
                    )
                    .toList(),
              ),
            ),
          ],
        ),
      ),
    ),
  );
        return boundaryKey == null
            ? dialog
            : RepaintBoundary(key: boundaryKey, child: dialog);
      },
    );
