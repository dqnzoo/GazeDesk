use thiserror::Error;

use crate::types::{LandmarkFrame, FRAME_WIRE_LEN, FRAME_WIRE_VERSION, LANDMARK_FLOATS};

const FLAG_FACE_FOUND: u8 = 0b0000_0001;
const FLAG_TRANSFORM_PRESENT: u8 = 0b0000_0010;
const OFFSET_VERSION: usize = 0;
const OFFSET_FLAGS: usize = 1;
const OFFSET_RESERVED: usize = 2;
const OFFSET_CAPTURE_LAG: usize = 4;
const OFFSET_TRANSFORM: usize = 8;
const OFFSET_LANDMARKS: usize = 72;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum FrameCodecError {
    #[error("invalid frame byte length: expected {FRAME_WIRE_LEN}, got {0}")]
    InvalidLength(usize),
    #[error("unsupported frame wire version: expected {FRAME_WIRE_VERSION}, got {0}")]
    UnsupportedVersion(u8),
    #[error("invalid flags byte: {0:#04x}")]
    InvalidFlags(u8),
    #[error("non-zero reserved bytes: [{0}, {1}]")]
    NonZeroReserved(u8, u8),
    #[error("invalid capture_lag_ms (must be finite and >= 0.0)")]
    InvalidCaptureLag,
    #[error("non-finite float in transform matrix")]
    NonFiniteTransform,
    #[error("invalid landmark count: expected {expected}, got {actual}")]
    InvalidLandmarkCount { expected: usize, actual: usize },
    #[error("non-finite float in landmarks")]
    NonFiniteLandmarks,
}

pub fn encode_frame(frame: &LandmarkFrame) -> Result<[u8; FRAME_WIRE_LEN], FrameCodecError> {
    if !frame.capture_lag_ms.is_finite() || frame.capture_lag_ms < 0.0 {
        return Err(FrameCodecError::InvalidCaptureLag);
    }

    if frame.face_found {
        if frame.landmarks.len() != LANDMARK_FLOATS {
            return Err(FrameCodecError::InvalidLandmarkCount {
                expected: LANDMARK_FLOATS,
                actual: frame.landmarks.len(),
            });
        }
        if frame.landmarks.iter().any(|v| !v.is_finite()) {
            return Err(FrameCodecError::NonFiniteLandmarks);
        }
    } else if !frame.landmarks.is_empty() {
        return Err(FrameCodecError::InvalidLandmarkCount {
            expected: 0,
            actual: frame.landmarks.len(),
        });
    }

    if let Some(mat) = &frame.transform {
        if mat.iter().any(|v| !v.is_finite()) {
            return Err(FrameCodecError::NonFiniteTransform);
        }
    }

    let mut buf = [0u8; FRAME_WIRE_LEN];
    buf[OFFSET_VERSION] = FRAME_WIRE_VERSION;

    let mut flags = 0u8;
    if frame.face_found {
        flags |= FLAG_FACE_FOUND;
    }
    if frame.transform.is_some() {
        flags |= FLAG_TRANSFORM_PRESENT;
    }
    buf[OFFSET_FLAGS] = flags;
    buf[OFFSET_RESERVED] = 0;
    buf[OFFSET_RESERVED + 1] = 0;

    buf[OFFSET_CAPTURE_LAG..OFFSET_CAPTURE_LAG + 4]
        .copy_from_slice(&frame.capture_lag_ms.to_le_bytes());

    if let Some(mat) = &frame.transform {
        for (idx, val) in mat.iter().enumerate() {
            let start = OFFSET_TRANSFORM + idx * 4;
            buf[start..start + 4].copy_from_slice(&val.to_le_bytes());
        }
    }

    if frame.face_found {
        for (idx, val) in frame.landmarks.iter().enumerate() {
            let start = OFFSET_LANDMARKS + idx * 4;
            buf[start..start + 4].copy_from_slice(&val.to_le_bytes());
        }
    }

    Ok(buf)
}

pub fn decode_frame(bytes: &[u8], t_recv: f64) -> Result<LandmarkFrame, FrameCodecError> {
    if bytes.len() != FRAME_WIRE_LEN {
        return Err(FrameCodecError::InvalidLength(bytes.len()));
    }
    let version = bytes[OFFSET_VERSION];
    if version != FRAME_WIRE_VERSION {
        return Err(FrameCodecError::UnsupportedVersion(version));
    }

    let flags = bytes[OFFSET_FLAGS];
    let allowed_mask = FLAG_FACE_FOUND | FLAG_TRANSFORM_PRESENT;
    if (flags & !allowed_mask) != 0 {
        return Err(FrameCodecError::InvalidFlags(flags));
    }

    let r0 = bytes[OFFSET_RESERVED];
    let r1 = bytes[OFFSET_RESERVED + 1];
    if r0 != 0 || r1 != 0 {
        return Err(FrameCodecError::NonZeroReserved(r0, r1));
    }

    let capture_lag_ms = f32::from_le_bytes([
        bytes[OFFSET_CAPTURE_LAG],
        bytes[OFFSET_CAPTURE_LAG + 1],
        bytes[OFFSET_CAPTURE_LAG + 2],
        bytes[OFFSET_CAPTURE_LAG + 3],
    ]);
    if !capture_lag_ms.is_finite() || capture_lag_ms < 0.0 {
        return Err(FrameCodecError::InvalidCaptureLag);
    }

    let face_found = (flags & FLAG_FACE_FOUND) != 0;
    let transform_present = (flags & FLAG_TRANSFORM_PRESENT) != 0;

    let transform = if transform_present {
        let mut mat = [0.0f32; 16];
        for (idx, slot) in mat.iter_mut().enumerate() {
            let start = OFFSET_TRANSFORM + idx * 4;
            let val = f32::from_le_bytes([
                bytes[start],
                bytes[start + 1],
                bytes[start + 2],
                bytes[start + 3],
            ]);
            if !val.is_finite() {
                return Err(FrameCodecError::NonFiniteTransform);
            }
            *slot = val;
        }
        Some(mat)
    } else {
        None
    };

    let landmarks = if face_found {
        let mut pts = Vec::with_capacity(LANDMARK_FLOATS);
        for idx in 0..LANDMARK_FLOATS {
            let start = OFFSET_LANDMARKS + idx * 4;
            let val = f32::from_le_bytes([
                bytes[start],
                bytes[start + 1],
                bytes[start + 2],
                bytes[start + 3],
            ]);
            if !val.is_finite() {
                return Err(FrameCodecError::NonFiniteLandmarks);
            }
            pts.push(val);
        }
        pts
    } else {
        Vec::new()
    };

    Ok(LandmarkFrame {
        t_recv,
        capture_lag_ms,
        face_found,
        landmarks,
        transform,
    })
}
