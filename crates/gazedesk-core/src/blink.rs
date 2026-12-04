use crate::config::ClickConfig;
use crate::types::{GazeSample, Observation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlinkKind {
    Long,
    Double,
    WinkLeft,
    WinkRight,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlinkEvent {
    pub t: f64,
    pub kind: BlinkKind,
    pub latched_gaze: Option<GazeSample>,
}

#[derive(Debug, Clone, Default)]
pub struct BlinkDetector {
    baseline: Option<[f32; 2]>,
    blinking: bool,
}

impl BlinkDetector {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(
        &mut self,
        obs: &Observation,
        _gaze: Option<GazeSample>,
        _cfg: &ClickConfig,
    ) -> Option<BlinkEvent> {
        if let [Some(l), Some(r)] = obs.ear {
            self.baseline.get_or_insert([l, r]);
        }
        self.blinking = false;
        None
    }

    #[must_use]
    pub fn ear_baseline(&self) -> Option<[f32; 2]> {
        self.baseline
    }

    pub fn set_ear_baseline(&mut self, baseline: Option<[f32; 2]>) {
        self.baseline = baseline;
    }

    #[must_use]
    pub fn is_blinking(&self) -> bool {
        self.blinking
    }
}
