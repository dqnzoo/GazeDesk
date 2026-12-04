# GazeDesk Implementation Progress (`PROGRESS.md`)

**Project Root:** `d:\Deep Proj\Anti_Gravity_Workspace\GazeDesk`
**Last Updated:** 2026-12-04
**Current Phase:** Wave 0 Complete -> Ready for Wave 1a (Milestones A, D, E)

---

## Completed

### Wave 0 — Foundation, Contract Freeze, Docs & Scaffold (M0 + M1 Build/IPC Spikes)
- [x] **Repository & Tooling:** `.gitignore`, `.cargo/config.toml`, `Cargo.toml` (workspace frozen), `package.json` + `pnpm-workspace.yaml` + `pnpm-lock.yaml`, `tsconfig.json`, `vite.config.ts` (7-window multi-entry), `eslint.config.js`, `.github/workflows/ci.yml`, `tools/check.ps1`, `tools/copy-mediapipe-wasm.mjs`.
- [x] **Documentation:** `docs/PROJECT_IDEA.md` (complete 12-section project specification), `docs/decisions.md` (toolchain, `windres` space-in-path, `cdylib` PE export limit, raw binary `ingest_frame`, coordinate spaces, MediaPipe local assets, capability enforcement), `docs/hardware-checklist.md`, `packaging/installer.md`.
- [x] **`gazedesk-core` (Pure Logic Crate):** Zero `tauri`/`windows` dependencies verified by `cargo tree -p gazedesk-core --edges normal`. Implemented frozen `types.rs` (`#[serde(rename_all = "camelCase")]`), `clock.rs`, `traits.rs`, `frame_codec.rs` (5808-byte LE wire format + empty-face invariant), `config.rs` (defaults + full `validate()` reject & warn rules), `testkit.rs` fakes, frozen public API stubs for all 14 Wave 1 modules, and 8 passing unit tests.
- [x] **`gazedesk-platform` & `gazedesk-sim`:** Compilable trait stubs (`injector`, `uia`, `rawinput`, `hooks`, `hotkeys`, `dpi` with `PerMonitorV2`, `screens` with virtual desktop metrics, `window_styles`, `capture`, `timer` RAII guard) + `gazedesk-sim` generator/recorder/runner and Criterion `pipeline` bench stub.
- [x] **`src-tauri`:** `tauri.conf.json` (WebView2 CSP, `main` + tiny `vision` windows), `build.rs` (`AppManifest`), 7 role-scoped `capabilities/*.json`, `commands.rs` (`webview.label()` allowlists + `ingest_frame` raw binary body), `state.rs`, `windows.rs`, `tray.rs`, `profiles.rs`, panic/exit `ReleaseAll` guards, `SetProcessDpiAwarenessContext` at startup.
- [x] **Frontend (`src/`):** `lib/{schemas.ts, ipc.ts, stores.ts, theme.ts}`, `vision/{camera.ts, landmarker.ts, frame_codec.ts, watchdog.ts}`, `windows/{main, vision, calibration, overlay, selector, keyboard, magnifier}/*`, `assets/words.txt`, `public/mediapipe/` WASM runtime copied locally, and Vitest `frame_codec` + `ConfigSchema` tests.
- [x] **Last Green Check:** `powershell -NoProfile -ExecutionPolicy Bypass -File tools/check.ps1` exited `0` (8 Rust unit tests + 3 Vitest tests + `cargo fmt` + `cargo clippy -- -D warnings` + `tsc --noEmit` + `eslint` + `vite build`).

---

## Pending (By Wave & Milestone)

### Wave 1a (Parallel: Milestones A, D, E)
- [ ] **Milestone A (`gazedesk-core` Vision, Features, Blinks, Calibration, Model, Adaptation, Filtering):**
  - Implement `features.rs`, `blink.rs`, `calibration.rs`, `model.rs`, `adapt.rs`, `filters.rs`, `fixation.rs` + `crates/gazedesk-core/tests/vision_pipeline.rs`.
- [ ] **Milestone D (`gazedesk-platform` & `src-tauri` Windows Runtime):**
  - Implement Win32 `SendInput`, STA UIA worker + cache, Raw Input device IDs & switch capture, `WH_KEYBOARD_LL`/`WH_MOUSE_LL` hooks, dedicated `RegisterHotKey` panic thread, `SetWindowLongPtrW`, `BitBlt` capture, 60 Hz engine thread, watchdog reload, and `crates/gazedesk-platform/tests/windows_platform.rs`.
- [ ] **Milestone E (React/TS Vision & UI Windows):**
  - Complete `camera.ts` retry & `landmarker.ts` preview relay, full `main` Setup Coach / Calibration Heatmap / Bindings Editor / Profile Manager, `calibration`, `overlay`, `selector` (radial menu + switch highlight), `keyboard` (prediction + 500 ms dwell fill), `magnifier`, and Vitest suites in `src/__tests__/`.

### Wave 1b (Sequential after Milestone A)
- [ ] **Milestone B (`gazedesk-core` Interaction Engine, Switches, Safety, Snapping, Keyboard Prediction):**
  - Implement `engine.rs`, `dwell.rs`, `modes.rs`, `switches.rs`, `safety.rs`, `snap.rs`, `keyboard_predict.rs` + `proptest` safety invariants in `crates/gazedesk-core/tests/interaction_safety.rs`.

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
