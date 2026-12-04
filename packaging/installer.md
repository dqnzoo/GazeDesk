# GazeDesk Packaging & Distribution Notes

## Targets
- **Platform:** Windows 10 & Windows 11 (64-bit).
- **Installer formats:** Tauri v2 NSIS (`.exe`) and/or WiX MSI (`.msi`), target bundle size **< 60 MB** including bundled `@mediapipe/tasks-vision` WASM runtime and `public/models/face_landmarker.task` (~4 MB).
- **Zero CDN policy:** All JS, CSS, fonts, WASM (`public/mediapipe/`), MediaPipe model (`public/models/face_landmarker.task`), and word-frequency list (`src/assets/words.txt`) are bundled directly into the app.

## WebView2 Runtime Mode
Configure `bundle.windows.webviewInstallMode` in `src-tauri/tauri.conf.json`:
- **Recommended default:** `downloadBootstrapper` (small installer, installs WebView2 on Windows 10 if absent; Windows 11 ships WebView2 out of the box).
- **Air-gapped / offline distribution:** `offlineInstaller` (embeds the Microsoft Edge WebView2 Evergreen Standalone Installer; increases installer size above 60 MB).
- **Embed bootstrapper:** `embedBootstrapper`.

## Code Signing & SmartScreen
- GazeDesk injects OS mouse/keyboard input (`SendInput`) and installs optional low-level hooks (`WH_KEYBOARD_LL` / `WH_MOUSE_LL`). Unsigned executables frequently trigger Windows SmartScreen or AV heuristics.
- Sign both `gazedesk.exe` and the NSIS/MSI installer using an Authenticode EV/OV certificate (`signtool.exe` / Azure Trusted Signing) before public release.

## UIPI & Optional Elevated Launch
- Windows UIPI blocks `SendInput` from normal-integrity processes into elevated (Administrator / UAC) windows.
- Document this clearly in the Settings/First-Run notice. Provide an optional "Restart as Administrator" / elevated task-scheduler launch for users who need to control admin tools (never attempt to bypass Secure Desktop / UAC prompts).

## Optional Updater
- `tauri-plugin-updater` is **not enabled** in v1 default builds and MUST remain opt-in and off by default if added later, contacting only the configured signed update endpoint without sending camera or telemetry data.
