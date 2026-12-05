use std::fmt;
use std::fs;
use std::path::Path;

use gazedesk_core::frame_codec::{decode_frame, encode_frame, FrameCodecError};
use gazedesk_core::types::{
    ClickTarget, LandmarkFrame, RectI32, SwitchEvent, FRAME_WIRE_LEN, LANDMARK_FLOATS,
};
use serde::{Deserialize, Serialize};

pub const SESSION_SCHEMA_VERSION: u32 = 1;

#[derive(Debug)]
pub enum RecorderError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Codec {
        index: usize,
        source: FrameCodecError,
    },
    InvalidWireLength(usize),
    Validation(String),
}

impl fmt::Display for RecorderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "I/O error: {err}"),
            Self::Json(err) => write!(f, "JSON serialization error: {err}"),
            Self::Codec { index, source } => {
                write!(f, "frame codec error at index {index}: {source}")
            }
            Self::InvalidWireLength(len) => write!(
                f,
                "invalid binary sequence length {len}: must be a multiple of {FRAME_WIRE_LEN}"
            ),
            Self::Validation(msg) => write!(f, "session validation failed: {msg}"),
        }
    }
}

impl std::error::Error for RecorderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Json(err) => Some(err),
            Self::Codec { source, .. } => Some(source),
            Self::InvalidWireLength(_) | Self::Validation(_) => None,
        }
    }
}

impl From<std::io::Error> for RecorderError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for RecorderError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMetadata {
    pub version: u32,
    pub name: String,
    pub description: String,
    pub fps: f64,
    pub screen_rect: RectI32,
    pub landmarks_only: bool,
    #[serde(default)]
    pub start_calibration_at: Option<f64>,
}

