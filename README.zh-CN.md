<div align="center">
  <img src="apps/desktop/src-tauri/icons/icon.png" alt="DualWave Logo" width="108" height="108" />
  <h1>DualWave</h1>
  <p><strong>全平台多设备音频中枢 · 1:1 FxSound 跨平台无损 DSP 引擎</strong></p>
  <p>打破「电脑 + 手机」限制——支持 <strong>手机 ↔ 手机、平板 ↔ 手机、电脑 ↔ 电脑、1 电脑 + 多移动端（最多 6 台同房）</strong> 自由互连，无感自动中枢移交、未连接清爽待机、全链路无损低延迟加密直连。</p>

  <p>
    <a href="README.md">English</a> &nbsp;|&nbsp; <strong>简体中文</strong>
  </p>

  <p>
    <a href="https://github.com/2039108952x-lab/DualWave/releases/tag/v2.0.0">
      <img src="https://img.shields.io/badge/Release-v2.0.0%20全平台多设备-e63462?style=for-the-badge" alt="Release v2.0.0" />
    </a>
    <a href="https://github.com/2039108952x-lab/DualWave/releases">
      <img src="https://img.shields.io/github/downloads/2039108952x-lab/DualWave/total?style=for-the-badge&color=00b8e6" alt="Downloads" />
    </a>
    <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20%7C%20Android%2010%2B-22c55e?style=for-the-badge" alt="Platforms" />
    <img src="https://img.shields.io/badge/Audio-48kHz%2016--bit%20%2F%2024--bit%20Lossless-f59e0b?style=for-the-badge" alt="Lossless Audio" />
    <img src="https://img.shields.io/badge/License-AGPL--3.0--or--later-6366f1?style=for-the-badge" alt="AGPL-3.0" />
  </p>

  <br />
  <img src="docs/assets/dualwave-demo.gif" alt="DualWave 实机演示动图" width="840" />
</div>

---

## ⚡ 立即下载（开箱即用 · v2.0.0 全平台多设备版）

