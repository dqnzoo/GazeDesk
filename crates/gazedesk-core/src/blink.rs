use std::collections::VecDeque;

use crate::config::ClickConfig;
use crate::types::{GazeSample, Observation};

const BASELINE_WINDOW_S: f64 = 10.0;
const MAX_BASELINE_SAMPLES: usize = 400;
const GAZE_BUFFER_S: f64 = 0.500;
const MAX_GAZE_SAMPLES: usize = 64;
const PRE_ONSET_LATCH_S: f64 = 0.150;
const POST_REOPEN_HOLD_S: f64 = 0.120;
const DOUBLE_BLINK_MAX_GAP_S: f64 = 0.450;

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlinkOutput {
    pub event: Option<BlinkEvent>,
    pub blinking: bool,
    pub latched_gaze: Option<(f64, f64)>,
    pub ear_baseline: Option<[f32; 2]>,
}

#[derive(Debug, Clone, Copy, Default)]
enum EyePhase {
    #[default]
    Open,
    BothClosed {
        onset_t: f64,
        latched: Option<GazeSample>,
    },
    WinkLeftClosed {
        onset_t: f64,
        latched: Option<GazeSample>,
        right_stayed_open: bool,
    },
    WinkRightClosed {
        onset_t: f64,
        latched: Option<GazeSample>,
        left_stayed_open: bool,
    },
}

#[derive(Debug, Clone, Copy)]
struct PendingDouble {
    reopen_t: f64,
    latched: Option<GazeSample>,
}

