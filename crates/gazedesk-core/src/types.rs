use serde::{Deserialize, Serialize};

use crate::config::Config;

pub const NUM_LANDMARKS: usize = 478;
pub const LANDMARK_FLOATS: usize = NUM_LANDMARKS * 3; // 1434
pub const FRAME_WIRE_VERSION: u8 = 1;
pub const FRAME_WIRE_LEN: usize = 5808;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LandmarkFrame {
    /// Core monotonic clock seconds, set on arrival.
    pub t_recv: f64,
    /// Capture lag measured in the vision window (finite, >= 0.0).
    pub capture_lag_ms: f32,
    pub face_found: bool,
    /// 1434 floats (478 * 3) when `face_found == true`; `Vec::new()` when `face_found == false`.
    pub landmarks: Vec<f32>,
    /// Optional 4x4 facial transformation matrix (column/row-major per MediaPipe).
    pub transform: Option<[f32; 16]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    pub t: f64,
    pub face_found: bool,
    /// `[yaw, pitch, roll]` in degrees.
    pub head_pose: Option<[f32; 3]>,
    /// Normalized `[0..1, 0..1]`.
    pub face_center: Option<[f32; 2]>,
    /// Normalized inter-ocular distance.
    pub face_scale: Option<f32>,
    /// `[left, right]` Eye Aspect Ratio.
    pub ear: [Option<f32>; 2],
    /// `[left, right]` eye-width-normalized iris offset.
    pub iris_offset: [Option<[f32; 2]>; 2],
    /// Composite frame quality in `0.0..=1.0`.
    pub quality: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GazeSample {
    pub t: f64,
    pub x: f64,
    pub y: f64,
    pub confidence: f32,
    pub valid: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SwitchId {
    A,
    B,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchEvent {
    pub t: f64,
    pub id: SwitchId,
    pub down: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    Move { x: i32, y: i32 },
    MouseDown { button: MouseButton },
    MouseUp { button: MouseButton },
    Click { button: MouseButton },
    DoubleClick,
    Scroll { notches: i32 },
    Key { combo: String },
    ReleaseAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RectI32 {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TargetControlType {
    Button,
    Hyperlink,
    MenuItem,
    CheckBox,
    RadioButton,
    TabItem,
    ListItem,
    TreeItem,
    ComboBox,
    Edit,
    SplitButton,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickTarget {
    pub id: String,
    pub name: String,
    pub control_type: TargetControlType,
    pub rect: RectI32,
    pub is_risky: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum InteractionMode {
    #[default]
    Left,
    Right,
    Double,
    Middle,
    Drag,
    Scroll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum CursorMode {
    #[default]
    Gaze,
    Frozen,
    Assisted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum DwellPhase {
    #[default]
    Idle,
    Armed,
    Dwelling,
    Fire,
    Cooldown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FreezeReason {
    Blink,
    Paused,
    MenuOpen,
    ButtonHeld,
    PhysicalMouseOverride,
    LowConfidence,
    WatchdogTimeout,
    Calibration,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EngineState {
    pub mode: InteractionMode,
    pub mode_locked: bool,
    pub dwell_phase: DwellPhase,
    pub dwell_progress: f32,
    pub snap_rect: Option<RectI32>,
    pub snap_label: Option<String>,
    pub gaze_x: f64,
    pub gaze_y: f64,
    pub gaze_valid: bool,
    pub gaze_confidence: f32,
    pub held_buttons: Vec<MouseButton>,
    pub paused: bool,
    pub locked: bool,
    pub cursor_mode: CursorMode,
    pub freeze_reason: Option<FreezeReason>,
    pub drag_active: bool,
    pub menu_open: bool,
    pub menu_highlight: usize,
    pub keyboard_open: bool,
    pub keyboard_suggestions: Vec<String>,
    pub magnifier_active: bool,
    pub magnifier_bounds: Option<RectI32>,
    pub drift_hint: bool,
    pub browser_a11y_empty: bool,
    pub risky_pending: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CalibrationPhase {
    Reminder,
    Settle,
    Collect,
    Validating,
    Complete,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationPointEvent {
    pub index: usize,
    pub total: usize,
    pub x: i32,
    pub y: i32,
    pub phase: CalibrationPhase,
    pub progress: f32,
    #[serde(default)]
    pub stage: Option<String>,
    #[serde(default)]
    pub instruction: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionAccuracy {
    pub region: String,
    pub median_error_px: f64,
    /// `"good" | "ok" | "poor"`
    pub rating: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationResult {
    pub median_error_px: f64,
    /// `"good" | "ok" | "poor"`
    pub rating: String,
    pub model_kind: String,
    pub regions: Vec<RegionAccuracy>,
    pub passed: bool,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QualityIssue {
    Light,
    Distance,
    Angle,
    EyesHidden,
    Glare,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackingQualityEvent {
    pub score: f32,
    pub issues: Vec<QualityIssue>,
    pub face_box: Option<[f32; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CameraEventKind {
    Started,
    Lost,
    PermissionDenied,
    GpuFallback,
    ModelMissing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraEvent {
    pub kind: CameraEventKind,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisionPreviewFrame {
    pub width: u32,
    pub height: u32,
    pub jpeg_base64: String,
    pub face_box: Option<[f32; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SelectorChoice {
    ModeLeft,
    ModeRight,
    ModeDouble,
    ModeMiddle,
    ModeDrag,
    ModeScroll,
    ToggleKeyboard,
    TogglePause,
    OpenMagnifier,
    ToggleSnap,
    QuickCorrection,
    Undo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardKeyPayload {
    /// `"char" | "vk" | "shortcut" | "suggestion"`
    pub kind: String,
    pub value: String,
    pub modifiers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigWarning {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub id: String,
    pub name: String,
    pub rect: RectI32,
    pub scale_factor: f64,
    pub is_primary: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorLayoutSignature {
    pub virtual_desktop: RectI32,
    pub monitors: Vec<MonitorInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileInfo {
    pub name: String,
    pub calibrated_at: Option<String>,
    pub median_error_px: Option<f64>,
    pub layout_mismatch: bool,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileData {
    pub version: u32,
    pub name: String,
    pub config: Config,
    pub ear_baseline: Option<[f32; 2]>,
    pub model_json: Option<String>,
    pub calibrated_at: Option<String>,
    pub median_error_px: Option<f64>,
    pub monitor_layout: Option<MonitorLayoutSignature>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MagnifierFrame {
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub rgba_base64: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemAlert {
    /// `"info" | "warn" | "error"`
    pub level: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchCapturedEvent {
    pub source_type: String,
    pub key_or_button: String,
    pub device_id: String,
}
