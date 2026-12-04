# GazeDesk — Complete Project Idea & Software Specification

> **Source of Truth:** Derived directly from `GazeDesk_Tauri_Implementation_Spec.docx` (Version 1.0, Windows).
> **Architecture:** Rust core that decides and acts (`gazedesk-core`), Windows platform layer (`gazedesk-platform`), Tauri v2 shell (`src-tauri`), and React + TypeScript interface + MediaPipe face tracking in a dedicated WebView2 window (`src/`).

---

## 1. Overview and Scope

GazeDesk is a **local Windows desktop application** that lets a person control the mouse pointer with their eyes using only a standard webcam. It supports left clicking, double clicking, right clicking, middle clicking, press-and-hold, dragging, scrolling, and typing without using the hands. One or two physical buttons—operated by hand, foot, elbow, knee, head, or any adaptive switch—provide reliable clicking and commands alongside dwell and blink alternatives.

### 1.1 Target Users
- **Primary:** People with limited hand mobility (e.g., ALS, spinal injury, cerebral palsy, RSI, amputation).
- **Secondary:** Hands-free workflows, everyday users wanting less mouse travel, and assistive-technology demonstration/research.

### 1.2 Core Design Principles
1. **A wrong click is worse than a slow click.** Prefer delay, fixation gating, and confirmation over false positives.
2. **Physical hardware always overrides.** The normal mouse and keyboard MUST always work and MUST always be able to override GazeDesk immediately.
3. **Design around webcam limits.** Standard webcam gaze has 1–3 cm of error; GazeDesk compensates with UI Automation snapping, a screen magnifier lens, large accessible targets (>= 64 px / >= 96 px large mode), and adaptive calibration.
4. **Local-only and private.** Zero remote network calls (an optional update check is off by default and never transmits camera data). Zero camera frames or raw images are written to disk unless an explicit debug flag is enabled.
5. **Endurance over demo polish.** Must remain comfortable and accurate after an hour of tired use, with online adaptation, drift hints, and quick 1-point bias correction.
6. **Rust core as single source of truth and safety authority.** The React UI never makes interaction or timing decisions, and a frozen or crashed WebView must never leave a mouse button or modifier key held down.

### 1.3 Non-Goals (Version 1)
- Dedicated infrared/hardware eye trackers, macOS/Linux/mobile builds, or cloud features.
- Training a gaze neural network from scratch (v1 uses MediaPipe 478 landmarks + per-user regression fitted via LOOCV).
- Native Rust face-tracking inference at launch (planned later via `ort` behind the fixed `LandmarkFrame` contract).

---

## 2. Success Criteria

| Area | Target | Verification |
|---|---|---|
| **Frame rate** | 30 fps sustained from camera to cursor update on mid-range i5 laptop (no dGPU) | Automated benchmark + manual check |
| **Latency** | < 80 ms from landmark arrival in Rust core to injected cursor move; < 130 ms estimated from camera capture | Automated (core) + manual (end-to-end) |
| **Resource use** | < 25% total CPU and < 350 MB RAM including WebView2 processes in steady state | Manual measurement |
| **Calibration accuracy** | Median error < 120 px at 1920x1080 on a 15" laptop at 60 cm, seated, head still | `[Manual check]` |
| **Snapping accuracy** | >= 85% of intended standard Windows buttons selected correctly in benchmark task | Simulated benchmark + manual check |
| **False clicks** | < 1 per 10 minutes of normal reading/looking around in dwell mode | `[Manual check]` |
| **Blink detection** | >= 95% deliberate long blinks recognized; < 2% natural blinks misread | Recorded sessions |
| **Switch control** | Gesture recognition exact on all scripted traces; >= 90% success on 20 real drag-and-drop tasks | Automated + `[Manual check]` |
| **Recovery** | Camera unplug, vision crash, switch disconnect, or core panic never leaves a button held or freezes the OS | Automated property tests (`proptest`) + manual |
| **Startup** | < 5 s to tracking with a saved profile | Automated timing + manual |
| **Installer size** | < 60 MB target including bundled MediaPipe WASM files and model | Build check |

