use std::collections::VecDeque;

use crate::config::FixationConfig;

const MAX_WINDOW_SAMPLES: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fixation {
    pub start_t: f64,
    pub duration_s: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Default)]
pub struct FixationDetector {
    window: VecDeque<(f64, f64, f64)>,
    current: Option<Fixation>,
}

impl FixationDetector {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn window_dispersion(window: &VecDeque<(f64, f64, f64)>) -> f64 {
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for &(_, x, y) in window {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        (max_x - min_x) + (max_y - min_y)
    }

    pub fn update(&mut self, t: f64, x: f64, y: f64, cfg: &FixationConfig) -> Option<Fixation> {
        if !t.is_finite() || !x.is_finite() || !y.is_finite() {
            return self.current;
        }
        if let Some(&(last_t, _, _)) = self.window.back() {
            if t < last_t {
                self.reset();
            }
        }

        self.window.push_back((t, x, y));

        let max_disp = f64::from(cfg.dispersion_px);
        while self.window.len() > 1 && Self::window_dispersion(&self.window) > max_disp {
            self.window.pop_front();
        }
        while self.window.len() > MAX_WINDOW_SAMPLES {
            self.window.pop_front();
        }

        let Some(&(start_t, _, _)) = self.window.front() else {
            self.current = None;
            return None;
        };
        let duration_s = (t - start_t).max(0.0);
        let min_s = f64::from(cfg.min_ms) / 1000.0;

        if self.window.len() >= 2 && duration_s >= min_s {
            let count = self.window.len() as f64;
            let (sum_x, sum_y) = self
                .window
                .iter()
                .fold((0.0, 0.0), |(sx, sy), &(_, px, py)| (sx + px, sy + py));
            let fix = Fixation {
                start_t,
                duration_s,
                x: sum_x / count,
                y: sum_y / count,
            };
            self.current = Some(fix);
            Some(fix)
        } else {
            self.current = None;
            None
        }
    }

    #[must_use]
    pub fn current(&self) -> Option<Fixation> {
        self.current
    }

    pub fn reset(&mut self) {
        self.window.clear();
        self.current = None;
    }
}
