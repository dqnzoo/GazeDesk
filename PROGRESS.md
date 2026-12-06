# GazeDesk Implementation Progress (`PROGRESS.md`)

**Project Root:** `d:\Deep Proj\Anti_Gravity_Workspace\GazeDesk`
**Last Updated:** 2026-12-06
**Current Phase:** Complete — All Milestones (Wave 0–1c) & Gate 1/Gate 2 Verification Passed

---

## Completed

### Wave 0 — Foundation, Contract Freeze, Docs & Scaffold (M0 + M1 Build/IPC Spikes)
- [x] **Repository & Tooling:** `.gitignore`, `.cargo/config.toml`, `Cargo.toml` (workspace frozen), `package.json` + `pnpm-workspace.yaml` + `pnpm-lock.yaml`, `tsconfig.json`, `vite.config.ts` (7-window multi-entry), `eslint.config.js`, `.github/workflows/ci.yml`, `tools/check.ps1`, `tools/copy-mediapipe-wasm.mjs`.
- [x] **Documentation:** `docs/PROJECT_IDEA.md` (complete 12-section project specification), `docs/decisions.md` (toolchain, `windres` space-in-path, `cdylib` PE export limit, raw binary `ingest_frame`, coordinate spaces, MediaPipe local assets, capability enforcement), `docs/hardware-checklist.md`, `packaging/installer.md`.
- [x] **`gazedesk-core` (Pure Logic Crate):** Zero `tauri`/`windows` dependencies verified by `cargo tree -p gazedesk-core --edges normal`. Implemented frozen `types.rs` (`#[serde(rename_all = "camelCase")]`), `clock.rs`, `traits.rs`, `frame_codec.rs` (5808-byte LE wire format + empty-face invariant), `config.rs` (defaults + full `validate()` reject & warn rules), `testkit.rs` fakes, frozen public API stubs for all 14 Wave 1 modules, and 8 passing unit tests.
- [x] **`gazedesk-platform` & `gazedesk-sim`:** Compilable trait stubs (`injector`, `uia`, `rawinput`, `hooks`, `hotkeys`, `dpi` with `PerMonitorV2`, `screens` with virtual desktop metrics, `window_styles`, `capture`, `timer` RAII guard) + `gazedesk-sim` generator/recorder/runner and Criterion `pipeline` bench stub.
- [x] **`src-tauri`:** `tauri.conf.json` (WebView2 CSP, `main` + tiny `vision` windows), `build.rs` (`AppManifest`), 7 role-scoped `capabilities/*.json`, `commands.rs` (`webview.label()` allowlists + `ingest_frame` raw binary body), `state.rs`, `windows.rs`, `tray.rs`, `profiles.rs`, panic/exit `ReleaseAll` guards, `SetProcessDpiAwarenessContext` at startup.
- [x] **Frontend (`src/`):** `lib/{schemas.ts, ipc.ts, stores.ts, theme.ts}`, `vision/{camera.ts, landmarker.ts, frame_codec.ts, watchdog.ts}`, `windows/{main, vision, calibration, overlay, selector, keyboard, magnifier}/*`, `assets/words.txt`, `public/mediapipe/` WASM runtime copied locally, and Vitest `frame_codec` + `ConfigSchema` tests.
- [x] **Last Green Check:** `powershell -NoProfile -ExecutionPolicy Bypass -File tools/check.ps1` exited `0` (44 Rust tests across workspace + 23 Vitest tests across 4 files + `cargo fmt` + `cargo clippy --all-targets -- -D warnings` + `tsc --noEmit` + `eslint` + `vite build`).

### Wave 1a — Parallel Core Vision, Windows Runtime, and UI Implementation
- [x] **Milestone A (`gazedesk-core` Vision, Features, Blinks, Calibration, Model, Adaptation, Filtering):**
  - Implemented `features.rs` (4x4 decomposition + PnP fallback, rotated iris offset, EAR, invalid-eye fallback, 15-element feature vector, quality diagnostics), `blink.rs` (10 s rolling median baseline, hysteresis 0.60/0.75, natural/long/double/wink + 500 ms gaze ring buffer latch), `calibration.rs` (4/9/13-pt patterns, 2.5 MAD outlier filter, 5-pt seeded validation + regional heatmap, quick 1-pt bias), `model.rs` (`GazeModel` + LOOCV across Ridge poly-2, Interaction Ridge, RBF Kernel Ridge, Mahalanobis confidence, JSON round-trip), `adapt.rs` (200-sample buffer, >= 60 s guarded refit <= 10% degradation, drift detector), `filters.rs` (`OneEuro` + deadzone), `fixation.rs` (I-DT), and 6 integration tests in `crates/gazedesk-core/tests/vision_pipeline.rs`.
