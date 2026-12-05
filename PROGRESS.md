# GazeDesk Implementation Progress (`PROGRESS.md`)

**Project Root:** `d:\Deep Proj\Anti_Gravity_Workspace\GazeDesk`
**Last Updated:** 2026-12-05
**Current Phase:** Wave 1b Complete (Milestone B) -> Ready for Wave 1c (Milestone C)

---

## Completed

### Wave 0 — Foundation, Contract Freeze, Docs & Scaffold (M0 + M1 Build/IPC Spikes)
- [x] **Repository & Tooling:** `.gitignore`, `.cargo/config.toml`, `Cargo.toml` (workspace frozen), `package.json` + `pnpm-workspace.yaml` + `pnpm-lock.yaml`, `tsconfig.json`, `vite.config.ts` (7-window multi-entry), `eslint.config.js`, `.github/workflows/ci.yml`, `tools/check.ps1`, `tools/copy-mediapipe-wasm.mjs`.
- [x] **Documentation:** `docs/PROJECT_IDEA.md` (complete 12-section project specification), `docs/decisions.md` (toolchain, `windres` space-in-path, `cdylib` PE export limit, raw binary `ingest_frame`, coordinate spaces, MediaPipe local assets, capability enforcement), `docs/hardware-checklist.md`, `packaging/installer.md`.
- [x] **`gazedesk-core` (Pure Logic Crate):** Zero `tauri`/`windows` dependencies verified by `cargo tree -p gazedesk-core --edges normal`. Implemented frozen `types.rs` (`#[serde(rename_all = "camelCase")]`), `clock.rs`, `traits.rs`, `frame_codec.rs` (5808-byte LE wire format + empty-face invariant), `config.rs` (defaults + full `validate()` reject & warn rules), `testkit.rs` fakes, frozen public API stubs for all 14 Wave 1 modules, and 8 passing unit tests.
- [x] **`gazedesk-platform` & `gazedesk-sim`:** Compilable trait stubs (`injector`, `uia`, `rawinput`, `hooks`, `hotkeys`, `dpi` with `PerMonitorV2`, `screens` with virtual desktop metrics, `window_styles`, `capture`, `timer` RAII guard) + `gazedesk-sim` generator/recorder/runner and Criterion `pipeline` bench stub.
- [x] **`src-tauri`:** `tauri.conf.json` (WebView2 CSP, `main` + tiny `vision` windows), `build.rs` (`AppManifest`), 7 role-scoped `capabilities/*.json`, `commands.rs` (`webview.label()` allowlists + `ingest_frame` raw binary body), `state.rs`, `windows.rs`, `tray.rs`, `profiles.rs`, panic/exit `ReleaseAll` guards, `SetProcessDpiAwarenessContext` at startup.
- [x] **Frontend (`src/`):** `lib/{schemas.ts, ipc.ts, stores.ts, theme.ts}`, `vision/{camera.ts, landmarker.ts, frame_codec.ts, watchdog.ts}`, `windows/{main, vision, calibration, overlay, selector, keyboard, magnifier}/*`, `assets/words.txt`, `public/mediapipe/` WASM runtime copied locally, and Vitest `frame_codec` + `ConfigSchema` tests.
- [x] **Last Green Check:** `powershell -NoProfile -ExecutionPolicy Bypass -File tools/check.ps1` exited `0` (32 Rust tests across workspace + 20 Vitest tests across 4 files + `cargo fmt` + `cargo clippy --all-targets -- -D warnings` + `tsc --noEmit` + `eslint` + `vite build`).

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

---

## Pending (By Wave & Milestone)

### Wave 1c (Sequential after Wave 1a + 1b)
- [ ] **Milestone C (`gazedesk-sim`, `tests/replay`, `tools/landmark_probe`):**
  - Implement synthetic gaze/blink/drift generator, landmark session recorder/replayer, regression thresholds (>= 85% snap, >= 95% long blink / < 2% natural blink misread), Criterion benchmark validation, `tests/replay/data/`, and `tools/landmark_probe`.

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