#[derive(Debug, Clone, Default)]
pub struct BlinkDetector {
    baseline: Option<[f32; 2]>,
    baseline_window: VecDeque<(f64, f32, f32)>,
    gaze_buffer: VecDeque<GazeSample>,
    phase: EyePhase,
    pending_double: Option<PendingDouble>,
    last_reopen_t: Option<f64>,
    last_reopen_latched: Option<GazeSample>,
    last_t: Option<f64>,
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
        gaze: Option<(f64, f64)>,
        cfg: &ClickConfig,
    ) -> BlinkOutput {
        let sample = gaze.map(|(x, y)| GazeSample {
            t: obs.t,
            x,
            y,
            confidence: obs.quality,
            valid: obs.face_found,
        });
        self.update_sample(obs, sample, cfg)
    }

    pub fn update_sample(
        &mut self,
        obs: &Observation,
        gaze: Option<GazeSample>,
        cfg: &ClickConfig,
    ) -> BlinkOutput {
        if let Some(prev_t) = self.last_t {
            if obs.t < prev_t {
                self.reset_transient();
            }
        }
        self.last_t = Some(obs.t);

        // Maintain 500 ms ring buffer of valid GazeSamples.
        if let Some(sample) = gaze {
            if sample.valid && sample.x.is_finite() && sample.y.is_finite() {
                self.gaze_buffer.push_back(sample);
                while self.gaze_buffer.len() > MAX_GAZE_SAMPLES {
                    self.gaze_buffer.pop_front();
                }
            }
        }
        while let Some(front) = self.gaze_buffer.front() {
            if obs.t - front.t > GAZE_BUFFER_S + 1e-9 {
                self.gaze_buffer.pop_front();
            } else {
                break;
            }
        }

        if matches!(self.phase, EyePhase::Open) {
            if let Some(pending) = self.pending_double {
                if obs.t - pending.reopen_t >= DOUBLE_BLINK_MAX_GAP_S {
                    self.pending_double = None;
                }
            }
        }

        if !obs.face_found {
            self.phase = EyePhase::Open;
            self.update_blinking_flag(obs.t);
            return self.build_output(None);
        }

        let [Some(ear_l), Some(ear_r)] = obs.ear else {
            self.phase = EyePhase::Open;
            self.update_blinking_flag(obs.t);
            return self.build_output(None);
        };
        if !ear_l.is_finite() || !ear_r.is_finite() {
            self.update_blinking_flag(obs.t);
            return self.build_output(None);
        }

        // Update 10 s rolling median baseline while eyes are open.
        if matches!(self.phase, EyePhase::Open) {
            let can_seed = match self.baseline {
                None => ear_l >= 0.12 && ear_r >= 0.12,
                Some([bl, br]) => ear_l >= 0.75 * bl && ear_r >= 0.75 * br,
            };
            if can_seed {
                self.baseline_window.push_back((obs.t, ear_l, ear_r));
                while self.baseline_window.len() > MAX_BASELINE_SAMPLES {
                    self.baseline_window.pop_front();
                }
                while let Some(&(t0, _, _)) = self.baseline_window.front() {
                    if obs.t - t0 > BASELINE_WINDOW_S {
                        self.baseline_window.pop_front();
                    } else {
                        break;
                    }
                }
                if !self.baseline_window.is_empty() {
                    self.baseline = Some(compute_median_ear(&self.baseline_window));
                }
            }
        }

        let Some([bl, br]) = self.baseline else {
            self.update_blinking_flag(obs.t);
            return self.build_output(None);
        };
        if bl <= 0.0 || br <= 0.0 {
            self.update_blinking_flag(obs.t);
            return self.build_output(None);
        }

        let l_closed = ear_l < 0.60 * bl;
        let r_closed = ear_r < 0.60 * br;
        let l_reopened = ear_l > 0.75 * bl;
        let r_reopened = ear_r > 0.75 * br;
        let l_wide = ear_l > 0.85 * bl;
        let r_wide = ear_r > 0.85 * br;

        let mut emitted = None;

        match self.phase {
            EyePhase::Open => {
                if l_closed && r_closed {
                    let latched = self.latch_gaze_at(obs.t);
                    self.phase = EyePhase::BothClosed {
                        onset_t: obs.t,
                        latched,
                    };
                } else if cfg.wink && l_closed && r_wide {
                    let latched = self.latch_gaze_at(obs.t);
                    self.phase = EyePhase::WinkLeftClosed {
                        onset_t: obs.t,
                        latched,
                        right_stayed_open: true,
                    };
                } else if cfg.wink && r_closed && l_wide {
                    let latched = self.latch_gaze_at(obs.t);
                    self.phase = EyePhase::WinkRightClosed {
                        onset_t: obs.t,
                        latched,
                        left_stayed_open: true,
                    };
                }
            }
            EyePhase::BothClosed { onset_t, latched } => {
                if l_reopened && r_reopened {
                    self.phase = EyePhase::Open;
                    self.last_reopen_t = Some(obs.t);
                    self.last_reopen_latched = latched;
                    let dur_ms = (obs.t - onset_t) * 1000.0;

                    if cfg.double_blink && (80.0..=400.0).contains(&dur_ms) {
                        if let Some(prev) = self.pending_double {
                            if onset_t - prev.reopen_t < DOUBLE_BLINK_MAX_GAP_S {
                                self.pending_double = None;
                                emitted = Some(BlinkEvent {
                                    t: obs.t,
                                    kind: BlinkKind::Double,
                                    latched_gaze: prev.latched.or(latched),
                                });
                            } else {
                                self.pending_double = Some(PendingDouble {
                                    reopen_t: obs.t,
                                    latched,
                                });
                            }
                        } else {
                            self.pending_double = Some(PendingDouble {
                                reopen_t: obs.t,
                                latched,
                            });
                        }
                    } else {
                        self.pending_double = None;
                        let long_min = f64::from(cfg.long_blink_ms.max(600));
                        if dur_ms >= long_min && dur_ms <= 1500.0 {
                            emitted = Some(BlinkEvent {
                                t: obs.t,
                                kind: BlinkKind::Long,
                                latched_gaze: latched,
                            });
                        }
                    }
                }
            }
            EyePhase::WinkLeftClosed {
                onset_t,
                latched,
                right_stayed_open,
            } => {
                if r_closed {
                    self.phase = EyePhase::BothClosed { onset_t, latched };
                } else if l_reopened {
                    self.phase = EyePhase::Open;
                    self.last_reopen_t = Some(obs.t);
                    self.last_reopen_latched = latched;
                    let dur_ms = (obs.t - onset_t) * 1000.0;
                    if cfg.wink && right_stayed_open && r_wide && (400.0..=2000.0).contains(&dur_ms)
                    {
                        emitted = Some(BlinkEvent {
                            t: obs.t,
                            kind: BlinkKind::WinkLeft,
                            latched_gaze: latched,
                        });
                    }
                } else if !r_wide {
                    self.phase = EyePhase::WinkLeftClosed {
                        onset_t,
                        latched,
                        right_stayed_open: false,
                    };
                }
            }
            EyePhase::WinkRightClosed {
                onset_t,
                latched,
                left_stayed_open,
            } => {
                if l_closed {
                    self.phase = EyePhase::BothClosed { onset_t, latched };
                } else if r_reopened {
                    self.phase = EyePhase::Open;
                    self.last_reopen_t = Some(obs.t);
                    self.last_reopen_latched = latched;
                    let dur_ms = (obs.t - onset_t) * 1000.0;
                    if cfg.wink && left_stayed_open && l_wide && (400.0..=2000.0).contains(&dur_ms)
                    {
                        emitted = Some(BlinkEvent {
                            t: obs.t,
                            kind: BlinkKind::WinkRight,
                            latched_gaze: latched,
                        });
                    }
                } else if !l_wide {
                    self.phase = EyePhase::WinkRightClosed {
                        onset_t,
                        latched,
                        left_stayed_open: false,
                    };
                }
            }
        }

        self.update_blinking_flag(obs.t);
        self.build_output(emitted)
    }

    fn build_output(&self, event: Option<BlinkEvent>) -> BlinkOutput {
        let active_latched = match self.phase {
            EyePhase::Open => {
                if self.blinking {
                    self.last_reopen_latched
                } else {
                    None
                }
            }
            EyePhase::BothClosed { latched, .. }
            | EyePhase::WinkLeftClosed { latched, .. }
            | EyePhase::WinkRightClosed { latched, .. } => latched,
        };
        let latched_gaze = event
            .and_then(|e| e.latched_gaze)
            .or(active_latched)
            .map(|s| (s.x, s.y));
        BlinkOutput {
            event,
            blinking: self.blinking,
            latched_gaze,
            ear_baseline: self.baseline,
        }
    }

    fn update_blinking_flag(&mut self, now: f64) {
        let closed = !matches!(self.phase, EyePhase::Open);
        let post_hold = self
            .last_reopen_t
            .is_some_and(|rt| now >= rt && (now - rt) <= POST_REOPEN_HOLD_S + 1e-9);
        if !closed && !post_hold {
            self.last_reopen_latched = None;
        }
        self.blinking = closed || post_hold;
    }

    fn latch_gaze_at(&self, onset_t: f64) -> Option<GazeSample> {
        let target_t = onset_t - PRE_ONSET_LATCH_S;
        self.gaze_buffer
            .iter()
            .filter(|s| s.t <= onset_t + 1e-9)
            .min_by(|a, b| {
                let da = (a.t - target_t).abs();
                let db = (b.t - target_t).abs();
                da.total_cmp(&db).then_with(|| a.t.total_cmp(&b.t))
            })
            .copied()
    }

    fn reset_transient(&mut self) {
        self.baseline_window.clear();
        self.gaze_buffer.clear();
        self.phase = EyePhase::Open;
        self.pending_double = None;
        self.last_reopen_t = None;
        self.last_reopen_latched = None;
        self.blinking = false;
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

fn compute_median_ear(samples: &VecDeque<(f64, f32, f32)>) -> [f32; 2] {
    let mut ls: Vec<f32> = samples.iter().map(|s| s.1).collect();
    let mut rs: Vec<f32> = samples.iter().map(|s| s.2).collect();
    [median_f32(&mut ls), median_f32(&mut rs)]
}

fn median_f32(vals: &mut [f32]) -> f32 {
    vals.sort_by(f32::total_cmp);
    let n = vals.len();
    if n == 0 {
        return 0.0;
    }
    if n % 2 == 1 {
        vals[n / 2]
    } else {
        0.5 * (vals[n / 2 - 1] + vals[n / 2])
    }
}