前往 [**GitHub Releases · v2.0.0**](https://github.com/2039108952x-lab/DualWave/releases/tag/v2.0.0) 直接下载已编译好的完整安装包，**零第三方软件依赖、无需任何手动设置**（`v2.0.0` 重磅升级：支持手机↔手机、电脑↔电脑、1 电脑+多手机/平板最多 6 台同房星型混音、无感自动切换中枢、扫非中枢自动引导跳转、15 秒中枢离线重连与一键接管，以及「连上再展开」渐进显露界面）：

| 平台 | 直接下载文件 | 使用方式 | 系统要求 |
| :--- | :--- | :--- | :--- |
| **Windows 单文件版（推荐）** | [**DualWave-v2.0.0-Windows-x64.exe**](https://github.com/2039108952x-lab/DualWave/releases/download/v2.0.0/DualWave-v2.0.0-Windows-x64.exe) | **免解压、下载直接双击运行**（零外置 DLL，内置微软签名 `WebView2Loader` 与 WHQL「DualWave 虚拟扬声器」，首次自动安装并锁定） | Windows 10 / 11 (64-bit) |
| **Windows 压缩包版** | [**DualWave-v2.0.0-Windows-x64.zip**](https://github.com/2039108952x-lab/DualWave/releases/download/v2.0.0/DualWave-v2.0.0-Windows-x64.zip) | 体积更小的便携压缩包（内含单文件 `dualwave-desktop.exe`、`LICENSE` 与 `使用说明.txt`） | Windows 10 / 11 (64-bit) |
| **Android 手机 / 平板端** | [**DualWave-v2.0.0-Android.apk**](https://github.com/2039108952x-lab/DualWave/releases/download/v2.0.0/DualWave-v2.0.0-Android.apk) | 传到手机或平板直接安装（内置 `arm64-v8a` + `armeabi-v7a` 双架构与 16KB 页对齐；内置离线二维码生成与扫码） | Android 10+ (API 29+) |
| **校验文件** | [**SHA256SUMS.txt**](https://github.com/2039108952x-lab/DualWave/releases/download/v2.0.0/SHA256SUMS.txt) | 核对 EXE / ZIP / APK 完整性 | 全平台 |

> **升级提示（协议 v2）**：`v2.0.0` 采用全新星型多设备协议（`PROTOCOL_VERSION = 2`），请将参与互连的所有电脑、手机和平板同步升级至 `v2.0.0`。

> **⚠️ 重要提醒**：如果你的耳机自带硬件双连接（蓝牙一拖二 / 2.4G+蓝牙同时连电脑和手机），请先**关闭耳机自带双连接并只连接一台设备**（连电脑或连手机均可），双设备切换与同时发声全部交由 DualWave 统一接管（首次打开软件也会有一次性提醒弹窗）。
>
> **Windows SmartScreen 提示说明**：由于个人开源项目未购买商业 EV 签名证书，首次运行若弹出「Windows 已保护你的电脑」，点击 **更多信息 → 仍要运行** 即可，也可直接从下方源码自行编译。

---

## 🖼️ 界面预览

<table>
  <tr>
    <td align="center" width="68%">
      <img src="docs/assets/desktop-ui.png" alt="DualWave Windows 桌面端 Pro 界面" width="100%" />
      <br /><sub><strong>Windows 桌面端 Pro 调音室</strong> — 双模切换、实时混音与智能闪避、FxSound 5 项音效与 10 段参量 EQ</sub>
    </td>
    <td align="center" width="32%">
      <img src="docs/assets/android-ui.png" alt="DualWave Android 手机端界面" width="76%" />
      <br /><sub><strong>Android 手机 / 平板端</strong> — USB/Wi-Fi 5ms 低延迟传输、三档无损切换与平板自适应双栏</sub>
    </td>
  </tr>
</table>

---

## 🚀 3 步快速上手

1. **启动任意设备（未连清爽待机）**：Windows 下载单文件 `DualWave-v2.0.0-Windows-x64.exe` 直接双击运行（首次 1 秒自动新增并锁定内置 WHQL「DualWave 虚拟扬声器」）；未连接其他设备前仅展示清爽的连接引导与本地 DSP 调音室，零干扰。
2. **对称互连（手机↔手机 / 电脑↔电脑 / 电脑+多移动端）**：在任意一台设备上点击 **「展示本机码」**（移动端同样内置离线二维码生成），另一台设备扫码、输入 6 位配对码或粘贴链接即可加密连入（支持最多 **6 台**设备同房，USB 有线与 5GHz Wi-Fi 可混连；扫描房间内任意非中枢设备也会自动无感跳转至当前中枢）。
3. **连上即展开多设备控制 & 无感中枢切换**：
   - 连入后自动展开多设备调度与动态 `N` 通道混音器，全房间参数由当前中枢权威同步、任意端调节实时生效。
   - 点击 **「耳机所在设备」** 中的任意在线设备即可切换耳机中枢（2 台设备 `0ms` 原地无损切换；3–6 台设备 ~120ms 自动星型迁移，全程免重扫二维码）。
   - 若中枢设备意外离线，其余成员自动进入 15 秒退避重连，并支持一键 **「改由本机接管中枢」** 继续收听。

---

## ✨ 核心特性一览

### 1. 双向可切换中枢 + 双模音频仲裁
- **中枢角色自由互换**：耳机连 PC 则 PC 做混音中枢，耳机连手机/平板则移动端做混音中枢（移动端还支持**插拔耳机自动切换中枢角色**）。
- **模式一：谁发声切谁（独占切换）**：
  - 默认「后发声抢占 + `350 ms` 短提示音防抖 + 释放冷却 + 可选切走时自动暂停原设备」；
  - 支持自由切换「先占先得（类 Sony / Bose 逻辑）」或「指定主设备优先」。
- **模式二：双设备同时发声（实时混音）**：
  - PC 与移动端独立音量推子（`0%–150%`）、独立静音与 25fps 实时电平条；
  - 内置平滑 **智能闪避（Auto-Ducking）**：手机来消息/语音/短视频时自动柔和压低 PC 音量至设定比例（如 `30%`），结束发声后丝滑回升。

### 2. 全链路无损低延迟音频引擎（彻底告别爆音与压缩音质）
- **三档 MTU 安全无损传输（全部 `< 1200 B` 防 Wi-Fi IP 分片丢包）**：

| 档位 | 编码格式 | 分包步长 | 单包大小 | 适用场景 |
| :--- | :--- | :--- | :--- | :--- |
| **电竞 5ms · 16-bit 无损** | 48 kHz 立体声 16-bit PCM | `5 ms`（240 帧） | `1006 B` | FPS/音游极低延迟、USB 有线直连 |
| **均衡 5ms · 无损抗抖动（默认）** | 48 kHz 立体声 16-bit PCM | `5 ms`（240 帧） | `1006 B` | 日常 5GHz Wi-Fi 兼顾无损与稳态抗抖动 |
| **母带 4ms · 24-bit 无损** | 48 kHz 立体声 24-bit PCM | `4 ms`（192 帧） | `1198 B` | Hi-Fi 音乐监听，实测编解码 SNR > 130 dB |

- **硬件时钟事件驱动渲染**：Windows 端采用 `AUDCLNT_STREAMFLAGS_EVENTCALLBACK` + `timeBeginPeriod(1)` 硬件节拍精准喂流、4 点 Catmull-Rom 立方插值重采样、连续样本级 `sample_fifo` 无缝混音与 Hann 窗镜像淡入淡出丢包补偿（PLC）；Android 端采用 **Google Oboe (AAudio)** 低延迟输出 + 5ms 采集对齐。
- **端到端加密传输**：局域网 UDP 音频与 TCP 控制面均采用 **`X25519` 密钥交换 + `Ed25519` 身份签名 + `ChaCha20-Poly1305` AEAD 加密**，音频流与心跳流独立序号计数，恢复播放零伪丢包卡顿。

### 3. 1:1 FxSound 级内置跨平台 DSP 引擎
- 共享 Rust 核心 `crates/dsp-engine` 完整实现：
  - **5 / 10 / 15 / 20 / 31 段参量均衡器（EQ）** + 任意频点自定义（`20–20000 Hz`）+ 滤波器锐度 **Filter Q**；
  - **5 项核心音效**：清晰度（Clarity）、环境空间（Ambience）、环绕声场（Surround）、动态增强（Dynamic Boost）、低音增强（Bass Boost）；
  - **进阶母带控制**：主增益（Master Gain）、声道平衡（Balance）、自适应音量均衡（Volume Leveling）、10 段实时频谱可视化；
  - **`.fac` v9 预设完整读写** + 一键导入已安装的 FxSound 预设 + **按耳机型号自动记忆绑定专属预设**；
  - 关闭 DSP 电源支持 **0 延迟纯真 Bypass**，首次启动默认纯净平直 `Default` 预设无额外染色。
- 与官方 [fxsound-app](https://github.com/fxsound2/fxsound-app) JS 引擎完成 **24 场景逐样本黄金比对**，实测最大绝对误差 **`max|err| = 0.000e+0`**。

### 4. 桌面端 & 移动端交互与系统深度集成
- **Windows 桌面端**：
  - **零延迟精密滑块 & 全参数键盘直输**：自定义指针捕获水平/垂直推子（按住 `Shift` 精细微调、滚轮步进、双击复位），所有数值徽章与 EQ 频率框均支持点击键盘直输；
  - **Lite 紧凑条 / Pro 调音室双视图**、**开机自启（HKCU 无需管理员权限）**、关闭按钮自定义（最小化到托盘 / 退出 + 记住选择）、**重启自动记忆模式/档位/音量/预设**；
  - **类 FxSound 虚拟扬声器自动锁定 + 一键新增**：打开软件自动将系统默认输出锁定到虚拟扬声器（支持 **DualWave 专属虚拟扬声器 / VB-Cable / 空闲 FxSound / Steam Streaming Speakers**），切换「耳机连电脑 ↔ 耳机连手机」全程不松锁——传手机时电脑物理扬声器 **0 dB 彻底静音**，电脑做中枢时全局生效 1:1 FxSound DSP，退出软件自动恢复原物理扬声器；同时内置 **「一键新增 DualWave 虚拟扬声器」**（微软 WHQL 正式签名，100% 兼容 Win11 安全启动）；
  - **全局快捷键（40ms 双向界面同步）**：
    - `Ctrl + Alt + M`：切换模式一（独占）⇄ 模式二（同时发声）
    - `Ctrl + Alt + E`：快速开关 FxSound 内置 DSP 音效
    - `Ctrl + Alt + S`：模式一下强制切换当前发声设备
- **Android 手机 & 平板端**：
  - **手机/平板全尺寸自适应 UI**：`< 600dp` 采用单手友好的底部导航栏，`>= 600dp` 平板自动展开左侧 `NavigationRail` + 双栏工作台；支持 10 段竖向触控 EQ 推子架与点击弹出数字键盘输入；
  - **后台保活套件**：`mediaPlayback | mediaProjection` 双类型前台服务（通知栏实时动态同步连接设备、传输方式与模式，支持通知栏一键切模式/断开）+ 下拉快捷设置磁贴（Quick Settings Tile）+ `WakeLock` + `WIFI_MODE_FULL_LOW_LATENCY` + `MulticastLock` + 活跃 `MediaSession` + 电池优化白名单与开机自启；
  - **权限分级**：标准模式基于官方 `MediaProjection` 开箱即用；进阶设置可选 **Shizuku 增强模式**（免每次弹窗 `REMOTE_SUBMIX` 5ms 高优采集）；
  - **双端统一外观系统**：默认「声学工作室」视觉 + 「极简柔雾 / 硬核控制台」三套风格可选，跟随系统/深色/浅色主题且 Android 状态栏/导航栏自动反色适配。

---

## 🏗️ 工程架构与目录说明

```text
DualWave/
├── crates/                     # 跨平台共享 Rust 核心（Windows & Android 共用同一套引擎）
│   ├── dsp-engine/             # 1:1 FxSound DSP 引擎、10 段频谱、.fac v9 读写、24 场景黄金测试
│   ├── protocol/               # 多设备加密帧（PCM16 / PCM24 / ADPCM）、X25519+Ed25519 握手与控制信令
│   ├── audio-mixer/            # 双模仲裁状态机、连续样本 FIFO、20ms 淡入淡出、交叉淡化 PLC、Auto-Ducking
│   ├── transport/              # 局域网广播发现、TCP 控制、UDP ChaCha20 加密音频、USB ADB 反向隧道
│   ├── win-audio/              # Windows 事件驱动 WASAPI 引擎、Catmull-Rom 重采样、双轨会话控音、热插拔
│   └── ffi-bridge/             # 零 GC C-ABI 跨端桥接（编译为 Android arm64-v8a / armeabi-v7a .so）
├── apps/
│   ├── desktop/                # Windows Tauri 2 桌面端（Rust 后端 + React 19 / TypeScript / Vite UI）
│   └── android/                # Android 原生应用（Kotlin + Jetpack Compose + C++ Oboe + CameraX + ZXing + Shizuku）
└── scripts/
    └── build-android-rust.ps1  # 一键交叉编译 Android 双 ABI Rust 原生库
```

---

## 🛠️ 从源码构建（开发者指南）

### 环境要求
- **Rust**：`1.85+`（Windows 桌面端需要 GNU 或 MSVC 工具链；Android 需额外安装 `aarch64-linux-android` 与 `armv7-linux-androideabi` target）
- **Node.js**：`20+`（构建桌面端 React UI）
- **JDK 17 / 21 + Android SDK (API 35) + NDK 27 + CMake 3.22.1**（构建 Android 端）

### 1. 运行 Rust 核心单元测试（17 项核心测试）
```powershell
cargo test --workspace --exclude dualwave-desktop
```

### 2. 编译 Windows 桌面端（Tauri 2 Release）
```powershell
npm.cmd --prefix apps/desktop/ui install
npm.cmd --prefix apps/desktop/ui run build
cargo build --release -p dualwave-desktop
# 输出位置：target/release/dualwave-desktop.exe（build.rs 自动复制同目录 WebView2Loader.dll）
.\target\release\dualwave-desktop.exe --status
```

### 3. 编译 Android 端（Rust `.so` + C++ Oboe + APK）
```powershell
# 第一步：交叉编译 arm64-v8a 与 armeabi-v7a 的 libdualwave_ffi.so 并放入 jniLibs
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build-android-rust.ps1

# 第二步：运行单元测试并打包 APK
.\apps\android\gradlew.bat -p apps\android testDebugUnitTest assembleDebug --no-daemon
# 输出位置：apps/android/app/build/outputs/apk/debug/app-debug.apk
```

---

## ❓ 常见问题（FAQ）

<details>
<summary><strong>1. 局域网连不上或扫码提示超时？</strong></summary>

- 请确认电脑和手机接入的是**同一个路由器局域网**（关闭路由器的「AP 隔离 / 访客网络隔离」）。
- 首次启动 Windows 桌面端时，若系统弹出 Windows Defender 防火墙提示，请勾选「专用网络」并允许 `dualwave-desktop.exe` 通过（默认端口 TCP `47881` / UDP `47882` & `47880`）。
- 也可插上 USB 数据线开启 USB 调试，改用零网络依赖的 **USB 有线隧道**。
</details>

<details>
<summary><strong>2. 电脑同时安装了原版 FxSound 会冲突吗？</strong></summary>

- 不会。DualWave 内置冲突检测：检测到原版 `FxSound.exe` 运行时自动切入**免驱会话控音模式**；退出原版 FxSound 后可在主界面一键勾选「优先虚拟声卡」完整接管全局音频管道。
</details>

<details>
<summary><strong>3. 手机锁屏或切后台后声音中断怎么处理？</strong></summary>

- 在手机端「设置 → 后台保活与唤醒」中一键开启 **忽略电池优化（白名单）** 并保持「低延迟保活锁（WakeLock + Wi-Fi 锁 + MediaSession）」开启；国产系统（OriginOS / MIUI / ColorOS / HarmonyOS）建议在系统多任务界面为 DualWave 加锁并设为「允许后台高耗电 / 自启动」。
</details>

<details>
<summary><strong>4. 二期规划（Roadmap）</strong></summary>

- 协议帧头已预留 `FLAG_UPLINK_MIC` 位，后续将支持**跨设备双向麦克风上行**（耳机连手机时给电脑当虚拟麦 / 耳机连电脑时给手机语音通话）以及多端群控能力。
</details>

---

## 📄 开源许可

本项目因 `crates/dsp-engine` 1:1 移植自官方 [fxsound-app](https://github.com/fxsound2/fxsound-app)，遵循 **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)** 开源协议，详见 [LICENSE](LICENSE)。
