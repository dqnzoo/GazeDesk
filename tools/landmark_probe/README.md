# MediaPipe 478-Landmark Probe (`tools/landmark_probe/`)

Self-contained verification tools for the MediaPipe FaceLandmarker 478-landmark indices used by `crates/gazedesk-core/src/features.rs` and `crates/gazedesk-core/src/blink.rs`.

## Verified Indices

| Group | Indices | Purpose |
|---|---|---|
| Left Eye Corners | `33` (outer), `133` (inner) | Eye-width normalization & eye-axis rotation |
| Left Eye EAR | `[33, 160, 158, 133, 153, 144]` | `EAR = (\|p2-p6\| + \|p3-p5\|) / (2 * \|p1-p4\|)` |
| Left Iris | `468` (center), `468..=472` (ring) | Eye-axis-rotated iris offset `[ox, oy]` |
| Right Eye Corners | `362` (inner), `263` (outer) | Eye-width normalization & eye-axis rotation |
| Right Eye EAR | `[362, 385, 387, 263, 373, 380]` | `EAR = (\|p2-p6\| + \|p3-p5\|) / (2 * \|p1-p4\|)` |
| Right Iris | `473` (center), `473..=477` (ring) | Eye-axis-rotated iris offset `[ox, oy]` |
| PnP Head Pose | `[1, 152, 33, 263, 61, 291]` | Nose tip, chin, outer eye corners, mouth corners |

## Usage

### 1. Offline Rust/Core Index Cross-Check (Node, zero extra packages)
```powershell
node tools/landmark_probe/probe.mjs
```

### 2. Interactive Visual Probe (Browser / Vite Dev Server)
Open `tools/landmark_probe/index.html` (or serve the repo root via static HTTP server) to inspect the 478-landmark geometry, simulate EAR/iris offsets, or attach local `/mediapipe/` + `/models/face_landmarker.task` with a webcam to verify live MediaPipe indices match `gazedesk-core`.
