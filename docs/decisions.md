# GazeDesk Architecture & Implementation Decisions (`decisions.md`)

All deviations from `GazeDesk_Tauri_Implementation_Spec.docx`, verified dependency versions, and M1/Wave 0 spike findings are recorded here with dates and rationale.

---

## 2026-12-04 — Wave 0: Host Toolchain, `tauri-build`, and GNU Linking Spikes

### 1. Rust `x86_64-pc-windows-gnu` + WinLibs 64-bit MinGW-w64 (Deviation from `.docx` §3.1/§3.4 MSVC)
- **Context:** The host Windows machine has `rustc 1.100.1` / `cargo 1.100.1` (`stable-x86_64-pc-windows-gnu`) and no Visual Studio C++ Build Tools / Windows Kits installed.
- **Findings:**
  - `C:\MinGW\bin` on this host is 32-bit MinGW.org GCC 6.3.0, which breaks 64-bit GNU linking.
  - Rustup's `self-contained\dlltool.exe` fails on `parking_lot_core` / `getrandom` (`raw-dylib` import-lib generation) with `CreateProcess` because `as.exe` is absent from `self-contained`, and `self-contained\x86_64-w64-mingw32-gcc.exe` is linker-only (`GCC-WARNING.txt`).
  - Installing 64-bit WinLibs MinGW-w64 MSVCRT (`BrechtSanders.WinLibs.POSIX.MSVCRT` 16.2.0 / GCC 16.2.0) and prepending its `mingw64\bin` ahead of `self-contained` (while stripping `C:\MinGW\bin`) provides working 64-bit `x86_64-w64-mingw32-gcc.exe`, `as.exe`, `dlltool.exe`, and `windres.exe`.
- **Decision:** `tools/check.ps1` automatically strips `C:\MinGW\bin`, prepends `~/.cargo/bin`, WinLibs `mingw64\bin`, and `self-contained`, and sets `CC_x86_64_pc_windows_gnu = "x86_64-w64-mingw32-gcc.exe"`.

### 2. `tauri-build` / `windres.exe` Space-in-Path & PE Export Limit Spike
- **Findings:**
  1. `tauri-winres` / `embed-resource` invokes GNU `windres.exe` passing `--include-dir <OUT_DIR>` unquoted to `cc1.exe`. Because the repository path `D:\Deep Proj\Anti_Gravity_Workspace\GazeDesk` contains a space, `cc1.exe` fails with `No such file or directory`.
     - **Mitigation:** `tools/check.ps1` sets `CARGO_TARGET_DIR = "$env:LOCALAPPDATA\GazeDesk\target"` whenever the repository path contains a space and `CARGO_TARGET_DIR` is not already set.
  2. `tauri-build` `2.8.0` requires `src-tauri/icons/icon.ico` unconditionally when generating Windows resources. Added minimal valid `src-tauri/icons/{icon.ico, icon.png, 32x32.png}`.
  3. `src-tauri/Cargo.toml` with `crate-type = ["staticlib", "cdylib", "rlib"]` triggers GNU `ld.exe: error: export ordinal too large: 106684` (Windows PE/COFF DLLs cap exports at 65,535 symbols).
     - **Mitigation:** GazeDesk targets desktop Windows only, so `src-tauri/Cargo.toml` sets `crate-type = ["rlib"]`.
  4. `src-tauri/src/main.rs` calls `gazedesk_platform::dpi::enable_per_monitor_dpi_awareness()` (`SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)`) as its very first operation before Tauri initializes WebView2/windows, rather than relying solely on embedded manifest merging.

### 3. `ingest_frame` Raw Binary IPC Spike
- **Finding:** `tauri::ipc::Request<'_>` with `tauri::ipc::InvokeBody::Raw(Vec<u8>)` compiles cleanly on `tauri 2.13.0` (`src-tauri/src/commands.rs`), receiving the exact 5808-byte `Uint8Array` sent via `invoke('ingest_frame', bytes)` from `@tauri-apps/api@2.13.0`.
- **Decision:** Use raw binary `InvokeBody::Raw` directly (no base64 fallback required).

### 4. Coordinate Spaces & Mirroring
- **Image Space:** Normalized `0.0..=1.0` in camera frame, **unmirrored** in `LandmarkFrame` and `Observation`. Mirroring is applied strictly visually inside the Setup Coach preview.
- **Screen Space:** **Physical pixels** on the Windows virtual desktop (including negative coordinates for monitors left/above primary). Converted exclusively in `gazedesk-platform::screens`. Tauri window placement MUST use physical pixels.

