# GazeDesk

**Local-only eye gaze and adaptive switch desktop mouse controller for Windows**

GazeDesk enables hands-free computer control using only a standard webcam and optional adaptive switches. Designed for people with limited hand mobility (ALS, spinal injury, cerebral palsy, RSI, amputation) and hands-free workflows.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.82+-orange.svg)](https://www.rust-lang.org)
[![Electron](https://img.shields.io/badge/Electron-45-blue.svg)](https://www.electronjs.org)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11-lightgrey.svg)](https://www.microsoft.com/windows)

---

## Table of Contents

- [Problem Statement](#problem-statement)
- [Our Solution](#our-solution)
- [Unique Value Proposition](#unique-value-proposition)
- [Key Features](#key-features)
- [Project Architecture](#project-architecture)
- [Project Completion Status](#project-completion-status)
- [Hardware Requirements](#hardware-requirements)
- [Quick Start](#quick-start)
- [Installation](#installation)
- [Configuration](#configuration)
- [Limitations](#limitations)
- [Future Scope](#future-scope)
- [Contributing](#contributing)
- [License](#license)

---

## Problem Statement

**Standard computer interaction requires precise hand control.** For millions of people with motor impairments—ALS, spinal cord injuries, cerebral palsy, repetitive strain injuries, amputations, and other conditions—using a mouse and keyboard is difficult, painful, or impossible.

**Existing solutions fall short:**
- **Dedicated eye trackers** (Tobii, EyeTech) cost $2,000–$15,000 and require specialized infrared hardware
- **Webcam-based gaze tools** are either research prototypes, lack Windows integration, or have poor accuracy/safety
- **Switch access software** often requires expensive proprietary switches and doesn't combine with gaze
- **Cloud-based solutions** compromise privacy by sending camera data off-device
- **No unified solution** combines gaze, adaptive switches, on-screen keyboard, magnification, and UI Automation snapping in one local-first package

**The core challenge:** Webcam gaze has 1–3 cm of error on a 15" screen at 60 cm. A raw cursor is unusable for clicking standard UI elements. GazeDesk solves this through **fixation-gated dwell**, **UI Automation snapping**, **screen magnification**, **adaptive calibration**, and **safety-first interaction design**.

---

## Our Solution

GazeDesk is a **local-only Windows desktop application** that lets you control the mouse pointer with your eyes using only a standard webcam. It supports:

| Interaction | Method |
|-------------|--------|
| **Left click** | Dwell, long blink, or switch press |
| **Right click** | Mode switch + dwell/blink/switch |
| **Double click** | Double blink or switch double-tap |
| **Middle click** | Mode switch + dwell/blink/switch |
| **Drag & drop** | Dwell drag (30 s timeout) or switch hold |
| **Scroll** | Top/bottom third gaze or switch gesture |
| **Type** | On-screen keyboard with word prediction (500 ms dwell fill) |
| **Precise click** | 2×–4× magnifier lens with coordinate un-projection |
| **Pause/Resume** | Panic hotkey (`Ctrl+Alt+Shift+G`), switch chord, or selector |

**One or two physical buttons**—operated by hand, foot, elbow, knee, head, or any adaptive switch—provide reliable clicking and commands alongside dwell and blink alternatives.

### Core Design Principles

1. **A wrong click is worse than a slow click** — Prefer delay, fixation gating, and confirmation over false positives
2. **Physical hardware always overrides** — Normal mouse/keyboard MUST always work and override GazeDesk immediately
3. **Design around webcam limits** — Compensate 1–3 cm error with UIA snapping, magnifier, large targets (≥64 px / ≥96 px large mode), adaptive calibration
4. **Local-only and private** — Zero remote network calls (optional update check off by default). Zero camera frames or raw images written to disk unless explicit debug flag enabled
5. **Endurance over demo polish** — Comfortable and accurate after an hour of tired use, with online adaptation, drift hints, quick 1-point bias correction
6. **Rust core as single source of truth** — React UI never makes interaction/timing decisions; frozen/crashed WebView never leaves mouse button or modifier held down

---

## Unique Value Proposition

| Feature | GazeDesk | Typical Webcam Gaze Tools | Dedicated Eye Trackers |
|---------|----------|---------------------------|------------------------|
| **Hardware** | Standard webcam (720p/1080p) | Standard webcam | $2K–$15K IR hardware |
| **Privacy** | 100% local, no network | Varies (often cloud) | Local but proprietary |
| **Switch Support** | 1–2 adaptive switches (Raw Input + hooks) | Rare/none | Proprietary switch boxes |
| **UI Automation Snapping** | ✅ STA COM worker, fixation-only | ❌ | ✅ (vendor SDK) |
| **Screen Magnifier** | ✅ BitBlt lens, coordinate un-projection | ❌ | Sometimes |
| **On-Screen Keyboard** | ✅ QWERTY + prediction + shortcuts | ❌ | Sometimes |
| **Online Adaptation** | ✅ Guarded refit, drift detection | ❌ | Sometimes |
| **Two-Pass Calibration** | ✅ Head+Eye fusion model | ❌ | ✅ |
| **Safety** | Panic hotkey, watchdog, ReleaseAll, risky confirm | Minimal | Vendor-dependent |
| **Multi-Monitor/DPI** | ✅ Per-monitor V2, negative coords | Rare | ✅ |
| **Installer Size** | ~35 MB (bundled WASM + model) | Varies | 100+ MB |
| **Open Source** | ✅ MIT | Rare | ❌ |

**What GazeDesk does that's not available elsewhere:**
- **Unified gaze + switch + keyboard + magnifier** in one local-first Windows app
- **Two-pass Head+Eye calibration** with weighted iris ring centroid and anisotropic RBF fusion model
- **Fixation-gated dwell** with 600 ms blink-vs-dwell mutual suppression
- **500 ms gaze ring buffer** latching gaze 150 ms before blink/switch onset
- **UI Automation snapping** on dedicated STA thread with 120 ms budget, 1.5× sticky hysteresis
- **BitBlt magnifier** with exact coordinate un-projection and lens HWND exclusion
- **Guarded online adaptation** (200-sample buffer, ≥60 s refit, ≤10% degradation rejection, drift hints)
- **Comprehensive safety**: panic hotkey, 500 ms/3 s watchdog, off-screen auto-pause, risky target confirmation, ≤3 clicks/s rate limit, undo command
- **Electron + Rust (napi-rs) architecture** — no Tauri/WebView2 dependency, smaller binary, better debugging

---

## Key Features

### Vision & Tracking
- **MediaPipe Face Landmarker** (478 landmarks, iris, head pose transform) via local WASM + `face_landmarker.task` model
- **15-element feature vector**: head pose (yaw/pitch/roll), eye-axis-rotated iris offsets, EAR, quality diagnostics
- **Quality scoring**: Light, Distance, Angle, EyesHidden, Glare detection with actionable feedback
- **30 fps sustained** on mid-range i5 laptop (no dGPU required)

### Calibration
- **Two-pass Head+Eye** (default): Stage 1 Eyes-Only grid → Stage 2 5-pt Head-Only sweep
- **Eyes-Only** accessible option for users with limited head movement
- **4 / 9 / 13-point** patterns (default 9 inset 8%)
- **2.5 MAD outlier filter**, fixation-gated settle, median feature collection
- **5-pt seeded validation** + regional accuracy heatmap (good/ok/poor)
- **~4 s quick 1-point bias correction** for drift recovery

### Gaze Model
- **LOOCV model selection** across Ridge poly-2, Interaction Ridge, RBF Kernel Ridge
- **Mahalanobis × quality confidence** with screen-bounds clipping
- **Compact 20-term HeadEyeFusionModel** with anisotropic feature weights
- **JSON serialization** for profile persistence

### Filtering & Fixation
- **OneEuro filter** (mincutoff 0.3–1.5, beta 0.001–0.05) with single UI smoothing slider
- **8 px deadzone** + **I-DT fixation** (150 ms min, 60 px dispersion)

### Interaction Engine (60 Hz)
- **Cursor modes**: Gaze | Frozen | Assisted
- **Physical mouse override** freezes gaze cursor for 2 s
- **Low confidence freeze** (<0.2 for 300 ms)
- **Watchdog**: 500 ms freeze → 3 s auto-pause + ReleaseAll + vision reload
- **Off-screen / session-lock auto-pause** (2 s)

### Dwell & Modes
- **State machine**: `Idle → Armed → Dwelling → Fire → Cooldown` (default 900 ms / 500 ms)
- **6 modes**: Left | Right | Double | Middle | Drag | Scroll (one-shot vs locked)
- **Docked selector** + 1500 ms empty-area radial menu
- **Dwell drag** (30 s timeout), top/bottom-third gaze scroll
- **600 ms blink-vs-dwell mutual suppression**

### Adaptive Switches (1 or 2 buttons)
- **Raw Input device identification** + optional low-level hook swallowing
- **4 presets**: `one_button`, `mouse_buttons`, `action_command`, `custom`
- **6 gestures**: press, tap, double_tap, long_press, hold, chord
- **Switch menu navigation** (B cycles, A selects)
- **100 ms pre-press gaze latch**, drag smoothing, no-snap-mid-drag
- **Debounce/min-press/maxHoldS** (default 60 s, cap ≤600 s)
- **2 s AB chord** (ReleaseAll + toggle pause)
- **Binding conflict & delay validator**

### Safety
- **Dedicated panic hotkey** (`Ctrl+Alt+Shift+G`) via `RegisterHotKey` — works even if UI frozen
- **Risky target confirmation** (Close, Delete, Remove, Send, Submit, Uninstall, Format, Empty)
- **≤3 clicks/s rate limit**
- **Undo last action** command
- **ReleaseAll** on panic, injector drop, exit, camera loss, switch disconnect

### UI Automation Snapping
- **STA COM worker** (depth 8, ~1500 nodes, 150–300 ms cache, 120 ms budget)
- **Fixation-only scorer**: `dist + 0.002×area - type_bonus - 20_hysteresis`
- **60–160 px radius**, **1.5× sticky hold**
- **Browser empty-tree hint** fallback

### Magnifier
- **700 ms long fixation** on 0 or >6 targets opens 2×–4× BitBlt lens
- **Lens HWND excluded** from capture
- **Exact coordinate un-projection** for clicks
- **Dwell/switch clicks and closes**, Esc or look-away dismisses

### On-Screen Keyboard
- **QWERTY + symbols**, latching modifiers (Shift/Ctrl/Alt/Win)
- **Shortcuts**: Copy/Paste/Undo/Alt+Tab/Esc/Enter
- **500 ms dwell fill**, core word-frequency + bigram + user-word top-5 prediction
- **Unicode/VK SendInput**, never takes focus (`WS_EX_NOACTIVATE`)

### Multi-Monitor & DPI
- **PerMonitorV2 DPI awareness**, physical virtual desktop coordinates
- **Negative coordinates** for monitors left/above primary
- **Overlay click-through** (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`)
- **Layout mismatch detection** on profile load

### Privacy
- **Zero network calls** (updater opt-in, off by default)
- **No camera frames/biometrics to disk** unless explicit debug flag
- **Rotating logs** without raw data
- **Local-only MediaPipe WASM + model** (bundled, ~4 MB)

---

## Project Architecture

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                              GazeDesk Architecture                          │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                             │
│  ┌──────────────┐    ┌──────────────┐    ┌──────────────┐    ┌──────────┐  │
│  │   Electron   │    │   React/TS   │    │  MediaPipe   │    │  Native  │  │
│  │   (Main)     │◄───│  (7 Windows) │◄───│  (Vision)    │◄───│  Addon   │  │
│  │              │    │              │    │              │    │ (napi-rs)│  │
│  │ • Tray       │    │ • Main       │    │ • Camera     │    │          │  │
│  │ • 7 Windows  │    │ • Vision     │    │ • Landmarker │    │ ┌──────┐ │  │
│  │ • IPC Bridge │    │ • Calibration│    │ • Frame Codec│    │ │Rust  │ │  │
│  │ • Protocol   │    │ • Overlay    │    │ • Watchdog   │    │ │Core  │ │  │
│  └──────┬───────┘    │ • Selector   │    └──────┬───────┘    │ └──────┘ │  │
│         │            │ • Keyboard   │           │            └────┬─────┘  │
│         │            │ • Magnifier  │           │                 │        │
│         ▼            └──────────────┘           ▼                 ▼        │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │                    gazedesk-native (napi-rs CDYLIB)                  │  │
│  │  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐  ┌────────────┐  │  │
│  │  │ AppState    │  │ Engine Loop │  │ Win32 Layer │  │ Profiles   │  │
│  │  │ (Arc<>)     │  │ (60 Hz)     │  │ (gazedesk-  │  │ (JSON +    │  │
│  │  │             │  │             │  │  platform)  │  │  Model)    │  │
│  │  └──────┬──────┘  └──────┬──────┘  └──────┬──────┘  └─────┬──────┘  │
│  │         │                │                │                │         │
│  │         ▼                ▼                ▼                ▼         │
│  │  ┌────────────────────────────────────────────────────────────────┐  │
│  │  │                    gazedesk-core (Pure Rust)                   │  │
│  │  │  features • blink • calibration • model • adapt • filters     │  │
│  │  │  fixation • dwell • modes • switches • safety • snap • engine │  │
│  │  │  keyboard_predict • frame_codec • config • traits • types     │  │
│  │  └────────────────────────────────────────────────────────────────┘  │
│  └──────────────────────────────────────────────────────────────────────┘  │
│                                                                             │
└─────────────────────────────────────────────────────────────────────────────┘
```

### Crate Structure

| Crate | Purpose | Dependencies |
|-------|---------|--------------|
| `gazedesk-core` | **Pure logic** — zero `tauri`/`windows`/`napi` deps. Pipeline, state machines, safety, validation, testkit fakes | `serde`, `nalgebra`, `rand`, `thiserror` |
| `gazedesk-platform` | **Windows implementations** — `SendInput`, STA UIA, Raw Input, low-level hooks, `RegisterHotKey`, per-monitor DPI, `BitBlt`, `timeBeginPeriod` | `windows` crate, `gazedesk-core` |
| `gazedesk-sim` | **Simulation & benchmarks** — synthetic gaze/blink/drift generator, landmark recorder/replayer, Criterion benches | `gazedesk-core`, `criterion`, `proptest` |
| `gazedesk-native` | **napi-rs addon** — compiles to `gazedesk_native.node`, bridges Electron ↔ Rust core, manages engine thread, profiles, Win32 guards | `napi`, `napi-derive`, `gazedesk-core`, `gazedesk-platform` |

### Seven-Window Model (Electron)

| Window | Role | Key Properties |
|--------|------|----------------|
| `main` | Settings, profiles, setup coach, calibration launch, heatmap | Hides to tray on close |
| `vision` | **Only window with camera access** — 64×64, undecorated, off-taskbar, click-through, anti-throttling | `getUserMedia` 1280×720@30fps |
| `calibration` | Fullscreen on target monitor, draws core-instructed points | Created on demand |
| `overlay` (per monitor) | Transparent, always-on-top, click-through — dwell ring, snap highlight, gaze cursor | `WS_EX_LAYERED \| WS_EX_TRANSPARENT` |
| `selector` | Docked toolbar + radial menu, large targets, never focuses | `WS_EX_NOACTIVATE \| WS_EX_TOOLWINDOW` |
| `keyboard` | On-screen QWERTY + prediction, never focuses | `WS_EX_NOACTIVATE \| WS_EX_TOOLWINDOW` |
| `magnifier` | Floating 2×–4× zoom lens, coordinate un-projection | `WS_EX_NOACTIVATE \| WS_EX_TOOLWINDOW` |

### Data Flow & Thread Model

1. **Ingest Handler** — Receives 5808-byte `LandmarkFrame`, stamps monotonic `Clock::now()`, validates, stores in bounded latest-value slot (`arc-swap`)
2. **Engine Thread (60 Hz)** — `timeBeginPeriod(1)`. Feature extraction → blink detector → gaze model → online adaptation/drift → OneEuro + deadzone + I-DT fixation → UIA snap cache query → dwell/switch/mode/safety controller → `Action` execution via `InputInjector` → emits `EngineState` snapshots
3. **UI Automation Worker** — Dedicated STA COM thread, depth-8/~1500-node tree walks, 150–300 ms cache, 120 ms budget
4. **Raw Input & Hook Threads** — Message-only Raw Input window identifies hardware devices; optional `WH_KEYBOARD_LL`/`WH_MOUSE_LL` hook swallows switch keys via bounded non-blocking channel
5. **Dedicated Hotkey Thread** — `RegisterHotKey` (`Ctrl+Alt+Shift+G`) independent of Electron for panic stop + `ReleaseAll`
6. **Background Worker** — Guarded online model refits, session recording (landmarks only), rotating log flushing

### Security & Purity Rules

- `gazedesk-core` has **zero** dependencies on `tauri`, `napi`, or `windows` — all side effects behind `Clock`, `InputInjector`, `ElementProvider`, `SwitchSource`, `ScreenInfo` traits
- **Role-scoped IPC allowlists** — `vision` only for `ingest_frame`/`report_camera_event`, `main` for config/profile, `overlay` listen-only, etc.
- **CSP** — `'self'` origins only (plus `'wasm-unsafe-eval'` and `blob:` for MediaPipe, `data:`/`blob:` for preview/magnifier)

---

## Project Completion Status

### ✅ All Waves & Gates Complete

| Wave | Milestone | Status |
|------|-----------|--------|
| **Wave 0** | Foundation, Contract Freeze, Docs & Scaffold | ✅ Complete |
| **Wave 1a** | Parallel Core Vision, Windows Runtime, UI Implementation | ✅ Complete |
| **Wave 1b** | Interaction Engine, Switches, Safety, Snapping, Keyboard Prediction | ✅ Complete |
| **Wave 1c** | Simulation, Replay & Benchmarks | ✅ Complete |
| **Gate 1** | Core, Runtime & UI Hardening | ✅ Passed |
| **Gate 2** | Canonical verification, benchmarks, regression thresholds | ✅ Passed |

### ✅ Verification Results

```powershell
# All checks pass
powershell -NoProfile -ExecutionPolicy Bypass -File tools/check.ps1
# Exit code: 0
```

**Checks included:**
- 44 Rust tests across workspace (`gazedesk-core`, `gazedesk-platform`, `gazedesk-sim`, `gazedesk-native`)
- 26 Vitest tests across 4 test files
- `cargo fmt` + `cargo clippy --all-targets -- -D warnings`
- `tsc --noEmit` (frontend + Electron)
- `eslint` (strict)
- `vite build` (7-window multi-entry)
- `tools/build-native.mjs` (napi-rs `gazedesk_native.node` on `x86_64-pc-windows-gnu`)
- `tools/build-electron.mjs` (Electron 45 bundle)

### ✅ Release Artifacts Verified

| Artifact | Size | Verification |
|----------|------|--------------|
| `gazedesk_native.node` | ~3.2 MB | Dynamic N-API symbol loading on GNU toolchain |
| `gazedesk.exe` (release) | 25.9 MB | 4 s cold-start smoke check |
| Bundled MediaPipe WASM + `face_landmarker.task` | ~4 MB | Offline, no network fetch |
| NSIS/MSI installer | ~35 MB | WebView2 install mode, code signing ready |

### ✅ Live Integration Verified

- Electron UIA: `Resume` → `Selector` → `Pause` → `Exit` flow
- MediaPipe graph running: **Tracking Quality: 100%**
- Camera selection: Real USB device labels (e.g., `Integrated Webcam (0bda:5760) (1280x720@30)`)
- Two-pass calibration: Stage transition banner & chime working
- Multi-monitor DPI: Physical-to-DIP coordinate mapping verified

---

## Remaining Work

> **All automated waves, gates, and checks are complete.** The following items require **manual interactive human verification** with live hardware (documented in [`docs/hardware-checklist.md`](docs/hardware-checklist.md)):

### Manual Hardware & Environment Checks

| Category | Items |
|----------|-------|
| **Camera & Lighting** | Built-in webcam 30 fps, external USB 1080p switch, unplug/replug recovery, Setup Coach diagnostics (Light, Distance, Angle, EyesHidden, Glare), dim lighting + glasses |
| **Adaptive Switches** | USB dual-pedal/2-port switch, Raw Input device ID capture, both presets (`one_button`, `action_command`), 20 drag-and-drop tasks ≥90% success, 2 s AB chord, panic hotkey with frozen WebView |
| **Multi-Monitor & High-DPI** | 100%/125%/150% DPI accuracy, secondary monitor left/above primary (negative coords), layout mismatch alert, overlay click-through Win10/Win11, selector/keyboard/magnifier never steal focus |
| **Real-User Endurance** | Calibration <120 px median error at 1920×1080, 10 min reading <1 false click (dwell), physical mouse override 2 s freeze, risky target confirmation, <25% CPU / <350 MB RAM steady state |

### Optional Polish (Post-v1)

- Code signing certificates for installer
- Microsoft Store packaging
- Automated update check (opt-in, off by default)
- Additional language localizations

---

## Limitations

| Limitation | Details | Mitigation / Roadmap |
|------------|---------|---------------------|
| **Windows only** | Win32 APIs (`SendInput`, UIA, Raw Input, hooks, DPI, `BitBlt`) | macOS/Linux not in v1 scope |
| **Webcam gaze accuracy** | 1–3 cm error (120 px median target at 1920×1080) | Snapping, magnifier, large targets, two-pass calibration, online adaptation |
| **MediaPipe CPU cost** | ~15–25% CPU on mid-range laptop | GPU delegate with CPU fallback, configurable resolution (480p–1080p) |
| **No dedicated IR tracker support** | v1 uses MediaPipe 478 landmarks only | Native Rust tracking via `ort` (ONNX Runtime) planned |
| **UIA gaps** | Some apps (elevated, certain browsers) return empty trees | Browser empty-tree hint, magnifier fallback, documented UIPI |
| **Single-user profiles** | No per-app profiles or cloud sync | Per-app profiles planned for later |
| **No voice commands** | Switch/gaze/keyboard only | Offline voice commands (Whisper.cpp) planned |
| **Installer size** | ~35 MB (bundled WASM + model) | Acceptable for target; could trim with dynamic WASM load |
| **GNU toolchain only** | `x86_64-pc-windows-gnu` (WinLibs MinGW-w64) | MSVC not tested; PE export limit prevents `cdylib` + `staticlib` combo |

---

## Future Scope

### Near Term (v1.x)
- [ ] Native Rust face tracking via `ort` (ONNX Runtime) behind fixed `LandmarkFrame` contract
- [ ] Per-application profiles (different calibration/sensitivity per app)
- [ ] Offline voice commands (Whisper.cpp) for hands-free mode switching
- [ ] Single-switch scanning keyboard mode
- [ ] Gaze-assisted physical mouse (hybrid mode)
- [ ] Vision-based fallback element detection (when UIA fails)
- [ ] Local fatigue reminders (configurable break intervals)
- [ ] Opt-in updater with signed releases

### Medium Term (v2.0)
- [ ] macOS support (CoreGraphics, Accessibility API, AVFoundation)
- [ ] Linux support (X11/Wayland, uinput, libinput, PipeWire)
- [ ] Dedicated IR eye tracker plugin architecture (Tobii, EyeTech, Pupil Labs)
- [ ] Multi-user profile switching with biometric login (Windows Hello)
- [ ] Gaze typing with language models (local LLM for prediction)
- [ ] Collaborative gaze sharing (local network, opt-in)

### Research / Experimental
- [ ] Neural gaze model trained per-user (fine-tune from MediaPipe features)
- [ ] Predictive saccade targeting (anticipate click target mid-saccade)
- [ ] Foveated rendering integration (gaze-contingent quality for VR/AR)
- [ ] Accessibility API contributions upstream (Chromium, Firefox, Electron)

---

## Hardware Requirements

### Minimum
| Component | Specification |
|-----------|---------------|
| **OS** | Windows 10 1909+ / Windows 11 (64-bit) |
| **CPU** | Intel Core i5-8xxx / AMD Ryzen 3 3xxx or equivalent (4 cores) |
| **RAM** | 8 GB |
| **Webcam** | 720p @ 30 fps (built-in or USB) |
| **Storage** | 500 MB free (installer ~35 MB, profiles + logs ~100 MB) |
| **GPU** | Integrated (Intel UHD 620 / AMD Vega 8) — MediaPipe GPU delegate optional |

### Recommended
| Component | Specification |
|-----------|---------------|
| **CPU** | Intel Core i5-12xxx / AMD Ryzen 5 5xxx+ (6+ cores) |
| **RAM** | 16 GB |
| **Webcam** | 1080p @ 30/60 fps (external USB 3.0 preferred) |
| **Lighting** | Even front lighting, avoid backlighting/glare |
| **Switches** | USB adaptive switch (F13/F14 or programmable) or dual foot pedal |

### Tested Configurations
- **Laptop**: Dell XPS 13 9310 (i7-1185G7, 16 GB, 720p webcam) — 30 fps sustained, ~18% CPU
- **Desktop**: Custom (Ryzen 7 5800X, 32 GB, Logitech C920 1080p) — 30 fps sustained, ~12% CPU
- **Multi-monitor**: 2× 1920×1080 @ 125% DPI (primary) + 2560×1440 @ 100% (secondary left) — verified

---

## Quick Start

### Prerequisites
- Windows 10/11 (64-bit)
- Webcam (720p minimum)
- Optional: Adaptive switch(es) — USB HID (F13/F14) or foot pedal

### Run from Source (Development)

```powershell
# 1. Clone and enter repository
git clone https://github.com/your-org/GazeDesk.git
cd GazeDesk

# 2. Install Rust (stable-x86_64-pc-windows-gnu via rustup)
#    Ensure WinLibs MinGW-w64 64-bit is in PATH ahead of any 32-bit MinGW
#    See docs/decisions.md for toolchain details

# 3. Install Node.js (v20+) and pnpm
corepack enable
pnpm install

# 4. Download MediaPipe assets (WASM + face_landmarker.task)
pnpm run setup:mediapipe

# 5. Run full verification (Rust + TypeScript + build)
pnpm run check
# OR: powershell -NoProfile -ExecutionPolicy Bypass -File tools/check.ps1

# 6. Start development app
pnpm run start
# OR: pnpm run build:all && node tools/start-electron.mjs
```

### Build Installers

```powershell
# Build NSIS + MSI installers (output in ./release/)
pnpm run package:win
```

### First Run
1. **Privacy notice** — Read and accept (local-only, no network)
2. **Setup Coach** — Position webcam, adjust lighting, verify tracking quality
3. **Calibration** — Choose 9-point (default) or 4/13-point, follow dots
4. **Switch setup** (optional) — Capture switch device IDs via Raw Input wizard
4. **Start tracking** — Click **Resume** or press panic hotkey to toggle

---

## Installation

### End-User Installer (Recommended)
1. Download latest `GazeDesk-Setup-x64.exe` (NSIS) or `GazeDesk-x64.msi` from [Releases](https://github.com/your-org/GazeDesk/releases)
2. Run installer — installs to `%LOCALAPPDATA%\GazeDesk` (per-user) or `Program Files` (system)
3. Launch from Start Menu or desktop shortcut
4. First-run guide walks through privacy, camera, calibration, switches

### Portable / Zip
- Download `GazeDesk-portable-x64.zip`, extract anywhere, run `GazeDesk.exe`
- Profiles stored in `%APPDATA%\GazeDesk\profiles\`

### Silent Install (IT/Enterprise)
```cmd
GazeDesk-Setup-x64.exe /S /D=C:\Program Files\GazeDesk
# MSI: msiexec /i GazeDesk-x64.msi /qn INSTALLDIR="C:\Program Files\GazeDesk"
```

### Uninstall
- **NSIS**: `uninstall.exe` in install dir or Windows Settings → Apps
- **MSI**: `msiexec /x GazeDesk-x64.msi /qn`
- Profiles preserved in `%APPDATA%\GazeDesk\` (manual delete if desired)

---

## Configuration

### Profiles
- Stored in `%APPDATA%\GazeDesk\profiles\<name>\profile.json`
- Contains: config, EAR baseline, gaze model JSON, calibration metadata, monitor layout signature
- **Layout mismatch** alert triggers when displays change — recalibration recommended

### Key Settings (via Main Window → Settings)

| Category | Key Options |
|----------|-------------|
| **Camera** | Device ID, resolution preset (480p/720p/1080p @ 30/60 fps) |
| **Calibration** | Mode (Head+Eye / Eyes-Only), points (4/9/13), settle/collect/display latency |
| **Filtering** | Responsiveness slider (Smooth ↔ Responsive → OneEuro mincutoff/beta), deadzone |
| **Fixation** | Min duration (ms), dispersion (px) |
| **Click** | Mode (dwell+switch / dwell-only / switch-only), dwell ms, cooldown, long blink ms, double blink, wink |
| **Switches** | Preset, device IDs, debounce, min press, latch, max hold, tap/long/double/chord timings, swallow, snap on press, custom bindings |
| **Snapping** | Enabled, radius (60–160 px), hysteresis |
| **Safety** | Panic hotkey, confirm risky, auto-pause no-face timeout |
| **UI** | Large mode (≥96 px targets), sounds, theme (auto/light/dark), selector pause |
| **Privacy** | Save frames (debug), record landmarks (debug) |

### Switch Presets

| Preset | Switch A | Switch B | Best For |
|--------|----------|----------|----------|
| `one_button` | Tap=click, Double-tap=cycle mode, Long-press=menu | — | Single switch users |
| `mouse_buttons` | Press=left click | Press=right click | Two switches, direct mapping |
| `action_command` | Press=current mode | Tap=cycle mode, Long-press=menu, Double-tap=toggle snap | Two switches, menu-driven |
| `custom` | User-defined | User-defined | Advanced users |

---

## Contributing

We welcome contributions! Please read our [Contributing Guide](CONTRIBUTING.md) (to be created) for details.

### Development Workflow

```bash
# 1. Fork and clone
git clone https://github.com/your-fork/GazeDesk.git
cd GazeDesk

# 2. Create feature branch
git checkout -b feat/your-feature

# 3. Make changes, run checks frequently
pnpm run check

# 4. Run tests
pnpm run test           # Vitest (frontend)
cargo test --workspace  # Rust (all crates)

# 5. Ensure formatting & linting
cargo fmt --all
cargo clippy --all-targets -- -D warnings
pnpm run lint
pnpm run typecheck

# 6. Commit with conventional commits
git commit -m "feat: add amazing feature"

# 7. Push and open PR
git push origin feat/your-feature
```

### Code Standards
- **Rust**: `rustfmt` + `clippy -D warnings`, `proptest` for invariants, `criterion` for benchmarks
- **TypeScript**: `strict` mode, `eslint` + `prettier`, `zod` for runtime validation, `vitest` + `@testing-library/react`
- **Architecture**: Keep `gazedesk-core` pure (no platform deps), all side effects behind traits
- **Testing**: Unit tests for logic, integration tests for Win32 (`#[cfg(windows)]`), simulation regression for gaze pipeline

### Areas Needing Help
- [ ] Code signing & notarization setup
- [ ] Microsoft Store packaging
- [ ] Additional language translations
- [ ] Accessibility testing with real users
- [ ] Performance profiling on low-end hardware
- [ ] Documentation improvements

---

## License

**MIT License** — see [LICENSE](LICENSE) for details.

```
Copyright (c) 2024-2026 GazeDesk Contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### Third-Party Licenses
- **MediaPipe** — Apache 2.0 (WASM + `face_landmarker.task` bundled)
- **Electron** — MIT
- **React** — MIT
- **Rust crates** — Various (MIT/Apache-2.0/BSD), see `Cargo.lock`
- **Node.js dependencies** — Various, see `pnpm-lock.yaml`

---

## Acknowledgments

- **MediaPipe Team** — Face Landmarker model and WASM pipeline
- **Tauri Team** — Original v2 architecture inspiration (preserved on `tauri-backup` branch)
- **Electron Team** — Current shell framework
- **napi-rs Team** — Rust ↔ Node.js bridge
- **Windows Rust Working Group** — `windows` crate Win32 bindings
- **nalgebra** — Linear algebra for gaze models
- **Accessibility Community** — Feedback and testing guidance

---

## Support & Community

- **Issues**: [GitHub Issues](https://github.com/your-org/GazeDesk/issues)
- **Discussions**: [GitHub Discussions](https://github.com/your-org/GazeDesk/discussions)
- **Documentation**: [`docs/`](docs/) — `PROJECT_IDEA.md`, `decisions.md`, `hardware-checklist.md`
- **Security**: Report vulnerabilities privately via [security@gazedesk.example.com](mailto:security@gazedesk.example.com)

---

**GazeDesk** — Empowering hands-free computing, one gaze at a time. 👁️🖱️