- [x] **Milestone D (`gazedesk-platform` & `src-tauri` Windows Runtime):**
  - Implemented `injector.rs` (`SendInput` virtual desktop 0..65535 + negative coords, `dwExtraInfo`, `Drop -> ReleaseAll`), `uia.rs` (STA COM UIA worker, depth 8 / 1500 nodes, 120 ms budget, 200 ms cache, `browser_a11y_empty`), `rawinput.rs` (device IDs + switch capture), `hooks.rs` (`WH_KEYBOARD_LL`/`WH_MOUSE_LL` bounded non-blocking channel), `hotkeys.rs` (`RegisterHotKey` panic thread), `dpi.rs`, `screens.rs`, `window_styles.rs`, `capture.rs` (`BitBlt` + `WDA_EXCLUDEFROMCAPTURE`), `timer.rs` (`timeBeginPeriod(1)`), 6 `#[cfg(windows)]` integration tests in `crates/gazedesk-platform/tests/windows_platform.rs`, and full `src-tauri` 60 Hz runtime (`commands.rs` allowlists, `windows.rs`, `tray.rs`, `profiles.rs`, panic/exit `ReleaseAll`, watchdog reload).
- [x] **Milestone E (React/TS Vision & UI Windows):**
  - Completed `src/lib/{schemas, ipc, stores, theme}.ts`, `src/vision/{camera, landmarker, frame_codec, watchdog}.ts`, `src/assets/words.txt`, all 7 windows (`main` w/ Setup Coach / Calibration Heatmap / Bindings Editor / Profiles, `vision`, `calibration`, click-through `overlay`, `selector` w/ radial menu, `keyboard` w/ 5-word prediction & 500 ms dwell fill, `magnifier` lens), and 20 passing Vitest tests across `src/__tests__/`.

### Wave 1b — Interaction Engine, Switches, Safety, Snapping & Keyboard Prediction
- [x] **Milestone B (`gazedesk-core` Interaction Engine, Switches, Safety, Snapping, Keyboard Prediction):**
  - Implemented `dwell.rs` (`Idle->Armed->Dwelling->Fire->Cooldown`, 30 s dwell drag, top/bottom third gaze scroll, 600 ms blink suppression), `modes.rs` (one-shot vs locked, 1500 ms radial menu, switch menu nav), `switches.rs` (4 presets, 6 gestures, auto-repeat ignore, `GetDoubleClickTime` latch, 500 ms ring buffer 100 ms pre-press latch, `maxHoldS` auto-release, 2 s `AB` chord), `safety.rs` (`<= 3 clicks/s` rate limit, risky target two-step confirmation, action sanitization), `snap.rs` (fixation-only scorer + `1.5x` sticky hysteresis), `keyboard_predict.rs` (`words.txt` + bigrams + user-learned top-5), `engine.rs` (full 60 Hz tick loop, physical mouse 2 s freeze, low confidence freeze, watchdog, off-screen auto-pause, magnifier un-projection, `undo_last`), and 8 tests including `proptest` invariants in `crates/gazedesk-core/tests/interaction_safety.rs`.

### Wave 1c — Simulation, Replay & Benchmarks
- [x] **Milestone C (`gazedesk-sim`, `tests/replay`, `tools/landmark_probe`):**
  - Implemented synthetic 478-landmark gaze/head-pose/blink/drift generator (`generator.rs`), landmark-only JSON & 5808-byte wire sequence recorder/replayer (`recorder.rs`), full `InteractionEngine` simulation runner (`runner.rs`), regression suite (`crates/gazedesk-sim/tests/sim_regression.rs`: 100.0% snapping accuracy >= 85%, 100.0% long-blink recall >= 95%, 0.00% natural-blink misread < 2%, drift recovery & >10% bad-refit rejection, scripted 2-switch + typing), Criterion benchmark (`benches/pipeline.rs`: ~2.85 µs `interaction_engine_tick`, ~4.39 µs full decode+tick), sample replay fixtures (`tests/replay/data/*.json`), and 478-landmark probe (`tools/landmark_probe/`).

