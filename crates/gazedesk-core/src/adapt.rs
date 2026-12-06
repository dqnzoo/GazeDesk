use std::collections::VecDeque;

use crate::model::{fit_best_model, CalibrationSample, GazeModel};
use crate::types::{Observation, RectI32};

pub const MAX_ADAPT_SAMPLES: usize = 200;
pub const MIN_REFIT_INTERVAL_S: f64 = 60.0;
pub const MIN_ADAPT_CONFIDENCE: f32 = 0.6;
pub const MAX_ADAPT_TARGET_AREA_PX2: i64 = 40_000;
pub const MAX_ERROR_DEGRADATION_RATIO: f64 = 1.10;
pub const DRIFT_CENTER_THRESHOLD: f32 = 0.12;
pub const DRIFT_SCALE_THRESHOLD: f32 = 0.15;
pub const DRIFT_POSE_DEG_THRESHOLD: f32 = 8.0;

#[derive(Debug, Clone)]
pub struct AdaptationSample {
    pub t: f64,
    pub features: [f64; 15],
    pub target_x: f64,
    pub target_y: f64,
}

#[derive(Debug, Clone)]
pub struct BaselineEnvelope {
    pub face_center: [f32; 2],
    pub face_scale: f32,
    pub head_pose: [f32; 3],
}

pub struct RefitOutcome {
    pub attempted: bool,
    pub accepted: bool,
    pub model: Option<Box<dyn GazeModel>>,
    pub baseline_error_px: Option<f64>,
    pub candidate_error_px: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct AdaptationManager {
    samples: VecDeque<AdaptationSample>,
    calibration_samples: Vec<CalibrationSample>,
    baseline: Option<BaselineEnvelope>,
    last_refit_t: Option<f64>,
    drift_detected: bool,
}

impl AdaptationManager {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_calibration_samples(&mut self, samples: Vec<CalibrationSample>, now: f64) {
        if !samples.is_empty() {
            let mut cxs: Vec<f64> = samples.iter().map(|s| s.features[9]).collect();
            let mut cys: Vec<f64> = samples.iter().map(|s| s.features[10]).collect();
            let mut scales: Vec<f64> = samples.iter().map(|s| s.features[11]).collect();
            let mut yaws: Vec<f64> = samples.iter().map(|s| s.features[6]).collect();
            let mut pitches: Vec<f64> = samples.iter().map(|s| s.features[7]).collect();
            let mut rolls: Vec<f64> = samples.iter().map(|s| s.features[8]).collect();

            self.baseline = Some(BaselineEnvelope {
                face_center: [median_f64(&mut cxs) as f32, median_f64(&mut cys) as f32],
                face_scale: median_f64(&mut scales) as f32,
                head_pose: [
                    median_f64(&mut yaws) as f32,
                    median_f64(&mut pitches) as f32,
                    median_f64(&mut rolls) as f32,
                ],
            });
        }
        self.calibration_samples = samples;
        self.last_refit_t = Some(now);
        self.drift_detected = false;
    }

    pub fn set_baseline_envelope(&mut self, center: [f32; 2], scale: f32, pose: [f32; 3]) {
        self.baseline = Some(BaselineEnvelope {
            face_center: center,
            face_scale: scale,
            head_pose: pose,
        });
        self.drift_detected = false;
    }

    pub fn recenter_baseline_from_features(&mut self, features: &[f64; 15]) {
        if !features[6..12].iter().all(|v| v.is_finite()) {
            return;
        }
        self.baseline = Some(BaselineEnvelope {
            face_center: [features[9] as f32, features[10] as f32],
            face_scale: features[11] as f32,
            head_pose: [features[6] as f32, features[7] as f32, features[8] as f32],
        });
        self.drift_detected = false;
    }

    pub fn record_if_eligible(
        &mut self,
        sample: AdaptationSample,
        confidence: f32,
        target_area_px2: i64,
        had_preceding_fixation: bool,
    ) -> bool {
        if !had_preceding_fixation
            || confidence <= MIN_ADAPT_CONFIDENCE
            || target_area_px2 <= 0
            || target_area_px2 >= MAX_ADAPT_TARGET_AREA_PX2
        {
            return false;
        }
        if !sample.t.is_finite()
            || !sample.target_x.is_finite()
            || !sample.target_y.is_finite()
            || !sample.features.iter().all(|v| v.is_finite())
        {
            return false;
        }
        self.record_confirmed_click(sample);
        true
    }

