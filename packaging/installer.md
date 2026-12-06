# GazeDesk Packaging & Distribution Notes

## Targets
- **Platform:** Windows 10 & Windows 11 (64-bit).
- **Installer formats:** Electron (`electron-builder`) NSIS (`.exe`) and WiX MSI (`.msi`), bundling `dist/`, `dist-electron/`, MediaPipe WASM (`public/mediapipe/`), MediaPipe model (`public/models/face_landmarker.task`), `src/assets/words.txt`, and unpacked native addon `dist-electron/native/gazedesk_native.node`.
- **Zero CDN policy:** All JS, CSS, fonts, WASM (`public/mediapipe/`), MediaPipe model (`public/models/face_landmarker.task`), and word-frequency list (`src/assets/words.txt`) are bundled directly into the app (`gazedesk://` custom protocol).

## Packaging Command
```powershell
pnpm.cmd run package:win
```
Output installers are written to `release/`.

## Code Signing & SmartScreen
- GazeDesk injects OS mouse/keyboard input (`SendInput`) and installs optional low-level hooks (`WH_KEYBOARD_LL` / `WH_MOUSE_LL`). Unsigned executables frequently trigger Windows SmartScreen or AV heuristics.
- Sign both `GazeDesk.exe` and the NSIS/MSI installer using an Authenticode EV/OV certificate (`signtool.exe` / Azure Trusted Signing) before public release.

## UIPI & Optional Elevated Launch
- Windows UIPI blocks `SendInput` from normal-integrity processes into elevated (Administrator / UAC) windows.
- Document this clearly in the Settings/First-Run notice. Provide an optional "Restart as Administrator" / elevated task-scheduler launch for users who need to control admin tools (never attempt to bypass Secure Desktop / UAC prompts).