### Gate 1 & Gate 2 Hardening & Verification
- [x] **Core, Runtime & UI Hardening:** Resolved all Gate 2 reviewer and empirical challenger findings (`predict_unclamped` off-screen 2 s auto-pause, `DwellTracker` 30 s drag timeout preservation across freezes, mode-change-safe `MouseCurrentUp`, finite failed calibration error, `MouseButtons` double-click freeze, single `engine.tick()` action execution, `magnifier` core routing & 2x lens sizing, `selector` docked/radial sizing, `Undo` core routing, calibration `model_from_json` + `ear_baseline` persistence, physical-to-CSS coordinate mapping in `overlay`/`calibration` with read-only `core:window:allow-inner-position`/`allow-scale-factor` ACLs) with dedicated Rust & Vitest regression tests.
- [x] **Gate 1 & Gate 2:** Canonical `tools/check.ps1`, Criterion pipeline benchmark (`< 5 µs` core frame budget), `gazedesk-sim` regression thresholds, cold-start reviewer audits, and empirical safety/boundary challenger probes all passed.
- [x] **Offline Model & Release Smoke Check:** Downloaded official MediaPipe `public/models/face_landmarker.task` (`3,758,596` bytes), bundled into `dist/models/face_landmarker.task` via `pnpm.cmd run build` / `tools/check.ps1`, built release `gazedesk.exe` (`25,913,420` bytes) via `cargo build --release -p gazedesk`, and verified 4 s process launch smoke check + 6 live Win32 `windows_platform` tests on host (`\\.\DISPLAY1` 1920x1080, `Integrated Webcam` `OK`).
- [x] **Release Runtime, Overlay & Input Safety Fixes:** Added `custom-protocol` default feature in `src-tauri/Cargo.toml` (embedding `dist/` into `gazedesk.exe`, `35,003,482` bytes), added bundle/tray icon wiring, gated `overlay` visibility & `SwallowRules` on `!paused` + protected OS control keys (`Win`, `Alt`, `Ctrl`, `Shift`, `Tab`, `Esc`, `F4`, `Del`), paused uncalibrated initial startup, exited cleanly on `main` close when paused, and added `get_engine_state`/`quit_app` + `Exit` button in `MainApp`.
- [x] **Deadlock & Offline Model Asset Fixes:** Converted `commands.rs` window/lock handlers to `async fn` + `spawn_blocking` and `tray.rs` menu actions to `spawn_blocking` (eliminating Tauri v2 main-thread `CreateWebview` deadlocks on `Resume`/`Calibration`), switched `landmarker.ts` to fetch `face_landmarker.task` via `modelAssetBuffer` + HTML-document sniffing (bypassing Tauri's `.task -> text/html` MIME fallback), and added `public/favicon.ico`. Verified live UIA button clicks (`Resume` -> `Pause` -> `Exit`) and `tools/check.ps1` pass.

---

## Pending (By Wave & Milestone)

- *(None — all M0–M12 software milestones, offline MediaPipe WASM/model bundling, release build, docs, tests, and local atomic commits are complete. Remaining manual interactive human checks with live webcam gaze, adaptive switches, and multi-monitor scaling are documented in `docs/hardware-checklist.md`.)*

---

## Resumption Instructions
1. Ensure working directory is `d:\Deep Proj\Anti_Gravity_Workspace\GazeDesk`.
2. Run verification anytime via:
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File tools/check.ps1
   ```
   (`tools/check.ps1` automatically configures PATH for Cargo, WinLibs 64-bit MinGW-w64, strips 32-bit `C:\MinGW\bin`, and sets `CARGO_TARGET_DIR` to `%LOCALAPPDATA%\GazeDesk\target` to avoid GNU `windres.exe` space-in-path issues).
3. Always use `pnpm.cmd` instead of `pnpm` in PowerShell.
4. Keep `crates/gazedesk-core` free of `tauri` and `windows` dependencies and preserve frozen Wave 0 IPC/config contracts.
