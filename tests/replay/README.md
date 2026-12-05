# GazeDesk Landmark-Only Replay Sessions (`tests/replay/`)

This directory stores deterministic synthetic and recorded **landmark-only** sessions replayed by `crates/gazedesk-sim`.

## Privacy & Data Invariant
- **NEVER commit camera images, video frames, or raw RGB/JPEG buffers.**
- All session files contain only `SessionMetadata`, UI Automation `ClickTarget` descriptors, `SwitchEvent` traces, and `LandmarkFrame` coordinate streams (478 normalized 3D landmarks + optional 4x4 transformation matrix).

## Schema (`RecordedSession`)
- `metadata`: `{ version, name, description, fps, screenRect, landmarksOnly, startCalibrationAt }`
- `targets`: Desktop UI targets (`Button`, `MenuItem`, `Hyperlink`, `CheckBox`, `TabItem`, `Other` containers).
- `switchEvents`: Scripted adaptive switch edges (`A` / `B`, `down: true | false`).
- `frames`: Time-ordered `LandmarkFrame` records (`tRecv`, `captureLagMs`, `faceFound`, `landmarks[1434]`, `transform[16]`).

## Sample Sessions (`tests/replay/data/`)
1. `calibration_and_snap_session.json` — 9-point calibration + 5-point validation + multi-target UIA snapping with dwell and Switch A activation.
2. `blink_and_drift_session.json` — 9-point calibration + natural blinks (`<300 ms`), deliberate long blinks (`800 ms`), resting closure (`>1500 ms`), and gradual head/pose/scale drift triggering `driftHint`.
