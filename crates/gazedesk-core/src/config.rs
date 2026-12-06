use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::types::ConfigWarning;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraConfig {
    pub device_id: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

impl Default for CameraConfig {
    fn default() -> Self {
        Self {
            device_id: None,
            width: 1280,
            height: 720,
            fps: 30,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CalibrationMethod {
    #[default]
    HeadAndEye,
    EyesOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationConfig {
    #[serde(default)]
    pub mode: CalibrationMethod,
    pub points: u8,
    pub settle_ms: u32,
    pub collect_ms: u32,
    pub display_latency_ms: u32,
}

impl Default for CalibrationConfig {
    fn default() -> Self {
        Self {
            mode: CalibrationMethod::HeadAndEye,
            points: 9,
            settle_ms: 350,
            collect_ms: 900,
            display_latency_ms: 50,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterConfig {
    pub mincutoff: f64,
    pub beta: f64,
    pub deadzone_px: u32,
}

impl Default for FilterConfig {
    fn default() -> Self {
        Self {
            mincutoff: 0.8,
            beta: 0.01,
            deadzone_px: 8,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixationConfig {
    pub min_ms: u32,
    pub dispersion_px: u32,
}

impl Default for FixationConfig {
    fn default() -> Self {
        Self {
            min_ms: 150,
            dispersion_px: 60,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickConfig {
    pub mode: String,
    pub dwell_ms: u32,
    pub cooldown_ms: u32,
    pub long_blink_ms: u32,
    pub double_blink: bool,
    pub wink: bool,
}

impl Default for ClickConfig {
    fn default() -> Self {
        Self {
            mode: "dwell+switch".to_owned(),
            dwell_ms: 900,
            cooldown_ms: 500,
            long_blink_ms: 600,
            double_blink: false,
            wink: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchPreset {
    OneButton,
    MouseButtons,
    ActionCommand,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchInputType {
    Key,
    Mouse,
    Gamepad,
    Hid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchInputSpec {
    #[serde(rename = "type")]
    pub input_type: SwitchInputType,
    pub key: String,
    pub device: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchInputs {
    #[serde(rename = "A")]
    pub a: SwitchInputSpec,
    #[serde(rename = "B")]
    pub b: Option<SwitchInputSpec>,
}

impl Default for SwitchInputs {
    fn default() -> Self {
        Self {
            a: SwitchInputSpec {
                input_type: SwitchInputType::Key,
                key: "F13".to_owned(),
                device: "any".to_owned(),
            },
            b: Some(SwitchInputSpec {
                input_type: SwitchInputType::Key,
                key: "F14".to_owned(),
                device: "any".to_owned(),
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SwitchTarget {
    A,
    B,
    AB,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchGesture {
    Press,
    Tap,
    DoubleTap,
    LongPress,
    Hold,
    Chord,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchBinding {
    pub switch: SwitchTarget,
    pub gesture: SwitchGesture,
    pub action: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchesConfig {
    pub preset: SwitchPreset,
    pub inputs: SwitchInputs,
    pub debounce_ms: u32,
    pub min_press_ms: u32,
    pub latch_ms: u32,
    pub max_hold_s: u32,
    pub tap_max_ms: u32,
    pub long_press_ms: u32,
    pub double_tap_ms: u32,
    pub chord_ms: u32,
    pub swallow: bool,
    pub snap_on_press: bool,
    pub bindings: Vec<SwitchBinding>,
}

impl Default for SwitchesConfig {
    fn default() -> Self {
        Self {
            preset: SwitchPreset::ActionCommand,
            inputs: SwitchInputs::default(),
            debounce_ms: 30,
            min_press_ms: 0,
            latch_ms: 100,
            max_hold_s: 60,
            tap_max_ms: 250,
            long_press_ms: 600,
            double_tap_ms: 350,
            chord_ms: 2000,
            swallow: true,
            snap_on_press: true,
            bindings: vec![
                SwitchBinding {
                    switch: SwitchTarget::A,
                    gesture: SwitchGesture::Press,
                    action: "mouse.current".to_owned(),
                },
                SwitchBinding {
                    switch: SwitchTarget::B,
                    gesture: SwitchGesture::Tap,
                    action: "mode.next".to_owned(),
                },
                SwitchBinding {
                    switch: SwitchTarget::B,
                    gesture: SwitchGesture::LongPress,
                    action: "menu.open".to_owned(),
                },
                SwitchBinding {
                    switch: SwitchTarget::B,
                    gesture: SwitchGesture::DoubleTap,
                    action: "snap.toggle".to_owned(),
                },
                SwitchBinding {
                    switch: SwitchTarget::AB,
                    gesture: SwitchGesture::Chord,
                    action: "app.pause".to_owned(),
                },
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapConfig {
    pub enabled: bool,
    pub radius_px: u32,
    pub hysteresis: f64,
}

impl Default for SnapConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            radius_px: 120,
            hysteresis: 1.5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyConfig {
    pub panic_hotkey: String,
    pub confirm_risky: bool,
    pub auto_pause_no_face_s: u32,
}

impl Default for SafetyConfig {
    fn default() -> Self {
        Self {
            panic_hotkey: "Ctrl+Alt+Shift+G".to_owned(),
            confirm_risky: true,
            auto_pause_no_face_s: 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiConfig {
    pub large_mode: bool,
    pub sounds: bool,
    pub theme: String,
    #[serde(default = "default_true")]
    pub selector_pause: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            large_mode: false,
            sounds: true,
            theme: "auto".to_owned(),
            selector_pause: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyConfig {
    pub save_frames: bool,
    pub record_landmarks: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub profile: String,
    pub camera: CameraConfig,
    pub calibration: CalibrationConfig,
    pub filter: FilterConfig,
    pub fixation: FixationConfig,
    pub click: ClickConfig,
    pub switches: SwitchesConfig,
    pub snap: SnapConfig,
    pub safety: SafetyConfig,
    pub ui: UiConfig,
    pub privacy: PrivacyConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            profile: "default".to_owned(),
            camera: CameraConfig::default(),
            calibration: CalibrationConfig::default(),
            filter: FilterConfig::default(),
            fixation: FixationConfig::default(),
            click: ClickConfig::default(),
            switches: SwitchesConfig::default(),
            snap: SnapConfig::default(),
            safety: SafetyConfig::default(),
            ui: UiConfig::default(),
            privacy: PrivacyConfig::default(),
        }
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ConfigValidationError {
    #[error("switch {switch:?} combines mirrored press with delayed gesture {gesture:?}")]
    PressWithDelayedGesture {
        switch: SwitchTarget,
        gesture: SwitchGesture,
    },
    #[error("duplicate switch binding for ({switch:?}, {gesture:?})")]
    DuplicateBinding {
        switch: SwitchTarget,
        gesture: SwitchGesture,
    },
    #[error("binding for {switch:?} requires switches.inputs.B to be configured")]
    MissingSwitchB { switch: SwitchTarget },
    #[error("switches.maxHoldS must be between 1 and 600 seconds (got {0})")]
    InvalidMaxHold(u32),
    #[error("click.dwellMs must be between 400 and 2500 ms (got {0})")]
    InvalidDwellMs(u32),
    #[error("calibration.points must be 4, 9, or 13 (got {0})")]
    InvalidCalibrationPoints(u8),
    #[error("snap.radiusPx must be between 60 and 160 px (got {0})")]
    InvalidSnapRadius(u32),
}

fn is_common_typing_key(key: &str) -> bool {
    let trimmed = key.trim();
    if trimmed.eq_ignore_ascii_case("space")
        || trimmed.eq_ignore_ascii_case("enter")
        || trimmed.eq_ignore_ascii_case("return")
        || trimmed.eq_ignore_ascii_case("tab")
        || trimmed.eq_ignore_ascii_case("backspace")
    {
        return true;
    }
    let mut chars = trimmed.chars();
    if let (Some(ch), None) = (chars.next(), chars.next()) {
        return ch.is_ascii_alphanumeric();
    }
    false
}

impl Config {
    pub fn validate(&self) -> Result<Vec<ConfigWarning>, ConfigValidationError> {
        if self.switches.max_hold_s == 0 || self.switches.max_hold_s > 600 {
            return Err(ConfigValidationError::InvalidMaxHold(
                self.switches.max_hold_s,
            ));
        }
        if self.click.dwell_ms < 400 || self.click.dwell_ms > 2500 {
            return Err(ConfigValidationError::InvalidDwellMs(self.click.dwell_ms));
        }
        if !matches!(self.calibration.points, 4 | 9 | 13) {
            return Err(ConfigValidationError::InvalidCalibrationPoints(
                self.calibration.points,
            ));
        }
        if self.snap.radius_px < 60 || self.snap.radius_px > 160 {
            return Err(ConfigValidationError::InvalidSnapRadius(
                self.snap.radius_px,
            ));
        }

        let mut seen = HashSet::new();
        let mut has_press = [false; 3]; // A, B, AB
        let mut has_delayed: [Option<SwitchGesture>; 3] = [None; 3];

        for binding in &self.switches.bindings {
            if matches!(binding.switch, SwitchTarget::B | SwitchTarget::AB)
                && self.switches.inputs.b.is_none()
            {
                return Err(ConfigValidationError::MissingSwitchB {
                    switch: binding.switch,
                });
            }

            if !seen.insert((binding.switch, binding.gesture)) {
                return Err(ConfigValidationError::DuplicateBinding {
                    switch: binding.switch,
                    gesture: binding.gesture,
                });
            }

            let idx = match binding.switch {
                SwitchTarget::A => 0,
                SwitchTarget::B => 1,
                SwitchTarget::AB => 2,
            };
            match binding.gesture {
                SwitchGesture::Press => has_press[idx] = true,
                SwitchGesture::Tap | SwitchGesture::DoubleTap | SwitchGesture::LongPress => {
                    has_delayed[idx] = Some(binding.gesture);
                }
                SwitchGesture::Hold | SwitchGesture::Chord => {}
            }
        }

        for (idx, switch) in [SwitchTarget::A, SwitchTarget::B, SwitchTarget::AB]
            .into_iter()
            .enumerate()
        {
            if has_press[idx] {
                if let Some(gesture) = has_delayed[idx] {
                    return Err(ConfigValidationError::PressWithDelayedGesture { switch, gesture });
                }
            }
        }

        let mut warnings = Vec::new();

        let has_pause_binding = self
            .switches
            .bindings
            .iter()
            .any(|b| b.action == "app.pause");
        let has_ab_chord = self
            .switches
            .bindings
            .iter()
            .any(|b| b.switch == SwitchTarget::AB && b.gesture == SwitchGesture::Chord);
        if !has_pause_binding && !has_ab_chord && !self.ui.selector_pause {
            warnings.push(ConfigWarning {
                code: "NO_PAUSE_PATH".to_owned(),
                message: "No pause path configured (no app.pause binding, no AB chord, and selector pause is disabled).".to_owned(),
            });
        }

        for switch in [SwitchTarget::A, SwitchTarget::B] {
            let has_double_tap = self
                .switches
                .bindings
                .iter()
                .any(|b| b.switch == switch && b.gesture == SwitchGesture::DoubleTap);
            if has_double_tap {
                warnings.push(ConfigWarning {
                    code: "DOUBLE_TAP_DELAY".to_owned(),
                    message: format!(
                        "Double-tap binding on switch {switch:?} delays single tap by {} ms.",
                        self.switches.double_tap_ms
                    ),
                });
            }
        }

        if self.switches.swallow {
            for (label, spec) in [
                ("A", Some(&self.switches.inputs.a)),
                ("B", self.switches.inputs.b.as_ref()),
            ] {
                if let Some(spec) = spec {
                    if spec.input_type == SwitchInputType::Key && is_common_typing_key(&spec.key) {
                        warnings.push(ConfigWarning {
                            code: "SWALLOWED_TYPING_KEY".to_owned(),
                            message: format!(
                                "Switch {label} uses common typing key '{}' with swallow enabled.",
                                spec.key
                            ),
                        });
                    }
                }
            }
        }

        Ok(warnings)
    }
}