---

## 3. Technology Stack

- **Backend / Core:** Rust (stable), `tauri` v2, `tauri-plugin-single-instance`, `tauri-plugin-autostart` (optional `tauri-plugin-updater` off by default), `windows` crate (Win32 `SendInput`, UI Automation, Raw Input, low-level hooks, `RegisterHotKey`, per-monitor DPI, `SetWindowLongPtrW`, `BitBlt`, `timeBeginPeriod`), `serde` / `serde_json`, `nalgebra` (Cholesky Ridge / Kernel Ridge), `arc-swap`, `parking_lot`, `crossbeam-channel`, `tracing` + `tracing-appender`, `thiserror`, `anyhow`, `rand`, `proptest`, `criterion`. *(Note: on this development host, Rust uses `stable-x86_64-pc-windows-gnu` with self-contained MinGW-w64 GCC; see `docs/decisions.md`.)*
- **Frontend / Vision:** Strict TypeScript, React, Vite (multi-entry bundle for 7 windows), `@tauri-apps/api`, `@mediapipe/tasks-vision` (local WASM + `face_landmarker.task`), `zustand` (read-only state mirror), `tailwindcss`, `zod`, `vitest` + `@testing-library/react`, `eslint`, `prettier`.
- **Target OS:** Windows 10 & Windows 11 (64-bit) using Microsoft Edge WebView2.

---

## 4. Architecture & IPC

### 4.1 Seven-Window Model
1. `main`: Settings, profiles, setup coach, calibration launch & heatmap dashboard. Hides to system tray on close.
2. `vision`: Tiny (`64x64`), undecorated, off-taskbar (`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`), kept alive/unthrottled; **only window allowed to access the camera (`getUserMedia`)**.
3. `calibration`: Created on demand fullscreen on target monitor; draws only what core instructs via `calibration_point` events.
4. `overlay` (one per monitor): Transparent, undecorated, always-on-top, click-through (`WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT`), shadow off, display-only (dwell progress ring, snap highlight, gaze cursor, drag/hold indicators).
5. `selector`: Docked action/mode toolbar & radial menu; always-on-top, never takes focus (`WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`), large targets.
6. `keyboard`: Docked on-screen QWERTY + symbols keyboard with word prediction; always-on-top, never takes focus.
7. `magnifier`: Floating 2x–4x zoom lens; always-on-top, never takes focus.

### 4.2 Data Flow & Thread Model
1. **Ingest Handler:** Receives raw 5808-byte `LandmarkFrame`, stamps monotonic `Clock::now()`, validates header/bounds, stores in a bounded latest-value slot (`arc-swap` / 1-slot).
2. **Engine Thread (60 Hz):** Acquires `timeBeginPeriod(1)`. Runs feature extraction -> blink detector -> gaze model -> online adaptation/drift check -> OneEuro + deadzone + I-DT fixation -> UIA snap cache query -> dwell / switch / mode / safety controller -> `Action` execution via `InputInjector` -> emits changed `EngineState` snapshots.
3. **UI Automation Worker:** Dedicated STA COM thread with depth-8 / ~1500-node tree walks, 150–300 ms per-window cache, and 120 ms budget so the 60 Hz engine never blocks.
4. **Raw Input & Hook Threads:** Message-only Raw Input window identifies distinct hardware devices (`deviceId`); optional low-level `WH_KEYBOARD_LL` / `WH_MOUSE_LL` hook swallows dedicated switch keys via a bounded non-blocking channel.
5. **Dedicated Hotkey Thread:** Registers `Ctrl+Alt+Shift+G` (`RegisterHotKey`) independently of WebView2 so panic stop + `ReleaseAll` works even if the UI freezes.
6. **Background Worker:** Performs guarded online model refits, session recording (landmarks only), and rotating log flushing.

