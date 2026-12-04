use crate::config::SwitchesConfig;
use crate::types::{Action, SwitchEvent};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchCommand {
    Action(Action),
    TogglePause,
    CycleModeNext,
    CycleModePrev,
    ToggleSnap,
    ToggleMenu,
    ToggleKeyboard,
    OpenMagnifier,
    QuickCorrection,
    Undo,
}

#[derive(Debug, Clone, Default)]
pub struct SwitchRecognizer {
    any_held: bool,
}

impl SwitchRecognizer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn process_events(
        &mut self,
        _now: f64,
        _events: &[SwitchEvent],
        _cfg: &SwitchesConfig,
        _double_click_time_ms: u32,
    ) -> Vec<SwitchCommand> {
        Vec::new()
    }

    pub fn release_all(&mut self) {
        self.any_held = false;
    }

    #[must_use]
    pub fn is_any_held(&self) -> bool {
        self.any_held
    }
}
