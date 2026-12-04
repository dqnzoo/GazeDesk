use rand::{rngs::StdRng, SeedableRng};

use crate::config::CalibrationConfig;
use crate::types::{
    CalibrationPhase, CalibrationPointEvent, CalibrationResult, Observation, RectI32,
};

#[derive(Debug, Clone)]
pub struct CalibrationOutput {
    pub point_event: Option<CalibrationPointEvent>,
    pub completed: Option<CalibrationResult>,
}

#[derive(Debug, Clone, Default)]
pub struct CalibrationManager {
    active: bool,
    points: Vec<(i32, i32)>,
    index: usize,
}

impl CalibrationManager {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start(
        &mut self,
        cfg: &CalibrationConfig,
        monitor_rect: RectI32,
        _now: f64,
    ) -> CalibrationPointEvent {
        let _rng = StdRng::seed_from_u64(0x4741_5A45);
        let cx = monitor_rect.x + monitor_rect.width / 2;
        let cy = monitor_rect.y + monitor_rect.height / 2;
        self.points = vec![(cx, cy); usize::from(cfg.points.max(1))];
        self.index = 0;
        self.active = true;
        CalibrationPointEvent {
            index: 0,
            total: self.points.len(),
            x: cx,
            y: cy,
            phase: CalibrationPhase::Reminder,
            progress: 0.0,
        }
    }

    pub fn start_quick_correction(
        &mut self,
        monitor_rect: RectI32,
        _now: f64,
    ) -> CalibrationPointEvent {
        let cx = monitor_rect.x + monitor_rect.width / 2;
        let cy = monitor_rect.y + monitor_rect.height / 2;
        self.points = vec![(cx, cy)];
        self.index = 0;
        self.active = true;
        CalibrationPointEvent {
            index: 0,
            total: 1,
            x: cx,
            y: cy,
            phase: CalibrationPhase::Settle,
            progress: 0.0,
        }
    }

    pub fn cancel(&mut self) -> Option<CalibrationPointEvent> {
        if !self.active {
            return None;
        }
        self.active = false;
        Some(CalibrationPointEvent {
            index: self.index,
            total: self.points.len(),
            x: 0,
            y: 0,
            phase: CalibrationPhase::Cancelled,
            progress: 0.0,
        })
    }

    pub fn step(
        &mut self,
        _now: f64,
        _obs: Option<&Observation>,
        _cfg: &CalibrationConfig,
    ) -> CalibrationOutput {
        CalibrationOutput {
            point_event: None,
            completed: None,
        }
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active
    }
}