### 5. `camelCase` IPC Contracts & Validation Parity
- All shared Rust IPC and Config types derive `#[serde(rename_all = "camelCase")]` (with `SwitchInputs` explicitly renaming `A` / `B`, and `SwitchPreset` / `SwitchGesture` using `snake_case` to match `.docx` §8), mirrored field-for-field by Zod schemas in `src/lib/schemas.ts`.
- Verified bit-for-bit 5808-byte LE `LandmarkFrame` compatibility (including empty-face zero-payload round-trip `decode(encode(f)) == f`) across both Rust unit tests (`gazedesk-core`) and Vitest (`src/__tests__/frame_codec.test.ts`).

### 6. MediaPipe Local Assets & WebView2 CSP
- **Verified Versions:** `@mediapipe/tasks-vision@0.10.22-rc.20250304`, `tauri@2.13.0`, `tauri-build@2.8.0`, `@tauri-apps/api@2.13.0`, `windows@0.61.3`, `nalgebra@0.33.3`, `proptest@1.12.0`, `criterion@0.5.1`, `zod@3.24.2`, `zustand@5.0.3`.
- **Local Assets:** `tools/copy-mediapipe-wasm.mjs` (`pnpm.cmd run setup:mediapipe`) copies WASM files from `node_modules/@mediapipe/tasks-vision/wasm/` into `public/mediapipe/`.
- **Offline Model Handling:** `public/models/face_landmarker.task` (~4 MB) is loaded locally by `src/vision/landmarker.ts`; if absent, `landmarker.ts` emits `CameraEvent { kind: "modelMissing", ... }` without breaking `vite build` or `vitest run`.
- **CSP:** `"default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self' blob:; connect-src 'self' blob:; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'"`.

### 7. Defense-in-Depth Capability Enforcement
- Every command is enforced at two layers:
  1. Build-time/runtime capability manifests (`tauri_build::AppManifest` in `src-tauri/build.rs` + `src-tauri/capabilities/{main,vision,calibration,overlay,selector,keyboard,magnifier}.json`).
  2. Explicit `ensure_allowed_window(&webview, &[...])` runtime checks in `src-tauri/src/commands.rs`.

### 8. Remaining M1 Hardware Spikes (Scheduled in Wave 1a / Milestone D & E)
- WebView2 `getUserMedia` camera permission handling, background anti-throttling flags on tiny shown `vision` window, `WS_EX_NOACTIVATE`/`WS_EX_TRANSPARENT` click-through verification on Windows 10/11, and empirical 478-landmark probe verification (`tools/landmark_probe`) remain to be verified against live camera/desktop in Wave 1a/1c.

---

## 2026-12-05 — Wave 1a: Windows Runtime & Platform Implementation Notes

### 9. `windows 0.61.3` Win32 Wrapper & Non-Blocking Hook Channel Findings
- **Window Proc Trampolines:** In `windows 0.61.3`, `DefWindowProcW` is a safe Rust wrapper rather than an `extern "system" fn`, so `WNDCLASSEXW::lpfnWndProc` uses thin `unsafe extern "system" fn` trampolines in `rawinput.rs`.
- **Non-Blocking Low-Level Hooks (`hooks.rs`):** `gazedesk-platform` stays dependency-lean using `std::sync::mpsc::sync_channel::try_send` paired with atomic `SwallowRules` so `WH_KEYBOARD_LL`/`WH_MOUSE_LL` callbacks never allocate or block.
- **Non-Interactive Session Behavior (`tests/windows_platform.rs`, `capture.rs`):** On locked or headless test sessions without an interactive desktop, `GetCursorPos` and `BitBlt(GetDC(None), ...)` can return `ERROR_ACCESS_DENIED` (`0x80070005`) or `ERROR_INVALID_HANDLE` (`0x80070006`). `capture.rs` falls back from `SRCCOPY | CAPTUREBLT` to `SRCCOPY`, and `windows_platform.rs` handles session-detached errors cleanly while verifying full success paths when an interactive desktop is attached.
- **Session-Lock Notification (`WTSRegisterSessionNotification`):** `src-tauri/Cargo.toml` does not enable `Win32_System_RemoteDesktop` in `windows` features; deferred `WTSRegisterSessionNotification` wiring unless that feature is added, while preserving panic hotkey, watchdog, off-screen auto-pause, and exit `ReleaseAll` guarantees.
- **Missing Model Resilience (`landmarker.ts`):** When `public/models/face_landmarker.task` is absent (or served as `text/html` SPA fallback in Vite dev/preview), `landmarker.ts` emits `CameraEvent { kind: "modelMissing" }` cleanly so offline builds and tests pass without needing the 4 MB model binary committed.
