use crate::config::ClickConfig;
use crate::types::DwellPhase;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DwellFire {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Default)]
pub struct DwellTracker {
    phase: DwellPhase,
    progress: f32,
    suppressed_until: f64,
}

impl DwellTracker {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(
        &mut self,
        _now: f64,
        _x: f64,
        _y: f64,
        _in_fixation: bool,
        _cfg: &ClickConfig,
    ) -> Option<DwellFire> {
        self.phase = DwellPhase::Idle;
        self.progress = 0.0;
        None
    }

    pub fn suppress_until(&mut self, until: f64) {
        self.suppressed_until = until;
        self.phase = DwellPhase::Idle;
        self.progress = 0.0;
    }

    #[must_use]
    pub fn phase(&self) -> DwellPhase {
        self.phase
    }

    #[must_use]
    pub fn progress(&self) -> f32 {
        self.progress
    }

    pub fn reset(&mut self) {
        self.phase = DwellPhase::Idle;
        self.progress = 0.0;
    }
}
