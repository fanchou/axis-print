<div align="center">

# AXIS PRINT

**H3C 九头多色 3D 打印仿真引擎 · 离线切片 · 物理热力学预检 · 零回读 GPU 实时渲染**

[![CI / CD (macOS & Windows)](https://github.com/fanchou/axis-print/actions/workflows/ci.yml/badge.svg)](https://github.com/fanchou/axis-print/actions/workflows/ci.yml)
[![Platform](https://img.shields.io/badge/Platform-Windows%20x64%20%7C%20macOS%20Apple%20Silicon%20%26%20Intel-10b981)](#快速开始)
[![Engine](https://img.shields.io/badge/Core-Rust%20%2B%20wgpu%20%28DX12%20%2F%20Metal%29-f97316)](#架构与-10-性能优化)
[![UI](https://img.shields.io/badge/UI-Flutter%20Desktop%20%2B%20Dart%20FFI-38bdf8)](#架构与-10-性能优化)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

<br/>

<img src="docs/images/hero-console.png" alt="AXIS PRINT 主界面 - 腔内实时渲染与多头监控" width="96%"/>

</div>

---

## ✨ 为什么选择 AXIS PRINT？

**AXIS PRINT** 是一款完全离线、开源跨平台（Windows & macOS）的 **9 打印头（H3C / SwapTek）多色熔融沉积（FDM）3D 打印仿真与切片工作台**。

它把 **Rust 并行切片与运动学内核**、**wgpu 硬件实时渲染（Windows DX12/DXGI 与 macOS Metal/IOSurface 零回读直出）** 以及 **Flutter 深色工业桌面界面** 融为一体——无需联网、无需云端切片，拖拽一个 STL / 3MF / G-code 即可在毫秒级完成多色分头切片、九头机械换头全过程仿真、热力学成型分析与 4× MSAA 实时预览。

---

## 📸 实机渲染画廊

<table>
  <tr>
    <td width="50%">
      <img src="docs/images/machine-ams.png" alt="整机与 AMS 3H 供料仓视角"/>
      <p align="center"><b>整机与 AMS 3H 供料仓</b> — 玻璃前门、九色料盘与主动控温腔体</p>
    </td>
    <td width="50%">
      <img src="docs/images/swaptek-rack.png" alt="九头 SwapTek 自动换头挂架"/>
      <p align="center"><b>九头自动换头机构（SwapTek）</b> — 九阶段锁销、磁吸托座与灯态联锁</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/images/nozzle-closeup.png" alt="喷嘴近景与平滑层纹"/>
      <p align="center"><b>微距喷嘴近景</b> — 4× MSAA、真实挤出层纹、PCSS 软阴影与接触阴影</p>
    </td>
    <td width="50%">
      <img src="docs/images/vase-finished.png" alt="螺旋花器精细成品"/>
      <p align="center"><b>螺旋花器成品视图</b> — 平滑斜接法线与高光表面材质</p>
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center">
      <img src="docs/images/apple-multicolor.png" alt="三色苹果多头打印成品" width="62%"/>
      <p align="center"><b>三色多头成品（317,335 运动段 · 378 次自动换头）</b> — 支持标准 / 消光 PLA / 丝绸 PLA / PETG 外观对比</p>
    </td>
  </tr>
</table>

---

## 🚀 核心功能一览（v2.0）

| 模块 | 核心特性 |
| --- | --- |
| **原生多色 3MF 与 STL 切片** | 零第三方依赖原生解析 ASCII/二进制 STL 与 **3MF（ZIP/ZIP64、Production Extension `p:path`、Bambu/Orca/Prusa 表面涂色 `paint_color` / `mmu_segmentation`）**，自动映射 H3C 1–9 号头与对应色号。 |
| **高级工艺与支撑** | 支持 **1–4 层同心外壁**、**4 种填充图案（直线 / 网格 / 三角形 / 陀螺仪 Gyroid）**、**自适应层高**、**桥接自适应提风降速（`M106 S255` + 限速 `≤45 mm/s`）**、**热床 / 全局面支撑**、**1–9 号独立支撑专用头（PVA 等）** 与 **多色擦料塔（Prime Tower）**。 |
| **多模型自动排盘** | 支持窗口直接拖放文件、单盘追加多件模型、逐件指派打印头、**2D 货架装箱一键自动排盘**、XYZ 90° 旋转、缩放与 **X 轴镜像翻转**。 |
| **九头换头与联锁演练** | 完整还原抬升、归还、解锁、退出、挂架换位、接入、锁定、恢复与下降九阶段；内置 4 类换头故障联锁演练、开门暂停、断料监测、九头 XYZ 校准调平与本机断点续打。 |
| **物理预检与热力学分析** | 0.5 mm 空间网格碰撞/悬空/边界预检；逐段估算沉积 5 秒后峰温、翘曲倾向与空移拉丝指数，点击热力着色与准星直接定位风险 G-code 行。 |
| **实机导出与一键录屏** | 导出带标准工艺摘要头的仿真 `.gcode`、诊断 JSON、独立 `.aprint` 工程，以及通过内置 `wgpu` 离屏渲染直通 `ffmpeg` **一键导出 720p 打印过程 MP4 动画**（无 `ffmpeg` 时自动降级输出帧序列）。 |
| **24 款内置样件库** | 内置 12 款参数化精密样件（螺旋花器、三色苹果、离心叶轮、人字齿行星轮组、九色蜂巢等）+ 12 款 Blender 雕塑 STL，开箱即测。 |

---

## ⚡ 架构与 10×+ 性能优化

AXIS PRINT v2.0 对渲染、切片与 UI 管线进行了全栈底层重构，实测整体吞吐较早期架构提升 **10 倍以上**，容量扩展至 **100 万三角形 / 150 万行 / 200 万运动段**：

```text
Flutter Desktop UI (ValueNotifier 细粒度刷新 · 零整树重建)
       │  Dart FFI (独立 Worker Isolate · 零 Base64 内存直传)
       ▼
Rust Engine (DirectProgram 结构化直通 · rayon 多核并行切片/审校/热力分析)
       │  wgpu 24 (Reverse-Z · 4× MSAA · 2048 阴影贴图缓存 · 64B PathItem 缓存行对齐)
       ├── Windows ──► DX12 → D3D11On12 + ID3D12Fence → 持久 DXGI 共享纹理 (零回读 · 缩放无闪烁)
       └── macOS   ──► Metal → MTLBlitCommandEncoder → 双缓冲 IOSurface CVPixelBuffer (零回读)
```

- **全平台 GPU 零回读直出（Zero-Readback）**：
  - **Windows**：`wgpu` DX12 离屏目标经 `D3D11On12` + `ID3D12Fence` 精准同步拷贝至持久 `DXGI` 共享纹理，缩放/旋转/播放全程保持恒定高清晰度渲染目标与单一句柄，彻底消除 GPU→CPU 回读与 ANGLE 表面重建闪烁。
  - **macOS**：`wgpu` Metal 离屏 `MTLTexture` 经 `MTLBlitCommandEncoder` 直接硬件拷贝至双缓冲 `IOSurface` 后端 `CVPixelBuffer`，Apple Silicon 统一内存下实现真正零拷贝呈现。
- **结构化直通（`DirectProgram` Pass-Through）**：内置样件、STL 与 3MF 切片直接输出紧凑二进制运动指令给仿真器，跳过文本格式化与重复词法解析，并仅在用户导出 `.gcode` 时按需序列化。
- **全管线多核并行（`rayon`）**：分层切片、轮廓合并、64 字节缓存行对齐的 GPU `PathItem` 打包（带精确进位的 `f16` 压缩与 `0.42` 折痕平滑法线）、网格碰撞预检与热力评估全线并行化。
- **阴影贴图缓存与细粒度 UI 状态**：缩放/旋转镜头期间自动复用 `2048×2048` 阴影贴图（零重复绘制）；高频帧数据通过 `ValueNotifier` 局部刷新，不触发整棵 Widget 树重建。

> 每次 Push / PR 都会在 GitHub Actions 的 **macOS Apple Silicon (`macos-latest`)** 与 **Windows (`windows-latest`)** 上自动执行 `perf_check` 性能基准、59 项 Rust 测试、Flutter 测试与实机离屏渲染校验，实时报告直接输出至 Actions Job Summary。

---

## 🛠️ 快速开始

### 下载预编译版
前往本仓库的 **[Releases](https://github.com/fanchou/axis-print/releases)** 或最新 **[GitHub Actions Artifacts](https://github.com/fanchou/axis-print/actions/workflows/ci.yml)** 下载：
- **Windows x64**：解压 `AXIS-Print-v*-Windows-x64.zip`，直接双击 `axis_print.exe`。
- **macOS（Apple Silicon & Intel）**：打开 `AXIS-Print-v*-macOS-*.dmg`，将 `AXIS PRINT.app` 拖入「应用程序」即可（支持访达拖拽文件、`⌘O` / `⌘S` 与触控板双指捏合缩放）。

### 从源码构建

#### macOS（Apple Silicon / Intel）
前置依赖：Xcode 命令行工具、Rust 工具链、最新稳定版 Flutter（`stable`）。

```bash
chmod +x build-macos.sh package-macos.sh
./build-macos.sh                # 构建当前架构（Metal 零回读）
./build-macos.sh --universal    # 构建 arm64 + x86_64 通用二进制
./package-macos.sh --verify     # 生成 .zip / .dmg 并自动执行 7 视角实机核验
```

#### Windows x64
前置依赖：Visual Studio 桌面 C++ 工作负载、Windows SDK、Rust MSVC 工具链、最新稳定版 Flutter（`stable`）。

```powershell
./build.ps1
./package.ps1 -Verify
```

#### 运行全量测试与性能基准
```bash
# Rust 引擎 58 项单测与集成测试 + wgpu 离屏测试
cargo test --manifest-path native/Cargo.toml --locked --release
cargo test --manifest-path native/Cargo.toml --locked --release --test plate -- --ignored

# 跨平台性能与 Metal / DX12 零回读基准校验
cargo run --manifest-path native/Cargo.toml --locked --release --example perf_check

# Flutter 静态分析与 UI 单元测试
flutter analyze
flutter test --no-pub
```

---

## ⌨️ 常用操作

| 操作 | Windows | macOS |
| --- | --- | --- |
| 打开 STL / 3MF / G-code / `.aprint` | `Ctrl+O` 或直接拖入窗口 | `⌘O` 或访达拖入窗口 / 程序坞 |
| 保存当前工程 | `Ctrl+S` | `⌘S` |
| 镜头控制 | 左键环绕 · 右键/Shift+左键平移 · 滚轮缩放 · 双击复位 | 左键环绕 · 右键/Shift+左键平移 · 滚轮/双指捏合缩放 · 双击复位 |
| 时间轴步进 | `Space` 播放/暂停 · `←/→` 步进段 · `↑/↓` 切换层 · `Home/End` 首尾 | 同左 |

---

## ⚠️ 声明与开源协议

- 本项目为独立开源的离线教学与仿真研究工具，未包含任何厂商私有 CAD、固件或实机标定数据；请勿将仿真 G-code、预检结果或估算参数直接用于未经复核的实机生产或安全放行。
- 本项目基于 [MIT License](LICENSE) 开源，欢迎提交 Issue 与 Pull Request！
