use rand::{rngs::StdRng, Rng, SeedableRng};

use crate::config::{CalibrationConfig, CalibrationMethod};
use crate::features::feature_vector_15;
use crate::model::{fit_best_model, CalibrationSample, GazeModel};
use crate::types::{
    CalibrationPhase, CalibrationPointEvent, CalibrationResult, Observation, RectI32,
    RegionAccuracy,
};

pub const CALIBRATION_SEED: u64 = 0x4741_5A45;
pub const SHRINK_ANIMATION_MS: u32 = 600;
const REMINDER_DURATION_S: f64 = 0.50;
const STAGE_TRANSITION_REMINDER_S: f64 = 1.40;
const MAX_FIXATION_SETTLE_EXTEND_S: f64 = 0.45;
const SETTLE_FIXATION_IRIS_DISPERSION: f64 = 0.028;
const MIN_CAL_FRAME_QUALITY: f32 = 0.30;
const MIN_VALID_FRAMES_CAL: usize = 15;
const MIN_VALID_FRAMES_VAL: usize = 5;
const MAX_POINT_RETRIES: u8 = 2;
const GOOD_THRESHOLD_PX: f64 = 60.0;
const OK_THRESHOLD_PX: f64 = 110.0;

#[derive(Debug, Clone)]
pub struct CalibrationOutput {
    pub point_event: Option<CalibrationPointEvent>,
    pub completed: Option<CalibrationResult>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CalibrationMode {
    Inactive,
    Full,
    QuickCorrection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CalibrationPass {
    EyesOnlyPass,
    HeadOnlyPass,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    Inactive,
    Reminder { start_t: f64, duration_s: f64 },
    CalSettle { start_t: f64 },
    CalCollect { start_t: f64 },
    ValSettle { start_t: f64 },
    ValCollect { start_t: f64 },
}

pub struct CalibrationManager {
    mode: CalibrationMode,
    method: CalibrationMethod,
    pass: CalibrationPass,
    stage: Stage,
    monitor_rect: RectI32,
    cal_points: Vec<(i32, i32)>,
    head_points: Vec<(i32, i32)>,
    val_points: Vec<(String, i32, i32)>,
    index: usize,
    retries: u8,
    settle_frames: Vec<[f64; 15]>,
    point_frames: Vec<[f64; 15]>,
    last_obs_t: Option<f64>,
    collected_samples: Vec<CalibrationSample>,
    val_errors: Vec<RegionAccuracy>,
    fitted_model: Option<Box<dyn GazeModel>>,
    fitted_model_json: Option<String>,
    quick_median_features: Option<[f64; 15]>,
}

impl Default for CalibrationManager {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for CalibrationManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CalibrationManager")
            .field("mode", &self.mode)
            .field("stage", &self.stage)
            .field("index", &self.index)
            .field("cal_points", &self.cal_points.len())
            .field("val_points", &self.val_points.len())
            .field("has_fitted_model", &self.fitted_model.is_some())
            .finish()
    }
}

impl CalibrationManager {
    #[must_use]
    pub fn new() -> Self {
        Self {
            mode: CalibrationMode::Inactive,
            method: CalibrationMethod::HeadAndEye,
            pass: CalibrationPass::EyesOnlyPass,
            stage: Stage::Inactive,
            monitor_rect: RectI32 {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            cal_points: Vec::new(),
            head_points: Vec::new(),
            val_points: Vec::new(),
            index: 0,
            retries: 0,
            settle_frames: Vec::new(),
            point_frames: Vec::new(),
            last_obs_t: None,
            collected_samples: Vec::new(),
            val_errors: Vec::new(),
            fitted_model: None,
            fitted_model_json: None,
            quick_median_features: None,
        }
    }

    fn current_pass_points(&self) -> &[(i32, i32)] {
        match self.pass {
            CalibrationPass::EyesOnlyPass => &self.cal_points,
            CalibrationPass::HeadOnlyPass => &self.head_points,
        }
    }

    fn stage_meta(&self, is_val: bool) -> (Option<String>, Option<String>) {
        if self.mode == CalibrationMode::QuickCorrection {
            return (
                Some("quick_correction".to_owned()),
                Some("Look directly at the center dot".to_owned()),
            );
        }
        if is_val {
            return (
                Some("validating".to_owned()),
                Some(if self.method == CalibrationMethod::HeadAndEye {
                    "Validating combined Head + Eye accuracy — look naturally at each dot"
                        .to_owned()
                } else {
                    "Validating accuracy — look steadily at each dot".to_owned()
                }),
            );
        }
        match (self.method, self.pass) {
            (CalibrationMethod::EyesOnly, _) => (
                Some("eyes_only".to_owned()),
                Some("Hold your head still — look at each dot with your eyes".to_owned()),
            ),
            (CalibrationMethod::HeadAndEye, CalibrationPass::EyesOnlyPass) => (
                Some("eyes_only".to_owned()),
                Some("Stage 1 of 2 (Eyes Only): Hold your head still and move only your eyes to look at the dot".to_owned()),
            ),
            (CalibrationMethod::HeadAndEye, CalibrationPass::HeadOnlyPass) => (
                Some("head_only".to_owned()),
                Some("Stage 2 of 2 (Head Only): Keep eyes relaxed ahead and point your nose toward the dot".to_owned()),
            ),
        }
    }

    fn make_point_event(
        &self,
        index: usize,
        total: usize,
        (x, y): (i32, i32),
        phase: CalibrationPhase,
        progress: f32,
    ) -> CalibrationPointEvent {
        let (stage, instruction) = match phase {
            CalibrationPhase::Complete => (Some("complete".to_owned()), None),
            CalibrationPhase::Cancelled => (Some("cancelled".to_owned()), None),
            CalibrationPhase::Validating => self.stage_meta(true),
            _ => self.stage_meta(false),
        };
        CalibrationPointEvent {
            index,
            total,
            x,
            y,
            phase,
            progress,
            stage,
            instruction,
        }
    }

    pub fn start(
        &mut self,
        cfg: &CalibrationConfig,
        monitor_rect: RectI32,
        now: f64,
    ) -> CalibrationPointEvent {
        self.mode = CalibrationMode::Full;
        self.method = cfg.mode;
        self.pass = CalibrationPass::EyesOnlyPass;
        self.stage = Stage::Reminder {
            start_t: now,
            duration_s: REMINDER_DURATION_S,
        };
        self.monitor_rect = monitor_rect;
        self.cal_points = generate_calibration_pattern(cfg.points, monitor_rect);
        self.head_points = if cfg.mode == CalibrationMethod::HeadAndEye {
            generate_head_sweep_pattern(monitor_rect)
        } else {
            Vec::new()
        };
        self.val_points = generate_validation_points(monitor_rect);
        self.index = 0;
        self.retries = 0;
        self.settle_frames.clear();
        self.point_frames.clear();
        self.last_obs_t = None;
        self.collected_samples.clear();
        self.val_errors.clear();
        self.fitted_model = None;
        self.fitted_model_json = None;
        self.quick_median_features = None;

        let (x, y) = self.cal_points[0];
        self.make_point_event(
            0,
            self.cal_points.len(),
            (x, y),
            CalibrationPhase::Reminder,
            0.0,
        )
    }

    pub fn start_quick_correction(
        &mut self,
        monitor_rect: RectI32,
        now: f64,
    ) -> CalibrationPointEvent {
        let cx = monitor_rect.x + monitor_rect.width / 2;
        let cy = monitor_rect.y + monitor_rect.height / 2;
        self.mode = CalibrationMode::QuickCorrection;
        self.pass = CalibrationPass::EyesOnlyPass;
        self.stage = Stage::CalSettle { start_t: now };
        self.monitor_rect = monitor_rect;
        self.cal_points = vec![(cx, cy)];
        self.head_points.clear();
        self.val_points.clear();
        self.index = 0;
        self.retries = 0;
        self.settle_frames.clear();
        self.point_frames.clear();
        self.last_obs_t = None;
        self.collected_samples.clear();
        self.val_errors.clear();
        self.quick_median_features = None;

        self.make_point_event(0, 1, (cx, cy), CalibrationPhase::Settle, 0.0)
    }

    pub fn cancel(&mut self) -> Option<CalibrationPointEvent> {
        if !self.is_active() {
            return None;
        }
        let total = match self.stage {
            Stage::ValSettle { .. } | Stage::ValCollect { .. } => self.val_points.len(),
            _ => self.current_pass_points().len(),
        };
        let index = self.index;
        self.mode = CalibrationMode::Inactive;
        self.stage = Stage::Inactive;
        self.settle_frames.clear();
        self.point_frames.clear();
        Some(self.make_point_event(index, total, (0, 0), CalibrationPhase::Cancelled, 0.0))
    }

    pub fn step(
        &mut self,
        now: f64,
        obs: Option<&Observation>,
        cfg: &CalibrationConfig,
    ) -> CalibrationOutput {
        self.step_with_model(now, obs, cfg, None)
    }

    pub fn step_with_model(
        &mut self,
        now: f64,
        obs: Option<&Observation>,
        cfg: &CalibrationConfig,
        current_model: Option<&dyn GazeModel>,
    ) -> CalibrationOutput {
        if !self.is_active() || !now.is_finite() {
            return CalibrationOutput {
                point_event: None,
                completed: None,
            };
        }

        let settle_s = f64::from(cfg.settle_ms + cfg.display_latency_ms) / 1000.0;
        let collect_s = f64::from(cfg.collect_ms.max(100)) / 1000.0;

        match self.stage {
            Stage::Inactive => CalibrationOutput {
                point_event: None,
                completed: None,
            },
            Stage::Reminder {
                start_t,
                duration_s,
            } => {
                let elapsed = (now - start_t).max(0.0);
                let active_pts = self.current_pass_points();
                let total = active_pts.len();
                let (x, y) = active_pts[self.index];
                if elapsed >= duration_s {
                    self.stage = Stage::CalSettle { start_t: now };
                    self.settle_frames.clear();
                    CalibrationOutput {
                        point_event: Some(self.make_point_event(
                            self.index,
                            total,
                            (x, y),
                            CalibrationPhase::Settle,
                            0.0,
                        )),
                        completed: None,
                    }
                } else {
                    CalibrationOutput {
                        point_event: Some(self.make_point_event(
                            self.index,
                            total,
                            (x, y),
                            CalibrationPhase::Reminder,
                            (elapsed / duration_s.max(1e-3)).clamp(0.0, 1.0) as f32,
                        )),
                        completed: None,
                    }
                }
            }
            Stage::CalSettle { start_t } => {
                Self::maybe_push_valid_frame(
                    &mut self.settle_frames,
                    &mut self.last_obs_t,
                    obs,
                    MIN_CAL_FRAME_QUALITY,
                );
                let elapsed = (now - start_t).max(0.0);
                let total = self.current_pass_points().len();
                let (x, y) = self.current_pass_points()[self.index];
                let fixation_ready = self.is_settle_fixated();
                let timed_out = elapsed >= settle_s + MAX_FIXATION_SETTLE_EXTEND_S;
                if elapsed >= settle_s && (fixation_ready || timed_out) {
                    self.stage = Stage::CalCollect { start_t: now };
                    self.settle_frames.clear();
                    self.point_frames.clear();
                    self.maybe_collect_frame(obs);
                    CalibrationOutput {
                        point_event: Some(self.make_point_event(
                            self.index,
                            total,
                            (x, y),
                            CalibrationPhase::Collect,
                            0.0,
                        )),
                        completed: None,
                    }
                } else {
                    let progress = if settle_s > 0.0 {
                        (elapsed / settle_s).clamp(0.0, 1.0) as f32
                    } else {
                        1.0
                    };
                    CalibrationOutput {
                        point_event: Some(self.make_point_event(
                            self.index,
                            total,
                            (x, y),
                            CalibrationPhase::Settle,
                            progress,
                        )),
                        completed: None,
                    }
                }
            }
            Stage::CalCollect { start_t } => {
                self.maybe_collect_frame(obs);
                let elapsed = (now - start_t).max(0.0);
                let total = self.current_pass_points().len();
                let (x, y) = self.current_pass_points()[self.index];
                if elapsed < collect_s {
                    return CalibrationOutput {
                        point_event: Some(self.make_point_event(
                            self.index,
                            total,
                            (x, y),
                            CalibrationPhase::Collect,
                            (elapsed / collect_s).clamp(0.0, 1.0) as f32,
                        )),
                        completed: None,
                    };
                }

                // Collection window finished for current calibration point.
                if self.point_frames.len() < MIN_VALID_FRAMES_CAL {
                    if self.retries < MAX_POINT_RETRIES {
                        self.retries += 1;
                        self.settle_frames.clear();
                        self.point_frames.clear();
                        self.stage = Stage::CalSettle { start_t: now };
                        return CalibrationOutput {
                            point_event: Some(self.make_point_event(
                                self.index,
                                total,
                                (x, y),
                                CalibrationPhase::Settle,
                                0.0,
                            )),
                            completed: None,
                        };
                    }
                    return self.finish_failed(format!(
                        "Insufficient valid gaze frames at calibration point {} ({} < {}).",
                        self.index + 1,
                        self.point_frames.len(),
                        MIN_VALID_FRAMES_CAL
                    ));
                }

                let centroid_feat = robust_inlier_centroid(&self.point_frames);

                if self.mode == CalibrationMode::QuickCorrection {
                    return self.finish_quick_correction(centroid_feat, x, y, current_model);
                }

                let sample_weight = if self.pass == CalibrationPass::HeadOnlyPass {
                    (self.cal_points.len() as f64 / self.head_points.len().max(1) as f64)
                        .clamp(1.0, 2.5)
                } else {
                    1.0
                };
                self.collected_samples.push(CalibrationSample {
                    features: centroid_feat,
                    target_x: f64::from(x),
                    target_y: f64::from(y),
                    weight: sample_weight,
                });
                self.retries = 0;
                self.settle_frames.clear();
                self.point_frames.clear();

                if self.index + 1 < total {
                    self.index += 1;
                    self.stage = Stage::CalSettle { start_t: now };
                    let (nx, ny) = self.current_pass_points()[self.index];
                    return CalibrationOutput {
                        point_event: Some(self.make_point_event(
                            self.index,
                            total,
                            (nx, ny),
                            CalibrationPhase::Settle,
                            0.0,
                        )),
                        completed: None,
                    };
                }

                // Transition to Stage 2 (Head-Only Sweep) if configured and just completed Stage 1 (Eyes-Only).
                if self.method == CalibrationMethod::HeadAndEye
                    && self.pass == CalibrationPass::EyesOnlyPass
                    && !self.head_points.is_empty()
                {
                    self.pass = CalibrationPass::HeadOnlyPass;
                    self.index = 0;
                    self.retries = 0;
                    self.stage = Stage::Reminder {
                        start_t: now,
                        duration_s: STAGE_TRANSITION_REMINDER_S,
                    };
                    let (hx, hy) = self.head_points[0];
                    return CalibrationOutput {
                        point_event: Some(self.make_point_event(
                            0,
                            self.head_points.len(),
                            (hx, hy),
                            CalibrationPhase::Reminder,
                            0.0,
                        )),
                        completed: None,
                    };
                }

                // All calibration points collected: fit model via LOOCV and begin 5-pt validation.
                match fit_best_model(&self.collected_samples) {
                    Ok(model) => {
                        self.fitted_model_json = model.to_json().ok();
                        self.fitted_model = Some(model);
                        self.index = 0;
                        self.retries = 0;
                        self.settle_frames.clear();
                        self.stage = Stage::ValSettle { start_t: now };
                        let (_, vx, vy) = self.val_points[0];
                        CalibrationOutput {
                            point_event: Some(self.make_point_event(
                                0,
                                self.val_points.len(),
                                (vx, vy),
                                CalibrationPhase::Validating,
                                0.0,
                            )),
                            completed: None,
                        }
                    }
                    Err(err) => self.finish_failed(format!("Gaze model fitting failed: {err}")),
                }
            }
            Stage::ValSettle { start_t } => {
                let elapsed = (now - start_t).max(0.0);
                let total_pt_s = (settle_s + collect_s).max(1e-3);
                if elapsed >= settle_s {
                    self.stage = Stage::ValCollect { start_t: now };
                    self.point_frames.clear();
                    self.maybe_collect_frame(obs);
                }
                let (_, vx, vy) = self.val_points[self.index];
                CalibrationOutput {
                    point_event: Some(self.make_point_event(
                        self.index,
                        self.val_points.len(),
                        (vx, vy),
                        CalibrationPhase::Validating,
                        (elapsed / total_pt_s).clamp(0.0, 1.0) as f32,
                    )),
                    completed: None,
                }
            }
            Stage::ValCollect { start_t } => {
                self.maybe_collect_frame(obs);
                let elapsed = (now - start_t).max(0.0);
                let total_pt_s = (settle_s + collect_s).max(1e-3);
                if elapsed < collect_s {
                    let (_, vx, vy) = self.val_points[self.index];
                    return CalibrationOutput {
                        point_event: Some(self.make_point_event(
                            self.index,
                            self.val_points.len(),
                            (vx, vy),
                            CalibrationPhase::Validating,
                            ((settle_s + elapsed) / total_pt_s).clamp(0.0, 1.0) as f32,
                        )),
                        completed: None,
                    };
                }

                if self.point_frames.len() < MIN_VALID_FRAMES_VAL {
                    if self.retries < MAX_POINT_RETRIES {
                        self.retries += 1;
                        self.point_frames.clear();
                        self.stage = Stage::ValSettle { start_t: now };
                        let (_, vx, vy) = self.val_points[self.index];
                        return CalibrationOutput {
                            point_event: Some(self.make_point_event(
                                self.index,
                                self.val_points.len(),
                                (vx, vy),
                                CalibrationPhase::Validating,
                                0.0,
                            )),
                            completed: None,
                        };
                    }
                    return self.finish_failed(format!(
                        "Insufficient valid gaze frames during validation point {}.",
                        self.index + 1
                    ));
                }

                let centroid_feat = robust_inlier_centroid(&self.point_frames);
                let (region, vx, vy) = self.val_points[self.index].clone();
                let Some(ref model) = self.fitted_model else {
                    return self.finish_failed("Internal error: fitted model missing".to_owned());
                };
                let (px, py, _) = model.predict(&centroid_feat, self.monitor_rect);
                let err_px = (px - f64::from(vx)).hypot(py - f64::from(vy));
                self.val_errors.push(RegionAccuracy {
                    region,
                    median_error_px: err_px,
                    rating: rate_error(err_px).to_owned(),
                });

                self.retries = 0;
                self.point_frames.clear();

                if self.index + 1 < self.val_points.len() {
                    self.index += 1;
                    self.stage = Stage::ValSettle { start_t: now };
                    let (_, nvx, nvy) = self.val_points[self.index];
                    return CalibrationOutput {
                        point_event: Some(self.make_point_event(
                            self.index,
                            self.val_points.len(),
                            (nvx, nvy),
                            CalibrationPhase::Validating,
                            0.0,
                        )),
                        completed: None,
                    };
                }

                // All 5 validation points finished.
                let mut errs: Vec<f64> =
                    self.val_errors.iter().map(|r| r.median_error_px).collect();
                let median_error_px = median_f64(&mut errs);
                let rating = rate_error(median_error_px).to_owned();
                let passed = median_error_px < OK_THRESHOLD_PX;
                let model_kind = model.kind_name().to_owned();
                let regions = std::mem::take(&mut self.val_errors);

                self.mode = CalibrationMode::Inactive;
                self.stage = Stage::Inactive;

                CalibrationOutput {
                    point_event: Some(self.make_point_event(
                        self.val_points.len().saturating_sub(1),
                        self.val_points.len(),
                        (vx, vy),
                        CalibrationPhase::Complete,
                        1.0,
                    )),
                    completed: Some(CalibrationResult {
                        median_error_px,
                        rating: rating.clone(),
                        model_kind: model_kind.clone(),
                        regions,
                        passed,
                        message: if passed {
                            format!(
                                "Calibration complete ({model_kind}): median error {median_error_px:.1} px ({rating})."
                            )
                        } else {
                            format!(
                                "Calibration accuracy poor ({median_error_px:.1} px); recalibration recommended."
                            )
                        },
                    }),
                }
            }
        }
    }

    fn is_settle_fixated(&self) -> bool {
        let len = self.settle_frames.len();
        if len < 3 {
            return true;
        }
        let tail = &self.settle_frames[len - 3..];
        let mut min_ix = f64::INFINITY;
        let mut max_ix = f64::NEG_INFINITY;
        let mut min_iy = f64::INFINITY;
        let mut max_iy = f64::NEG_INFINITY;
        for f in tail {
            min_ix = min_ix.min(f[4]);
            max_ix = max_ix.max(f[4]);
            min_iy = min_iy.min(f[5]);
            max_iy = max_iy.max(f[5]);
        }
        (max_ix - min_ix).hypot(max_iy - min_iy) <= SETTLE_FIXATION_IRIS_DISPERSION
    }

    fn maybe_push_valid_frame(
        target: &mut Vec<[f64; 15]>,
        last_obs_t: &mut Option<f64>,
        obs: Option<&Observation>,
        min_quality: f32,
    ) {
        let Some(o) = obs else {
            return;
        };
        if !o.face_found || o.quality < min_quality {
            return;
        }
        if o.iris_offset[0].is_none() && o.iris_offset[1].is_none() {
            return;
        }
        if last_obs_t.is_some_and(|lt| (o.t - lt).abs() < 1e-9) {
            return;
        }
        if let Some(vec15) = feature_vector_15(o) {
            if vec15.iter().all(|v| v.is_finite()) {
                *last_obs_t = Some(o.t);
                target.push(vec15);
            }
        }
    }

    fn maybe_collect_frame(&mut self, obs: Option<&Observation>) {
        Self::maybe_push_valid_frame(
            &mut self.point_frames,
            &mut self.last_obs_t,
            obs,
            MIN_CAL_FRAME_QUALITY,
        );
    }

    fn finish_quick_correction(
        &mut self,
        median_feat: [f64; 15],
        tx: i32,
        ty: i32,
        current_model: Option<&dyn GazeModel>,
    ) -> CalibrationOutput {
        self.quick_median_features = Some(median_feat);
        self.mode = CalibrationMode::Inactive;
        self.stage = Stage::Inactive;
        self.point_frames.clear();

        let base_model = current_model.or(self.fitted_model.as_deref());
        let Some(base) = base_model else {
            return CalibrationOutput {
                point_event: Some(self.make_point_event(
                    0,
                    1,
                    (tx, ty),
                    CalibrationPhase::Complete,
                    1.0,
                )),
                completed: Some(CalibrationResult {
                    median_error_px: 0.0,
                    rating: "poor".to_owned(),
                    model_kind: "none".to_owned(),
                    regions: Vec::new(),
                    passed: false,
                    message: "No calibrated gaze model available for quick bias correction."
                        .to_owned(),
                }),
            };
        };

        let mut updated = base.clone_box();
        let (px, py, _) = updated.predict(&median_feat, self.monitor_rect);
        let dx = f64::from(tx) - px;
        let dy = f64::from(ty) - py;
        updated.apply_bias_offset(dx, dy);
        let (ax, ay, _) = updated.predict(&median_feat, self.monitor_rect);
        let residual = (ax - f64::from(tx)).hypot(ay - f64::from(ty));
        let rating = rate_error(residual).to_owned();
        let model_kind = updated.kind_name().to_owned();
        self.fitted_model_json = updated.to_json().ok();
        self.fitted_model = Some(updated);

        CalibrationOutput {
            point_event: Some(self.make_point_event(
                0,
                1,
                (tx, ty),
                CalibrationPhase::Complete,
                1.0,
            )),
            completed: Some(CalibrationResult {
                median_error_px: residual,
                rating: rating.clone(),
                model_kind,
                regions: vec![RegionAccuracy {
                    region: "center".to_owned(),
                    median_error_px: residual,
                    rating,
                }],
                passed: residual < OK_THRESHOLD_PX,
                message: format!("Quick bias correction applied (dx={dx:.1}, dy={dy:.1} px)."),
            }),
        }
    }

    fn finish_failed(&mut self, message: String) -> CalibrationOutput {
        let total = match self.stage {
            Stage::ValSettle { .. } | Stage::ValCollect { .. } => self.val_points.len(),
            _ => self.current_pass_points().len(),
        };
        let index = self.index;
        self.mode = CalibrationMode::Inactive;
        self.stage = Stage::Inactive;
        self.settle_frames.clear();
        self.point_frames.clear();
        CalibrationOutput {
            point_event: Some(self.make_point_event(
                index,
                total,
                (0, 0),
                CalibrationPhase::Complete,
                1.0,
            )),
            completed: Some(CalibrationResult {
                median_error_px: 9999.0,
                rating: "poor".to_owned(),
                model_kind: "none".to_owned(),
                regions: Vec::new(),
                passed: false,
                message,
            }),
        }
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.mode != CalibrationMode::Inactive
    }

    #[must_use]
    pub fn fitted_model(&self) -> Option<&dyn GazeModel> {
        self.fitted_model.as_deref()
    }

    pub fn take_fitted_model(&mut self) -> Option<Box<dyn GazeModel>> {
        self.fitted_model.take()
    }

    #[must_use]
    pub fn fitted_model_json(&self) -> Option<&str> {
        self.fitted_model_json.as_deref()
    }

    #[must_use]
    pub fn calibration_samples(&self) -> &[CalibrationSample] {
        &self.collected_samples
    }

    #[must_use]
    pub fn quick_median_features(&self) -> Option<[f64; 15]> {
        self.quick_median_features
    }

    #[must_use]
    pub fn points(&self) -> &[(i32, i32)] {
        &self.cal_points
    }
}

/// Generates a 5-point Head Sweep pattern (center + 4 corners) spanning full head yaw & pitch.
#[must_use]
pub fn generate_head_sweep_pattern(rect: RectI32) -> Vec<(i32, i32)> {
    let w = f64::from(rect.width.max(100));
    let h = f64::from(rect.height.max(100));
    let x0 = rect.x + (w * 0.08).round() as i32;
    let x2 = rect.x + rect.width - (w * 0.08).round() as i32;
    let cx = rect.x + rect.width / 2;
    let y0 = rect.y + (h * 0.08).round() as i32;
    let y2 = rect.y + rect.height - (h * 0.08).round() as i32;
    let cy = rect.y + rect.height / 2;
    vec![(cx, cy), (x0, y0), (x2, y0), (x0, y2), (x2, y2)]
}

#[must_use]
pub fn generate_calibration_pattern(points: u8, rect: RectI32) -> Vec<(i32, i32)> {
    let w = f64::from(rect.width.max(100));
    let h = f64::from(rect.height.max(100));
    let x0 = rect.x + (w * 0.08).round() as i32;
    let x2 = rect.x + rect.width - (w * 0.08).round() as i32;
    let x1 = rect.x + rect.width / 2;
    let y0 = rect.y + (h * 0.08).round() as i32;
    let y2 = rect.y + rect.height - (h * 0.08).round() as i32;
    let y1 = rect.y + rect.height / 2;

    match points {
        4 => vec![(x0, y0), (x2, y0), (x0, y2), (x2, y2)],
        13 => {
            let x_q1 = rect.x + (w * 0.29).round() as i32;
            let x_q3 = rect.x + (w * 0.71).round() as i32;
            let y_q1 = rect.y + (h * 0.29).round() as i32;
            let y_q3 = rect.y + (h * 0.71).round() as i32;
            vec![
                (x0, y0),
                (x1, y0),
                (x2, y0),
                (x_q1, y_q1),
                (x_q3, y_q1),
                (x0, y1),
                (x1, y1),
                (x2, y1),
                (x_q1, y_q3),
                (x_q3, y_q3),
                (x0, y2),
                (x1, y2),
                (x2, y2),
            ]
        }
        _ => vec![
            (x0, y0),
            (x1, y0),
            (x2, y0),
            (x0, y1),
            (x1, y1),
            (x2, y1),
            (x0, y2),
            (x1, y2),
            (x2, y2),
        ],
    }
}

#[must_use]
pub fn generate_validation_points(rect: RectI32) -> Vec<(String, i32, i32)> {
    let mut rng = StdRng::seed_from_u64(CALIBRATION_SEED);
    let w = f64::from(rect.width.max(100));
    let h = f64::from(rect.height.max(100));
    let min_x = rect.x + (w * 0.08).round() as i32;
    let max_x = rect.x + rect.width - (w * 0.08).round() as i32;
    let min_y = rect.y + (h * 0.08).round() as i32;
    let max_y = rect.y + rect.height - (h * 0.08).round() as i32;

    let anchors = [
        ("top-left", 0.24, 0.24),
        ("top-right", 0.76, 0.24),
        ("center", 0.50, 0.50),
        ("bottom-left", 0.24, 0.76),
        ("bottom-right", 0.76, 0.76),
    ];

    anchors
        .into_iter()
        .map(|(label, fx, fy)| {
            let jx: f64 = rng.gen_range(-0.04..=0.04);
            let jy: f64 = rng.gen_range(-0.04..=0.04);
            let px = (rect.x + (w * (fx + jx)).round() as i32).clamp(min_x, max_x);
            let py = (rect.y + (h * (fy + jy)).round() as i32).clamp(min_y, max_y);
            (label.to_owned(), px, py)
        })
        .collect()
}

fn rate_error(err_px: f64) -> &'static str {
    if !err_px.is_finite() || err_px >= OK_THRESHOLD_PX {
        "poor"
    } else if err_px < GOOD_THRESHOLD_PX {
        "good"
    } else {
        "ok"
    }
}

/// Rejects >2.5 MAD outliers across core iris/pose channels and returns a trimmed mean centroid
/// for lower quantization noise per calibration dot.
#[must_use]
pub fn robust_inlier_centroid(frames: &[[f64; 15]]) -> [f64; 15] {
    if frames.is_empty() {
        return [0.0; 15];
    }
    if frames.len() == 1 {
        return frames[0];
    }
    let channels = [0usize, 1, 2, 3, 4, 5, 6, 7];
    let mut medians = [0.0f64; 8];
    let mut thresholds = [0.0f64; 8];
    for (idx, &ch) in channels.iter().enumerate() {
        let mut vals: Vec<f64> = frames.iter().map(|f| f[ch]).collect();
        let med = median_f64(&mut vals);
        let mut devs: Vec<f64> = frames.iter().map(|f| (f[ch] - med).abs()).collect();
        let mad = median_f64(&mut devs);
        let floor = if ch < 6 { 0.005 } else { 0.5 };
        medians[idx] = med;
        thresholds[idx] = 2.5 * (1.4826 * mad).max(floor);
    }
    let inliers: Vec<&[f64; 15]> = frames
        .iter()
        .filter(|f| {
            channels
                .iter()
                .enumerate()
                .all(|(idx, &ch)| (f[ch] - medians[idx]).abs() <= thresholds[idx])
        })
        .collect();
    let source: Vec<&[f64; 15]> = if inliers.is_empty() {
        frames.iter().collect()
    } else {
        inliers
    };
    let n = source.len() as f64;
    let mut out = [0.0f64; 15];
    for (dim, slot) in out.iter_mut().enumerate() {
        *slot = source.iter().map(|f| f[dim]).sum::<f64>() / n;
    }
    out
}

/// Filters out frames deviating by > 2.5 MAD on core iris/pose channels and returns per-feature median.
#[must_use]
pub fn reject_mad_outliers_and_median(frames: &[[f64; 15]]) -> [f64; 15] {
    if frames.is_empty() {
        return [0.0; 15];
    }
    if frames.len() == 1 {
        return frames[0];
    }

    // Core channels: left_ix, left_iy, right_ix, right_iy, avg_ix, avg_iy, yaw, pitch.
    let channels = [0usize, 1, 2, 3, 4, 5, 6, 7];
    let mut medians = [0.0f64; 8];
    let mut thresholds = [0.0f64; 8];

    for (idx, &ch) in channels.iter().enumerate() {
        let mut vals: Vec<f64> = frames.iter().map(|f| f[ch]).collect();
        let med = median_f64(&mut vals);
        let mut devs: Vec<f64> = frames.iter().map(|f| (f[ch] - med).abs()).collect();
        let mad = median_f64(&mut devs);
        let floor = if ch < 6 { 0.005 } else { 0.5 };
        medians[idx] = med;
        thresholds[idx] = 2.5 * (1.4826 * mad).max(floor);
    }

    let inliers: Vec<&[f64; 15]> = frames
        .iter()
        .filter(|f| {
            channels
                .iter()
                .enumerate()
                .all(|(idx, &ch)| (f[ch] - medians[idx]).abs() <= thresholds[idx])
        })
        .collect();

    let source: Vec<&[f64; 15]> = if inliers.is_empty() {
        frames.iter().collect()
    } else {
        inliers
    };

    let mut out = [0.0f64; 15];
    for (dim, slot) in out.iter_mut().enumerate() {
        let mut vals: Vec<f64> = source.iter().map(|f| f[dim]).collect();
        *slot = median_f64(&mut vals);
    }
    out
}

fn median_f64(vals: &mut [f64]) -> f64 {
    vals.sort_by(f64::total_cmp);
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