### 4.3 Security & Purity Rules
- `crates/gazedesk-core` has **zero** dependencies on `tauri` or `windows`; all side effects sit behind `Clock`, `InputInjector`, `ElementProvider`, `SwitchSource`, and `ScreenInfo`.
- Per-window Tauri v2 capabilities (`src-tauri/capabilities/*.json`) AND explicit `webview.label()` checks in `commands.rs` restrict `ingest_frame` / `report_camera_event` strictly to `vision`, `get_config` / `save_config` strictly to `main`, `overlay` to listen-only, etc.
- WebView2 CSP permits only `'self'` origins (plus `'wasm-unsafe-eval'` and `blob:` for MediaPipe WASM/workers, `data:`/`blob:` for preview/magnifier images).

---

## 5. Repository Structure

Root `d:\Deep Proj\Anti_Gravity_Workspace\GazeDesk`:
- `crates/gazedesk-core/`: Pure Rust pipeline, state machines, safety, validation, `testkit` fakes.
- `crates/gazedesk-platform/`: Windows implementations (`SendInput`, STA UIA, Raw Input, hooks, hotkeys, DPI, screens, `SetWindowLongPtrW`, `BitBlt`, `timeBeginPeriod`).
- `crates/gazedesk-sim/`: Synthetic gaze/blink/drift generator, landmark recorder/replayer, Criterion benchmarks.
- `src-tauri/`: Thin Tauri v2 shell, capability manifests, command allowlists, tray, profiles, 60 Hz engine orchestration.
- `src/`: React + TypeScript windows (`main`, `vision`, `calibration`, `overlay`, `selector`, `keyboard`, `magnifier`), `vision/` MediaPipe loop, `lib/` Zod schemas/IPC/stores/theme, `assets/words.txt`.
- `tools/`: `check.ps1` unified verification script and `landmark_probe` verification helper.
- `docs/`: `PROJECT_IDEA.md`, `decisions.md`, `hardware-checklist.md`.
- `tests/replay/data/`: Recorded/synthetic landmark-only sessions (never camera images).
- `packaging/`: Installer & code-signing documentation.

---

## 6. Core Data Types & 5808-Byte Wire Format

- **Key Core Types:** `LandmarkFrame` (478 x 3 floats + optional 4x4 transform matrix + `capture_lag_ms` + `t_recv`), `Observation` (head pose `[yaw, pitch, roll]`, face center/scale, left/right EAR, left/right iris offset, quality `0..1`), `GazeSample`, `SwitchEvent` (`A` / `B`), `Action` (`Move`, `MouseDown`, `MouseUp`, `Click`, `DoubleClick`, `Scroll`, `Key`, `ReleaseAll`), `ClickTarget` (`RectI32`, `TargetControlType`, `isRisky`), and frozen IPC events (`EngineState`, `CalibrationPointEvent`, `CalibrationResult`, `TrackingQualityEvent`, `VisionPreviewFrame`, `MagnifierFrame`, `SystemAlert`, `SwitchCapturedEvent`).
- **Wire Format (5808 bytes LE):**
  - `[0]` `u8` version (`1`)
  - `[1]` `u8` flags (`bit 0 = face_found`, `bit 1 = transform_present`)
  - `[2..4]` `[u8; 2]` reserved (`0`)
  - `[4..8]` `f32` `capture_lag_ms` (finite, `>= 0.0`)
  - `[8..72]` `16 x f32` transform matrix (zeros if absent)
  - `[72..5808]` `478 x 3 x f32` landmarks (zeros if `!face_found`, decoded back to `Vec::new()`)
- **Coordinate Spaces:** Image space is normalized `0..1` unmirrored (mirroring is visual-only in Setup Coach); Screen space is physical pixels on the Windows virtual desktop (may be negative on monitors left/above primary).

---

## 7. Subsystem Specifications (7.1–7.17)

