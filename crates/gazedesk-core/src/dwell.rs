use crate::config::ClickConfig;
use crate::types::{DwellPhase, RectI32};

pub const BLINK_DWELL_SUPPRESSION_S: f64 = 0.600;
pub const MAX_DWELL_DRAG_S: f64 = 30.0;
const SCROLL_INTERVAL_S: f64 = 0.200;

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
    arm_t: Option<f64>,
    dwell_start_t: Option<f64>,
    cooldown_until: f64,
    last_anchor: Option<(f64, f64)>,
    drag_active: bool,
    drag_start_t: Option<f64>,
    last_scroll_t: Option<f64>,
}

impl DwellTracker {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(
        &mut self,
        now: f64,
        x: f64,
        y: f64,
        in_fixation: bool,
        cfg: &ClickConfig,
    ) -> Option<DwellFire> {
        if !now.is_finite() || !x.is_finite() || !y.is_finite() {
            self.phase = DwellPhase::Idle;
            self.progress = 0.0;
            return None;
        }

        if now + 1e-9 < self.suppressed_until {
            self.phase = DwellPhase::Idle;
            self.progress = 0.0;
            self.arm_t = None;
            self.dwell_start_t = None;
            return None;
        }

        let dwell_s = (f64::from(cfg.dwell_ms.max(100))) / 1000.0;
        let cooldown_s = f64::from(cfg.cooldown_ms) / 1000.0;

        if self.phase == DwellPhase::Fire {
            self.phase = if cooldown_s > 0.0 && now + 1e-9 < self.cooldown_until {
                DwellPhase::Cooldown
            } else {
                DwellPhase::Idle
            };
            self.progress = 0.0;
        }

        if self.phase == DwellPhase::Cooldown {
            if now + 1e-9 < self.cooldown_until {
                self.progress = 0.0;
                return None;
            }
            self.phase = DwellPhase::Idle;
            self.progress = 0.0;
            self.arm_t = None;
            self.dwell_start_t = None;
            return None;
        }

        if !in_fixation {
            self.phase = DwellPhase::Idle;
            self.progress = 0.0;
            self.arm_t = None;
            self.dwell_start_t = None;
            self.last_anchor = None;
            return None;
        }

        match self.phase {
            DwellPhase::Idle => {
                self.phase = DwellPhase::Armed;
                self.progress = 0.0;
                self.arm_t = Some(now);
                self.dwell_start_t = Some(now);
                self.last_anchor = Some((x, y));
                None
            }
            DwellPhase::Armed => {
                let start = self.dwell_start_t.unwrap_or(now);
                if now > start {
                    self.phase = DwellPhase::Dwelling;
                    let elapsed = (now - start).max(0.0);
                    if elapsed + 1e-9 >= dwell_s {
                        return Some(self.trigger_fire(now, x, y, cooldown_s));
                    }
                    self.progress = (elapsed / dwell_s).clamp(0.0, 1.0) as f32;
                } else {
                    self.progress = 0.0;
                }
                None
            }
            DwellPhase::Dwelling => {
                let start = self.dwell_start_t.unwrap_or(now);
                let elapsed = (now - start).max(0.0);
                if elapsed + 1e-9 >= dwell_s {
                    Some(self.trigger_fire(now, x, y, cooldown_s))
                } else {
                    self.progress = (elapsed / dwell_s).clamp(0.0, 1.0) as f32;
                    None
                }
            }
            DwellPhase::Fire | DwellPhase::Cooldown => None,
        }
    }

    fn trigger_fire(&mut self, now: f64, x: f64, y: f64, cooldown_s: f64) -> DwellFire {
        self.phase = DwellPhase::Fire;
        self.progress = 1.0;
        self.arm_t = None;
        self.dwell_start_t = None;
        self.cooldown_until = now + cooldown_s.max(0.0);
        self.last_anchor = Some((x, y));
        DwellFire {
            x: x.round() as i32,
            y: y.round() as i32,
        }
    }

    pub fn suppress_until(&mut self, until: f64) {
        if until.is_finite() {
            self.suppressed_until = self.suppressed_until.max(until);
        }
        self.phase = DwellPhase::Idle;
        self.progress = 0.0;
        self.arm_t = None;
        self.dwell_start_t = None;
    }

    pub fn suppress_blink(&mut self, now: f64) {
        if now.is_finite() {
            self.suppress_until(now + BLINK_DWELL_SUPPRESSION_S);
        }
    }

    #[must_use]
    pub fn is_suppressed(&self, now: f64) -> bool {
        now.is_finite() && now < self.suppressed_until
    }

    pub fn start_drag(&mut self, now: f64) {
        self.drag_active = true;
        self.drag_start_t = Some(now);
    }

    pub fn end_drag(&mut self) {
        self.drag_active = false;
        self.drag_start_t = None;
    }

    #[must_use]
    pub fn is_drag_active(&self) -> bool {
        self.drag_active
    }

    /// Returns `true` if a dwell-initiated drag exceeded the 30 s safety timeout and was auto-cancelled.
    pub fn check_drag_timeout(&mut self, now: f64) -> bool {
        if self.drag_active {
            if let Some(start) = self.drag_start_t {
                if now.is_finite() && now - start >= MAX_DWELL_DRAG_S {
                    self.end_drag();
                    self.reset();
                    return true;
                }
            }
        }
        false
    }

    /// Computes gaze scroll notches when in Scroll mode and gazing into the top or bottom third
    /// of the active monitor. Middle third is a safe reading deadzone.
    pub fn update_scroll(
        &mut self,
        now: f64,
        gaze_y: f64,
        monitor_rect: RectI32,
        in_scroll_mode: bool,
        paused: bool,
    ) -> Option<i32> {
        if !in_scroll_mode
            || paused
            || !now.is_finite()
            || !gaze_y.is_finite()
            || now < self.suppressed_until
            || monitor_rect.height <= 0
        {
            self.last_scroll_t = None;
            return None;
        }

        let top = f64::from(monitor_rect.y);
        let h = f64::from(monitor_rect.height);
        let rel = ((gaze_y - top) / h).clamp(0.0, 1.0);

        let notches = if rel < 1.0 / 3.0 {
            let depth = ((1.0 / 3.0 - rel) / (1.0 / 3.0)).clamp(0.0, 1.0);
            if depth > 0.65 {
                2
            } else {
                1
            }
        } else if rel > 2.0 / 3.0 {
            let depth = ((rel - 2.0 / 3.0) / (1.0 / 3.0)).clamp(0.0, 1.0);
            if depth > 0.65 {
                -2
            } else {
                -1
            }
        } else {
            self.last_scroll_t = None;
            return None;
        };

        match self.last_scroll_t {
            Some(prev) if now - prev < SCROLL_INTERVAL_S => None,
            _ => {
                self.last_scroll_t = Some(now);
                Some(notches)
            }
        }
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
        self.arm_t = None;
        self.dwell_start_t = None;
        self.cooldown_until = 0.0;
        self.last_anchor = None;
        self.last_scroll_t = None;
    }

    pub fn reset_all(&mut self) {
        self.reset();
        self.end_drag();
    }
}
