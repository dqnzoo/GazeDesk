# GazeDesk Manual Hardware & Environment Checklist

Use this checklist before tagging releases or signing off `[Manual check]` items from `docs/PROJECT_IDEA.md`.

## 1. Camera & Lighting
- [ ] Laptop built-in webcam (720p/1080p) streams at 30 fps (`1280x720`) in `vision` window.
- [ ] External USB 1080p webcam streams cleanly and switches via `camera.deviceId`.
- [ ] Unplugging USB camera mid-session triggers `CameraEvent::Lost`, pauses engine, emits `ReleaseAll`, and auto-recovers within 2 s of replug.
- [ ] Setup Coach detects and explains: too dark (`Light`), too far/close (`Distance`), head turned (`Angle`), eyes occluded (`EyesHidden`), glasses glare (`Glare`).
- [ ] Verify under dim room lighting and with prescription/reading glasses.

## 2. Adaptive Switches & Input Devices
- [ ] USB dual-pedal foot switch or 2-port adaptive switch (`F13` / `F14` or mapped keys).
- [ ] Switch capture wizard (`start_switch_capture`) identifies distinct Raw Input device handles (`deviceId`) while normal keyboard continues typing normally.
- [ ] Both presets verified:
  - [ ] `one_button`: mirrored press acts in current mode; selector dwell chooses modes.
  - [ ] `action_command`: Switch A acts in current mode; Switch B tap cycles mode, long press opens menu, double tap toggles snapping.
- [ ] 20 drag-and-drop tasks with real switch achieve >= 90% success without dropping mid-drag.
- [ ] 2-second A+B chord triggers `ReleaseAll` and toggles pause.
- [ ] Panic hotkey (`Ctrl+Alt+Shift+G`) works even when WebView is frozen/unfocused and emits `ReleaseAll`.

## 3. Multi-Monitor & High-DPI Scaling
- [ ] Primary monitor at 100%, 125%, and 150% DPI scaling: `SendInput` lands on exact physical pixel.
- [ ] Secondary monitor positioned left/above primary (negative virtual desktop coordinates): cursor, overlay, calibration, and magnifier map accurately.
- [ ] Switching monitor layout triggers `layoutMismatch` alert when loading older profile.
- [ ] Overlay click-through (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`) passes mouse clicks through on Windows 10 and Windows 11.
- [ ] `selector`, `keyboard`, and `magnifier` never steal focus from foreground target window (`WS_EX_NOACTIVATE`).

## 4. Real-User Endurance & Safety
- [ ] Calibration accuracy < 120 px median error at 1920x1080 (~60 cm).
- [ ] 10 minutes of normal reading/browsing produces < 1 false click in dwell mode.
- [ ] Physical mouse movement beyond tolerance freezes gaze cursor for 2 s immediately.
- [ ] Risky targets (`Close`, `Delete`, `Send`, `Submit`, etc.) require second confirmation when `confirmRisky` is enabled.
- [ ] Steady-state resource usage < 25% CPU and < 350 MB RAM across Rust + WebView2 processes.
