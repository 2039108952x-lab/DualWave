<div align="center">
  <img src="apps/desktop/src-tauri/icons/icon.png" alt="DualWave Logo" width="108" height="108" />
  <h1>DualWave</h1>
  <p><strong>Turn Any Regular Headset Into a Virtual Dual-Mode PC + Phone Audio Hub</strong></p>
  <p>5ms Lossless LAN/USB Audio Streaming · Auto-Ducking Mixer · Built-in 1:1 FxSound 10-Band DSP · Offline QR Pairing</p>

  <p>
    <strong>English</strong> &nbsp;|&nbsp; <a href="README.zh-CN.md">简体中文</a>
  </p>

  <p>
    <a href="https://github.com/2039108952x-lab/DualWave/releases/latest">
      <img src="https://img.shields.io/badge/Release-v1.2.1-e63462?style=for-the-badge" alt="Release v1.2.1" />
    </a>
    <a href="https://github.com/2039108952x-lab/DualWave/releases">
      <img src="https://img.shields.io/github/downloads/2039108952x-lab/DualWave/total?style=for-the-badge&color=00b8e6" alt="Downloads" />
    </a>
    <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20%7C%20Android%2010%2B-22c55e?style=for-the-badge" alt="Platforms" />
    <img src="https://img.shields.io/badge/Audio-48kHz%2016--bit%20%2F%2024--bit%20PCM-f59e0b?style=for-the-badge" alt="Lossless Audio" />
    <img src="https://img.shields.io/badge/License-AGPL--3.0-6366f1?style=for-the-badge" alt="AGPL-3.0" />
  </p>

  <br />
  <img src="docs/assets/dualwave-demo.gif" alt="DualWave Demo — Dual-Mode Switch, Auto-Ducking & 1:1 FxSound 10-Band EQ" width="840" />
</div>

---

## 🎯 Why DualWave?

Tired of taking off your PC gaming headset every time your phone rings or a voice message comes in — or paying **\$150–\$300** for a dual-wireless headset?

**DualWave** turns **any single-mode headset** (wired 3.5mm, USB, 2.4G dongle, or standard Bluetooth) into a seamless **bidirectional Windows + Android dual-mode audio hub** — completely free, local-network private, and open-source.

| Feature | DualWave (Free & Open-Source) | Typical Dual-Wireless Headset | AudioRelay / SoundWire |
| :--- | :--- | :--- | :--- |
| **Works with any existing headset** | ✅ Wired / USB / 2.4G / Bluetooth | ❌ Must buy new \$150+ hardware | ✅ |
| **Bidirectional Hub (PC ↔ Phone)** | ✅ Switch hub role in 1 click | Hardware-fixed | Mostly one-way |
| **Auto-Switch + Simultaneous Mix** | ✅ Both modes + 350ms anti-barge-in | Basic mix or call-only | ❌ Manual only |
| **Smart Auto-Ducking** | ✅ Smoothly ducks PC game audio | ❌ Usually absent | ❌ |
| **Built-in 1:1 FxSound DSP & EQ** | ✅ 5–31 band parametric EQ + 5 FX | ❌ Separate app needed | ❌ |
| **Lossless 48kHz 24-bit PCM** | ✅ 4–5ms frames + E2E encrypted | Bluetooth SBC/AAC lossy | Paid Pro / lossy |
| **Auto-Locked Virtual Speaker** | ✅ Built-in WHQL driver, zero setup (`v1.2.0+`) | N/A | Manual setup |
| **Live Dual-Device State Sync** | ✅ PC baseline on connect + live 2-way sync (`v1.2.1`) | Hardware-fixed | ❌ Manual |

---

## ⚡ Quick Download (Pre-Built · v1.2.1)