1. **Vision Window (`7.1`):** `getUserMedia` `1280x720@30fps`; MediaPipe `FaceLandmarker` (video mode, 1 face, 478 landmarks with iris, transform matrix on, blendshapes off, GPU with CPU fallback, local WASM + model); `requestVideoFrameCallback` non-queueing loop; tiny shown window + WebView2 anti-throttling flags; 2 s reconnect retry; optional throttled Setup Coach preview relay; empirical landmark probe verification.
2. **Features & Head Pose (`7.2`):** Matrix decomposition into `[yaw, pitch, roll]` + PnP fallback; eye-axis-rotated & eye-width-normalized `iris_offset`; 15-value feature vector; single-eye fallback when `EAR < 0.7 * baseline`; composite `quality` score + `QualityIssue` diagnostics (`Light`, `Distance`, `Angle`, `EyesHidden`, `Glare`).
3. **Blink Detection (`7.3`):** `EAR = (|p2-p6| + |p3-p5|) / (2 * |p1-p4|)` with 10 s rolling open median baseline and `0.60`/`0.75` hysteresis. Natural (`<300 ms` ignored), Long (`600..=1500 ms` click, `>1500 ms` resting ignored), Double (`2x 80..400 ms`, `<450 ms` gap), Wink (`>=400 ms` while other `>0.85`). **500 ms gaze ring buffer** latches gaze **150 ms before onset** and holds **120 ms after reopen**.
4. **Calibration (`7.4`):** Core-timed 4/9/13-pt pattern (default 9 inset 8%); 600 ms dot shrink, discard `settleMs` (350) + `displayLatencyMs` (50), collect `collectMs` (900), min 15 valid frames/point, 2.5 MAD outlier filter, median features; 5-pt random seeded validation + regional accuracy heatmap (`good`/`ok`/`poor`); ~4 s quick 1-pt bias correction.
5. **Gaze Model (`7.5`):** LOOCV comparison across degree-2 polynomial Ridge (`nalgebra` Cholesky), interaction Ridge, and RBF Kernel Ridge; regularization tuned by CV; Mahalanobis * quality confidence; screen-bounds clipping; JSON serialization.
6. **Online Adaptation & Drift (`7.6`):** Bounded 200-sample buffer from confirmed snapped dwell/switch clicks (`confidence > 0.6`, `area < 40000 px^2`, preceded by fixation); recency + calibration floor weights; refit at most every 60 s on background worker; reject if held-out error worsens `> 10%`; drift detection (12% center, 15% scale, 8 deg pose) surfaces non-blocking quick-correction hint.
7. **Filtering & Fixation (`7.7`):** `OneEuro` filter (`mincutoff ~0.3..1.5`, `beta ~0.001..0.05`, single UI smoothing slider) + 8 px deadzone + I-DT fixation (`150 ms` min, `60 px` dispersion).
8. **Cursor Controller (`7.8`):** 60 Hz tick interpolating 30 fps gaze; `Gaze | Frozen | Assisted` modes; physical mouse movement freezes gaze cursor for 2 s; invalid/low-confidence (`<0.2` for 300 ms) freezes cursor.
9. **Interaction Engine, Dwell & Modes (`7.9`):** `Left | Right | Double | Middle | Drag | Scroll` (one-shot vs locked); dwell state machine (`IDLE -> ARMED -> DWELLING -> FIRE -> COOLDOWN`, default 900 ms / 500 ms cooldown); docked selector + 1500 ms empty-area radial menu; dwell drag (30 s timeout); top/bottom-third gaze scroll; 600 ms blink-vs-dwell mutual suppression.
10. **One- or Two-Button Switches (`7.10`):** Raw Input device identification + optional low-level hook swallowing; presets (`one_button`, `mouse_buttons`, `action_command`, `custom`); gestures (`press`, `tap`, `double_tap`, `long_press`, `hold`, `chord`); switch menu navigation (B cycles, A selects); double-click freeze over `GetDoubleClickTime`; auto-repeat ignore; 100 ms pre-press gaze latch; drag smoothing & no-snap-mid-drag; debounce/min-press/`maxHoldS` (default 60 s, cap <= 600 s); 2 s AB pause chord (`ReleaseAll`); binding conflict & delay validator.
11. **Safety (`7.11`):** Dedicated `RegisterHotKey` panic hotkey (`Ctrl+Alt+Shift+G`); 500 ms watchdog freeze / 3 s auto-pause + `ReleaseAll` + vision reload; 2 s off-screen or session-lock auto-pause; `ReleaseAll` on panic hook, injector `Drop`, exit, camera loss, switch disconnect; risky target second confirmation (`Close`, `Delete`, `Remove`, `Send`, `Submit`, `Uninstall`, `Format`, `Empty`); `<= 3 clicks/s` rate limit; Undo command.
12. **Snapping (`7.12`):** STA UIA worker (depth 8, ~1500 nodes, 150–300 ms cache, 120 ms budget, browser empty-tree hint); fixation-only lock (`dist + 0.002*area - type_bonus - 20_hysteresis`), `60..=160 px` radius, `1.5x` sticky hold.
13. **Magnifier (`7.13`):** 700 ms long fixation on 0 or >6 targets opens 2x–4x `BitBlt` lens (excluding lens HWND); exact coordinate un-projection; dwell/switch clicks and closes; Esc or look-away dismisses.
14. **On-Screen Keyboard (`7.14`):** QWERTY + symbols, latching modifiers (`Shift/Ctrl/Alt/Win`), shortcuts (`Copy/Paste/Undo/Alt+Tab/Esc/Enter`), 500 ms dwell fill, core word-frequency + bigram + user-word top-5 prediction, Unicode/VK `SendInput`, never takes focus.
15. **Windows Platform Details (`7.15`):** `PerMonitorV2` DPI awareness, physical virtual desktop, `dwExtraInfo` injection tag, `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` (+ `WS_EX_LAYERED | WS_EX_TRANSPARENT` for overlays), UIPI documentation, tray, single-instance, rotating logs without raw frames/biometrics.
16. **Interface (`7.16`):** First-run privacy notice & guide, mirrored Setup Coach + diagnostics, calibration heatmap, settings with live conflict warnings, large mode (>= 96 px targets), sounds.
17. **Packaging & Updates (`7.17`):** NSIS/MSI installer with WebView2 install mode, code signing, opt-in updater off by default.