impl Default for SessionMetadata {
    fn default() -> Self {
        Self {
            version: SESSION_SCHEMA_VERSION,
            name: "untitled-session".to_owned(),
            description: "Synthetic/recorded landmark-only GazeDesk session (no camera images)"
                .to_owned(),
            fps: 30.0,
            screen_rect: RectI32 {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            landmarks_only: true,
            start_calibration_at: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RecordedSession {
    pub metadata: SessionMetadata,
    #[serde(default)]
    pub targets: Vec<ClickTarget>,
    #[serde(default)]
    pub switch_events: Vec<SwitchEvent>,
    #[serde(default)]
    pub frames: Vec<LandmarkFrame>,
}

impl RecordedSession {
    #[must_use]
    pub fn new(
        metadata: SessionMetadata,
        targets: Vec<ClickTarget>,
        switch_events: Vec<SwitchEvent>,
        frames: Vec<LandmarkFrame>,
    ) -> Self {
        Self {
            metadata,
            targets,
            switch_events,
            frames,
        }
    }

    pub fn validate(&self) -> Result<(), RecorderError> {
        if self.metadata.version != SESSION_SCHEMA_VERSION {
            return Err(RecorderError::Validation(format!(
                "unsupported session version: {}",
                self.metadata.version
            )));
        }
        if !self.metadata.landmarks_only {
            return Err(RecorderError::Validation(
                "sessions must be landmarks-only (never camera images)".to_owned(),
            ));
        }
        if !self.metadata.fps.is_finite() || self.metadata.fps <= 0.0 {
            return Err(RecorderError::Validation(format!(
                "invalid fps: {}",
                self.metadata.fps
            )));
        }
        if self.metadata.screen_rect.width <= 0 || self.metadata.screen_rect.height <= 0 {
            return Err(RecorderError::Validation(
                "screenRect width and height must be positive".to_owned(),
            ));
        }

        let mut prev_t: Option<f64> = None;
        for (idx, frame) in self.frames.iter().enumerate() {
            if !frame.t_recv.is_finite() || frame.t_recv < 0.0 {
                return Err(RecorderError::Validation(format!(
                    "frame {idx} has invalid timestamp {}",
                    frame.t_recv
                )));
            }
            if let Some(pt) = prev_t {
                if frame.t_recv < pt {
                    return Err(RecorderError::Validation(format!(
                        "frame {idx} timestamp {} precedes previous timestamp {pt}",
                        frame.t_recv
                    )));
                }
            }
            prev_t = Some(frame.t_recv);

            if !frame.capture_lag_ms.is_finite() || frame.capture_lag_ms < 0.0 {
                return Err(RecorderError::Validation(format!(
                    "frame {idx} has invalid capture_lag_ms {}",
                    frame.capture_lag_ms
                )));
            }
            if frame.face_found {
                if frame.landmarks.len() != LANDMARK_FLOATS {
                    return Err(RecorderError::Validation(format!(
                        "frame {idx} expected {LANDMARK_FLOATS} landmarks, got {}",
                        frame.landmarks.len()
                    )));
                }
                if frame.landmarks.iter().any(|v| !v.is_finite()) {
                    return Err(RecorderError::Validation(format!(
                        "frame {idx} contains non-finite landmark value"
                    )));
                }
            } else if !frame.landmarks.is_empty() {
                return Err(RecorderError::Validation(format!(
                    "frame {idx} has face_found=false but {} landmarks",
                    frame.landmarks.len()
                )));
            }

            if let Some(mat) = &frame.transform {
                if mat.iter().any(|v| !v.is_finite()) {
                    return Err(RecorderError::Validation(format!(
                        "frame {idx} has non-finite transform matrix entry"
                    )));
                }
            }
        }

        for (idx, sw) in self.switch_events.iter().enumerate() {
            if !sw.t.is_finite() || sw.t < 0.0 {
                return Err(RecorderError::Validation(format!(
                    "switch event {idx} has invalid timestamp {}",
                    sw.t
                )));
            }
        }

        Ok(())
    }

    pub fn to_json(&self) -> Result<String, RecorderError> {
        self.validate()?;
        Ok(serde_json::to_string(self)?)
    }

    pub fn to_json_pretty(&self) -> Result<String, RecorderError> {
        self.validate()?;
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json(json: &str) -> Result<Self, RecorderError> {
        let session: Self = serde_json::from_str(json)?;
        session.validate()?;
        Ok(session)
    }

    pub fn save_json(&self, path: &Path) -> Result<(), RecorderError> {
        let json = self.to_json()?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, json)?;
        Ok(())
    }

    pub fn load_json(path: &Path) -> Result<Self, RecorderError> {
        let contents = fs::read_to_string(path)?;
        Self::from_json(&contents)
    }
}

pub fn encode_wire_sequence(frames: &[LandmarkFrame]) -> Result<Vec<u8>, RecorderError> {
    let mut out = Vec::with_capacity(frames.len() * FRAME_WIRE_LEN);
    for (index, frame) in frames.iter().enumerate() {
        let encoded =
            encode_frame(frame).map_err(|source| RecorderError::Codec { index, source })?;
        out.extend_from_slice(&encoded);
    }
    Ok(out)
}

pub fn decode_wire_sequence(
    bytes: &[u8],
    timestamps: Option<&[f64]>,
    fps: f64,
) -> Result<Vec<LandmarkFrame>, RecorderError> {
    #[allow(clippy::manual_is_multiple_of)]
    if bytes.len() % FRAME_WIRE_LEN != 0 {
        return Err(RecorderError::InvalidWireLength(bytes.len()));
    }
    let count = bytes.len() / FRAME_WIRE_LEN;
    if let Some(ts) = timestamps {
        if ts.len() != count {
            return Err(RecorderError::Validation(format!(
                "timestamp count {} does not match wire frame count {count}",
                ts.len()
            )));
        }
    }
    let dt = 1.0 / fps.max(1.0);
    let mut frames = Vec::with_capacity(count);
    for index in 0..count {
        let start = index * FRAME_WIRE_LEN;
        let t_recv = timestamps.map_or_else(|| (index as f64) * dt, |ts| ts[index]);
        let frame = decode_frame(&bytes[start..start + FRAME_WIRE_LEN], t_recv)
            .map_err(|source| RecorderError::Codec { index, source })?;
        frames.push(frame);
    }
    Ok(frames)
}

pub fn save_wire_sequence(path: &Path, frames: &[LandmarkFrame]) -> Result<(), RecorderError> {
    let bytes = encode_wire_sequence(frames)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, bytes)?;
    Ok(())
}

pub fn load_wire_sequence(
    path: &Path,
    timestamps: Option<&[f64]>,
    fps: f64,
) -> Result<Vec<LandmarkFrame>, RecorderError> {
    let bytes = fs::read(path)?;
    decode_wire_sequence(&bytes, timestamps, fps)
}