Grab the ready-to-run binaries from [**GitHub Releases · v1.2.1**](https://github.com/2039108952x-lab/DualWave/releases/tag/v1.2.1) — **zero third-party driver downloads, zero Steam dependency, no build tools required**:

| Platform | Direct Download | How to Run | Requirement |
| :--- | :--- | :--- | :--- |
| **Windows (Single EXE · Recommended)** | [**DualWave-v1.2.1-Windows-x64.exe**](https://github.com/2039108952x-lab/DualWave/releases/download/v1.2.1/DualWave-v1.2.1-Windows-x64.exe) | **Download & double-click directly** — true standalone single `.exe` (no unzip, zero external DLLs; embeds official `WebView2Loader` & WHQL virtual speaker) | Windows 10 / 11 (64-bit) |
| **Windows (Portable ZIP)** | [**DualWave-v1.2.1-Windows-x64.zip**](https://github.com/2039108952x-lab/DualWave/releases/download/v1.2.1/DualWave-v1.2.1-Windows-x64.zip) | Smaller compressed archive containing `dualwave-desktop.exe`, `LICENSE`, and usage guide | Windows 10 / 11 (64-bit) |
| **Android Phone & Tablet** | [**DualWave-v1.2.1-Android.apk**](https://github.com/2039108952x-lab/DualWave/releases/download/v1.2.1/DualWave-v1.2.1-Android.apk) | Install directly (`arm64-v8a` + `armeabi-v7a`, 16KB page aligned) | Android 10+ (API 29+) |
| **Checksums** | [**SHA256SUMS.txt**](https://github.com/2039108952x-lab/DualWave/releases/download/v1.2.1/SHA256SUMS.txt) | Verify EXE, ZIP & APK integrity | All |

> **⚠️ Important Tip for Multipoint Headsets**: If your headset already has hardware dual-connection (Bluetooth multipoint or 2.4G + BT), **disable hardware multipoint and connect your headset to ONLY ONE device** (either PC or phone). Let DualWave handle all switching and mixing cleanly (the app also shows a one-time reminder on first launch).
>
> **Windows SmartScreen Note**: Since DualWave is an independent open-source project without a paid EV code-signing certificate, Windows may show *"Windows protected your PC"* on first launch — click **More info → Run anyway**, or build from source in 2 commands below.

---

## 🚀 3-Step Quick Start

1. **Launch Desktop App (Zero-Config)**: Extract `DualWave-v1.2.1-Windows-x64.zip` and run `dualwave-desktop.exe`. On first launch, approve the single UAC prompt — DualWave automatically creates its built-in Microsoft WHQL-signed **`DualWave 虚拟扬声器`** in ~1 second (zero reboot, zero Steam/VB-Cable dependency) and locks Windows output to it automatically (auto-restoring your real speakers on exit). Click **Pair / USB** to show the QR code.
2. **Instant Offline QR Pairing**: Open `DualWave` on Android, tap the top **Scan QR** icon (100% offline CameraX + ZXing, zero Google Play Services required) to complete an encrypted `X25519 + Ed25519` handshake automatically.
3. **Enjoy Dual-Mode Audio**:
   - **Headset on PC (Default — PC Hub)**: Tap **Start Sending Phone Audio** on Android to stream mobile calls, music, or games to your PC headset with live mixing or auto-switch.
   - **Headset on Phone (Mobile Hub)**: Switch hub role in one click from either device to stream full Windows system audio losslessly to your phone headset — **while muting your PC speakers cleanly to 0 dB**.
   - **Ultra-Stable USB Tunnel**: Plug in a USB cable with USB Debugging enabled and toggle **ADB Reverse USB Tunnel** in Desktop **Pair / USB** to bypass Wi-Fi jitter entirely.

---

## 🖼️ Interface Gallery

<table>
  <tr>
    <td align="center" width="68%">
      <img src="docs/assets/desktop-ui.png" alt="DualWave Desktop Pro UI" width="100%" />
      <br /><sub><strong>Windows 11 Desktop Pro</strong> — Dual-Mode Switch, Live Mixer, Auto-Ducking, 5 FxSound Effects & 10-Band Parametric EQ</sub>
    </td>
    <td align="center" width="32%">
      <img src="docs/assets/android-ui.png" alt="DualWave Android Phone UI" width="76%" />
      <br /><sub><strong>Android Companion</strong> — USB/Wi-Fi 5ms Hub, Latency Tiers & Adaptive Tablet Dual-Pane</sub>
    </td>
  </tr>
</table>

---

## ✨ Core Features

### 1. Bidirectional Hub & Dual-Mode Audio Arbiter
- **Swap Hub Role Anytime**: Connect your headset to PC or Android — mobile even supports **auto-switching hub role on headset plug/unplug**.
- **Mode 1 — Auto-Switch (Exclusive)**:
  - Default *"Last Active Wins"* with **`350 ms` short-notification debounce**, release cooldown, and optional auto-pause of the background device;
  - Also supports *"First Active Wins"* (Sony/Bose style) or *"Primary Device Priority"*.
- **Mode 2 — Simultaneous Mix (Live Mixer)**:
  - Independent `0%–150%` faders, per-channel mute, and 25fps real-time RMS level meters;
  - Smooth **Auto-Ducking**: automatically lowers PC game volume (e.g. to `30%`) when phone audio arrives, and restores smoothly once it ends.

### 2. End-to-End Encrypted Lossless Low-Latency Engine
- **3 MTU-Safe Lossless Tiers** (every packet `< 1200 B` to avoid Wi-Fi IP fragmentation):

| Tier | Format | Frame Size | Packet Size | Best For |
| :--- | :--- | :--- | :--- | :--- |
| **Esports 5ms · 16-bit Lossless** | 48 kHz Stereo 16-bit PCM | `5 ms` (240 frames) | `1006 B` | Competitive FPS / rhythm games & USB wired |
| **Balanced 5ms · Anti-Jitter (Default)** | 48 kHz Stereo 16-bit PCM | `5 ms` (240 frames) | `1006 B` | Daily 5GHz Wi-Fi with jitter resilience |
| **Mastering 4ms · 24-bit Lossless** | 48 kHz Stereo 24-bit PCM | `4 ms` (192 frames) | `1198 B` | Hi-Fi listening (verified codec SNR > 130 dB) |

- **Hardware-Clock Event-Driven Audio**: Windows `AUDCLNT_STREAMFLAGS_EVENTCALLBACK` WASAPI + `timeBeginPeriod(1)`, 4-point Catmull-Rom cubic resampling, sample-accurate FIFO mixer, Hann-windowed PLC; Android **Google Oboe (AAudio)** low-latency output + 5ms capture alignment.
- **Zero Cloud, Full LAN Encryption**: `X25519` key exchange + `Ed25519` device authentication + `ChaCha20-Poly1305` AEAD encrypted UDP audio & TCP control.

### 3. Built-in 1:1 FxSound Cross-Platform DSP Engine
- Shared Rust `crates/dsp-engine` ported directly from official [fxsound-app](https://github.com/fxsound2/fxsound-app) (**24-scenario sample-by-sample golden test: `max|err| = 0.000e+0`**):
  - **5 / 10 / 15 / 20 / 31-Band Parametric EQ** with custom frequencies (`20–20000 Hz`) & **Filter Q**;
  - **5 Signature Effects**: Clarity, Ambience, Surround, Dynamic Boost, Bass Boost;
  - **Mastering Controls**: Master Gain, Balance, Volume Leveling, 10-band live FFT spectrum, **`.fac` v9 preset import/export**, and **per-headphone auto-bound presets**;
  - **Zero-latency true bypass** when DSP power is toggled off.

### 4. Native Desktop & Android Polish
- **Windows Desktop (Tauri 2 + Rust + React 19)**:
  - **Auto-Locked Virtual Speaker (`v1.1.0`)**: Automatically locks system default output to a virtual speaker (`DualWave Virtual Speaker / VB-Cable / idle FxSound / Steam Streaming Speakers`) across Hub ↔ Source switching — **0 dB muted PC speakers when streaming to phone**, global FxSound DSP when on PC, and auto-restores your original speaker on exit;
  - **Lite Compact Bar / Pro Studio Views**, precision sliders (`Shift` fine-tune, scroll-step, click-to-type exact values), HKCU auto-start (no UAC needed), session persistence, and **global hotkeys** (`Ctrl+Alt+M` Mode, `Ctrl+Alt+E` DSP, `Ctrl+Alt+S` Force Switch).
- **Android Phone & Tablet (Kotlin + Jetpack Compose + C++ Oboe)**:
  - Responsive Phone BottomNav (`< 600dp`) & Tablet `NavigationRail` + Two-Pane Studio (`>= 600dp`);
  - Background keep-alive suite: `mediaPlayback | mediaProjection` foreground service with live action notification, Quick Settings Tile, `WakeLock`, `WIFI_MODE_FULL_LOW_LATENCY`, active `MediaSession`;
  - Standard plug-and-play `MediaProjection` capture + optional **Shizuku Enhanced Mode** (`REMOTE_SUBMIX` 5ms capture without repeated consent dialogs).

---

## 🏗️ Architecture

```text
DualWave/
├── crates/                     # Shared Rust audio & networking core (Windows & Android)
│   ├── dsp-engine/             # 1:1 FxSound DSP, 10-band FFT spectrum, .fac v9 presets, golden tests
│   ├── protocol/               # PCM16 / PCM24 / ADPCM framing, X25519+Ed25519 handshake & control
│   ├── audio-mixer/            # Dual-mode arbiter FSM, continuous sample FIFO, PLC, Auto-Ducking
│   ├── transport/              # LAN discovery, TCP control, ChaCha20 UDP audio, USB ADB reverse
│   ├── win-audio/              # Event-driven WASAPI engine, Catmull-Rom resampler, virtual speaker lock
│   └── ffi-bridge/             # Zero-GC C-ABI bridge (compiled to Android arm64-v8a / armeabi-v7a .so)
├── apps/
│   ├── desktop/                # Windows Tauri 2 desktop app (Rust + React 19 / TypeScript / Vite)
│   └── android/                # Native Android app (Kotlin + Jetpack Compose + C++ Oboe + CameraX + Shizuku)
└── scripts/
    └── build-android-rust.ps1  # One-click dual-ABI Android Rust cross-compilation
```

---

## 🛠️ Build From Source

### Prerequisites
- **Rust** `1.85+` (with `aarch64-linux-android` & `armv7-linux-androideabi` targets for Android)
- **Node.js** `20+`
- **JDK 17/21 + Android SDK (API 35) + NDK 27 + CMake 3.22.1** (for Android)

```powershell
# 1. Run core Rust workspace tests (17 test suites including 24-scenario FxSound golden parity)
cargo test --workspace --exclude dualwave-desktop

# 2. Build Windows Desktop Release (Tauri 2)
npm.cmd --prefix apps/desktop/ui install
npm.cmd --prefix apps/desktop/ui run build
cargo build --release -p dualwave-desktop

# 3. Build Android Dual-ABI Rust FFI + APK
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build-android-rust.ps1
.\apps\android\gradlew.bat -p apps\android testDebugUnitTest assembleDebug --no-daemon
```

---

## ❓ FAQ

<details>
<summary><strong>1. LAN pairing times out or devices cannot discover each other?</strong></summary>

- Ensure PC and phone are on the **same local router subnet** (disable AP Isolation / Guest Wi-Fi isolation).
- Allow `dualwave-desktop.exe` through Windows Defender Firewall on Private networks (default ports: TCP `47881`, UDP `47882` & `47880`).
- Or simply connect via USB cable with USB Debugging enabled for zero-network **USB Wired Tunnel**.
</details>

<details>
<summary><strong>2. Does it conflict with an existing FxSound installation?</strong></summary>

- No. DualWave detects running `FxSound.exe` automatically and switches to conflict-free session audio mode; once standalone FxSound is closed, DualWave can take over the full virtual speaker pipeline cleanly.
</details>

<details>
<summary><strong>3. Android audio pauses when the screen locks?</strong></summary>

- Open **Settings → Background Keep-Alive** inside the Android app, enable **Ignore Battery Optimizations**, and lock DualWave in your device's Recent Apps switcher (especially on MIUI / HyperOS / ColorOS / OriginOS / HarmonyOS).
</details>

<details>
<summary><strong>4. Roadmap</strong></summary>

- `FLAG_UPLINK_MIC` is already reserved in the wire protocol header for upcoming **bidirectional microphone uplink** (use your phone headset mic on PC, or PC headset mic for phone calls) and multi-device orchestration.
</details>

---

## 📄 License

Because `crates/dsp-engine` is a 1:1 port of the official [fxsound-app](https://github.com/fxsound2/fxsound-app) DSP engine, DualWave is licensed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)**. See [LICENSE](LICENSE) for full details.

---

<div align="center">
  <sub>If DualWave saved you from buying a new dual-mode headset, consider giving it a ⭐ Star on GitHub!</sub>
</div>