---

## 8. Configuration & Profiles

JSON validated by `serde` in Rust (`gazedesk-core::config`) and `zod` in TypeScript (`src/lib/schemas.ts`), stored per profile in `%APPDATA%/GazeDesk/profiles/<name>/profile.json` alongside model JSON, calibration metadata, EAR baseline, and monitor layout signature (triggering a layout-mismatch prompt when displays change).

---

## 9. Testing & Simulation Strategy

1. **Core Unit & Property Tests (`gazedesk-core`):** Deterministic `FakeClock`, `FakeInjector`, `FakeElementProvider`, `FakeSwitchSource`, `FakeScreenInfo`; `proptest` verifying `ReleaseAll` and no-contradictory-actions across arbitrary failure/switch sequences.
2. **Gaze Simulator & Replay (`gazedesk-sim`, `tests/replay/data/`):** Synthetic landmark streams (noise, head drift, blinks), recorded landmark-only regression traces, >= 85% snapping benchmark, >= 95% long-blink / < 2% natural-blink target.
3. **Criterion Benchmarks:** Core pipeline latency << 16 ms (target < 1 ms).
4. **Frontend Tests (`vitest`):** Exact 5808-byte `frame_codec`, fake-video vision loop, Zod validation, UI rendering from mocked `engine_state`.
5. **Windows Integration Tests (`#[cfg(windows)]`):** `SendInput` accuracy at 100/125/150% DPI, `WS_EX_NOACTIVATE` / `WS_EX_TRANSPARENT` window styles, UIA smoke test, Raw Input device differentiation.

---

## 10. Roadmap (M0–M12 + Later)