    pub fn record_confirmed_click(&mut self, sample: AdaptationSample) {
        if self.samples.len() >= MAX_ADAPT_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn try_refit(
        &mut self,
        now: f64,
        current_model: &dyn GazeModel,
        bounds: RectI32,
    ) -> RefitOutcome {
        if !now.is_finite() || self.samples.len() < 8 {
            return RefitOutcome {
                attempted: false,
                accepted: false,
                model: None,
                baseline_error_px: None,
                candidate_error_px: None,
            };
        }
        if let Some(last_t) = self.last_refit_t {
            if now - last_t < MIN_REFIT_INTERVAL_S {
                return RefitOutcome {
                    attempted: false,
                    accepted: false,
                    model: None,
                    baseline_error_px: None,
                    candidate_error_px: None,
                };
            }
        }

        let mut train_adapt = Vec::new();
        let mut held_out = Vec::new();
        let stride = if self.samples.len() >= 16 { 4 } else { 3 };
        for (idx, s) in self.samples.iter().enumerate() {
            let age_s = (now - s.t).max(0.0);
            let recency_w = (-age_s / 300.0).exp().clamp(0.25, 1.0);
            let cs = CalibrationSample {
                features: s.features,
                target_x: s.target_x,
                target_y: s.target_y,
                weight: recency_w,
            };
            if idx % stride == stride - 1 {
                held_out.push(cs);
            } else {
                train_adapt.push(cs);
            }
        }

        if held_out.len() < 2 || train_adapt.len() + self.calibration_samples.len() < 4 {
            return RefitOutcome {
                attempted: false,
                accepted: false,
                model: None,
                baseline_error_px: None,
                candidate_error_px: None,
            };
        }

        let adapt_weight_sum: f64 = train_adapt.iter().map(|s| s.weight).sum();
        let mut train_all = Vec::with_capacity(self.calibration_samples.len() + train_adapt.len());
        if !self.calibration_samples.is_empty() {
            let cal_floor_per_sample =
                ((0.40 * adapt_weight_sum) / (self.calibration_samples.len() as f64)).max(1.0);
            for c in &self.calibration_samples {
                train_all.push(CalibrationSample {
                    features: c.features,
                    target_x: c.target_x,
                    target_y: c.target_y,
                    weight: c.weight.max(cal_floor_per_sample),
                });
            }
        }
        train_all.extend(train_adapt);

        self.last_refit_t = Some(now);

        let baseline_err = mean_error_px(current_model, &held_out, bounds);
        let Ok(candidate) = fit_best_model(&train_all) else {
            return RefitOutcome {
                attempted: true,
                accepted: false,
                model: None,
                baseline_error_px: Some(baseline_err),
                candidate_error_px: None,
            };
        };
        let candidate_err = mean_error_px(candidate.as_ref(), &held_out, bounds);

        if candidate_err > baseline_err * MAX_ERROR_DEGRADATION_RATIO + 1e-6 {
            return RefitOutcome {
                attempted: true,
                accepted: false,
                model: None,
                baseline_error_px: Some(baseline_err),
                candidate_error_px: Some(candidate_err),
            };
        }

        RefitOutcome {
            attempted: true,
            accepted: true,
            model: Some(candidate),
            baseline_error_px: Some(baseline_err),
            candidate_error_px: Some(candidate_err),
        }
    }

    pub fn maybe_refit(
        &mut self,
        now: f64,
        current_model: &dyn GazeModel,
        bounds: RectI32,
    ) -> Option<Box<dyn GazeModel>> {
        let outcome = self.try_refit(now, current_model, bounds);
        if outcome.accepted {
            outcome.model
        } else {
            None
        }
    }

    #[must_use]
    pub fn check_drift(&mut self, obs: &Observation) -> bool {
        let Some(ref base) = self.baseline else {
            return self.drift_detected;
        };
        if !obs.face_found || obs.quality <= 0.2 {
            return self.drift_detected;
        }

        let center_drifted = obs.face_center.is_some_and(|c| {
            (c[0] - base.face_center[0]).hypot(c[1] - base.face_center[1]) > DRIFT_CENTER_THRESHOLD
        });

        let scale_drifted = obs.face_scale.is_some_and(|s| {
            base.face_scale > 1e-4
                && ((s - base.face_scale).abs() / base.face_scale) > DRIFT_SCALE_THRESHOLD
        });

        let pose_drifted = obs.head_pose.is_some_and(|p| {
            (p[0] - base.head_pose[0]).abs() > DRIFT_POSE_DEG_THRESHOLD
                || (p[1] - base.head_pose[1]).abs() > DRIFT_POSE_DEG_THRESHOLD
                || (p[2] - base.head_pose[2]).abs() > DRIFT_POSE_DEG_THRESHOLD
        });

        self.drift_detected = center_drifted || scale_drifted || pose_drifted;
        self.drift_detected
    }

    #[must_use]
    pub fn is_drift_detected(&self) -> bool {
        self.drift_detected
    }

    #[must_use]
    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    #[must_use]
    pub fn calibration_sample_count(&self) -> usize {
        self.calibration_samples.len()
    }

    #[must_use]
    pub fn baseline_envelope(&self) -> Option<&BaselineEnvelope> {
        self.baseline.as_ref()
    }

    pub fn reset(&mut self) {
        self.samples.clear();
        self.calibration_samples.clear();
        self.baseline = None;
        self.last_refit_t = None;
        self.drift_detected = false;
    }
}

fn mean_error_px(model: &dyn GazeModel, samples: &[CalibrationSample], bounds: RectI32) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let total: f64 = samples
        .iter()
        .map(|s| {
            let (px, py, _) = model.predict(&s.features, bounds);
            (px - s.target_x).hypot(py - s.target_y)
        })
        .sum();
    total / (samples.len() as f64)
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
