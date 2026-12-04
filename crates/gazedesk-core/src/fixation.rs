use crate::config::FixationConfig;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fixation {
    pub start_t: f64,
    pub duration_s: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Default)]
pub struct FixationDetector {
    current: Option<Fixation>,
}

impl FixationDetector {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, t: f64, x: f64, y: f64, _cfg: &FixationConfig) -> Option<Fixation> {
        let fix = Fixation {
            start_t: t,
            duration_s: 0.0,
            x,
            y,
        };
        self.current = Some(fix);
        self.current
    }

    pub fn reset(&mut self) {
        self.current = None;
    }
}