- **M0:** Workspace scaffold, stub windows, capabilities, core traits/fakes, config/wire contracts, CI, `check.ps1`.
- **M1:** Risk spikes (WebView2 camera permission, anti-throttling, raw binary IPC, click-through overlays, non-activating windows, GNU `tauri-build`).
- **M2:** Vision window (camera, MediaPipe loop, `frame_codec`, `ingest_frame`, `landmark_probe`, watchdog).
- **M3:** Head pose, eye features, quality score, EAR state machine, position latching.
- **M4:** Core-timed calibration, Ridge/Kernel LOOCV gaze model, validation heatmap, profiles, quick correction.
- **M5:** OneEuro filter, deadzone, fixation, cursor controller, `SendInput`, DPI/multi-monitor, physical mouse override, 60 Hz engine thread (`timeBeginPeriod(1)`).
- **M6:** Dwell, blink trigger, 1/2-switch recognizers, presets, binding validator, safety, panic hotkey, watchdog.
- **M7:** Click-through overlays, docked selector, radial menu, modes, switch menu navigation, tray.
- **M8:** Multiple profiles, settings UI, bindings editor, setup coach, guarded online refit, drift hint.
- **M9:** UI Automation snapping worker, cache, scorer, hysteresis, highlight.
- **M10:** Magnifier screen capture (`BitBlt`), lens window, coordinate un-projection.
- **M11:** On-screen keyboard, latching modifiers, word/bigram prediction, shortcuts.
- **M12:** Crash handling (`ReleaseAll`), rotating logs, single instance, autostart, NSIS/MSI packaging, signing, first-run guide.
- **Later:** Native Rust tracking (`ort`), per-app profiles, offline voice commands, single-switch scanning keyboard, gaze-assisted physical mouse, vision-based fallback element detection, local fatigue reminders, opt-in updater.

---

## 11. Risks & Mitigations

- **WebView2 camera permissions / throttling:** Explicit permission handling + shown tiny window + `requestVideoFrameCallback` + anti-throttling flags + core watchdog + vision reload + later native `ort` fallback.
- **MediaPipe CPU cost:** GPU delegate with CPU fallback, configurable resolution, measured at M2.
- **WebView freeze while button held:** Core-owned 60 Hz engine, 500 ms/3 s watchdog, `ReleaseAll`, independent `RegisterHotKey` panic thread, `maxHoldS` cap.
- **Focus stealing / click-through quirks:** Win32 `SetWindowLongPtrW` (`WS_EX_NOACTIVATE`, `WS_EX_TOOLWINDOW`, `WS_EX_LAYERED`, `WS_EX_TRANSPARENT`), native layered overlay fallback if needed.
- **Webcam imprecision & head drift:** Snapping, magnifier, large UI, head-pose features, drift hint, quick 1-pt correction.
- **Accidental clicks / switch conflicts:** Fixation-only dwell, cooldowns, risky-target confirmation, rate limit, strict binding validator, 100 ms pre-press latching, tremor debounce/min-press.
- **UIA gaps / UIPI / SmartScreen:** Bounded UIA worker + browser empty-tree hint, documented UIPI + optional elevated launch, code signing + clear first-run privacy notice.

---

## 12. Glossary

- **Tauri / WebView2:** Desktop app shell pairing Rust backend with Microsoft Edge WebView2 frontend.
- **IPC / Capability:** Typed commands & events scoped per window via Tauri capability manifests + Rust label allowlists.
- **EAR:** Eye Aspect Ratio from eyelid landmarks measuring eye openness.
- **Fixation / Dwell:** Gaze remaining in a small dispersion window; selecting by holding gaze on a target.
- **Latching:** Sampling gaze from 100–150 ms before a blink or switch press to ignore action-induced eye movement.
- **Mirrored press / Chord:** Switch press/release directly driving mouse-down/mouse-up; both switches held together.
- **Raw Input / Low-level hook:** Identifying originating hardware device ID vs intercepting/swallowing keys globally.
- **UIA / UIPI:** Windows UI Automation accessibility tree; User Interface Privilege Isolation blocking injection into elevated windows.
