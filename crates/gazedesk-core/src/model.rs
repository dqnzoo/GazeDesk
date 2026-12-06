use nalgebra::{DMatrix, DVector};
use serde::{Deserialize, Serialize};

use crate::types::RectI32;

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum ModelError {
    #[error("insufficient calibration samples: {0}")]
    InsufficientSamples(usize),
    #[error("model fitting failed: {0}")]
    FitFailed(String),
    #[error("model serialization error: {0}")]
    Serialization(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationSample {
    pub features: [f64; 15],
    pub target_x: f64,
    pub target_y: f64,
    pub weight: f64,
}

impl CalibrationSample {
    #[must_use]
    pub fn unweighted(features: [f64; 15], target_x: f64, target_y: f64) -> Self {
        Self {
            features,
            target_x,
            target_y,
            weight: 1.0,
        }
    }
}

pub trait GazeModel: Send + Sync {
    fn kind_name(&self) -> &'static str;
    fn predict(&self, features: &[f64; 15], bounds: RectI32) -> (f64, f64, f32);
    fn predict_unclamped(&self, features: &[f64; 15]) -> (f64, f64, f32) {
        self.predict(
            features,
            RectI32 {
                x: -1_000_000,
                y: -1_000_000,
                width: 2_000_000,
                height: 2_000_000,
            },
        )
    }
    fn to_json(&self) -> Result<String, ModelError>;
    fn apply_bias_offset(&mut self, dx: f64, dy: f64);
    fn clone_box(&self) -> Box<dyn GazeModel>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FeatureScaler {
    mean: [f64; 14],
    scale: [f64; 14],
}

/// Physical minimum standard-deviation floors for `[left_ix, left_iy, right_ix, right_iy,
/// avg_ix, avg_iy, yaw, pitch, roll, cx, cy, scale, inv_scale, avg_ear]` so low-variance
/// calibration poses do not amplify post-calibration head movements by 10x+.
const MIN_FEATURE_SD: [f64; 14] = [
    0.015, 0.012, // left_ix, left_iy
    0.015, 0.012, // right_ix, right_iy
    0.015, 0.012, // avg_ix, avg_iy
    5.0, 4.0, 4.0, // yaw, pitch, roll (deg)
    0.03, 0.03, // face_center x, y
    0.02, 1.0,  // face_scale, 1/face_scale
    0.03, // avg_ear
];

/// Feature-importance weights for isotropic-preventing RBF distance in `KernelRidgeModel`.
const RBF_FEATURE_WEIGHTS: [f64; 14] = [
    1.4, 1.4, // left eye iris
    1.4, 1.4, // right eye iris
    2.0, 2.0, // binocular average iris (primary gaze signal)
    1.4, 1.4, 0.4, // head yaw, pitch, roll
    0.8, 0.8, // face center x, y
    0.6, 0.6, // distance scale, 1/scale
    0.2, // ear (nuisance channel)
];

impl FeatureScaler {
    fn fit(samples: &[CalibrationSample]) -> Self {
        let mut mean = [0.0f64; 14];
        let mut sum_w = 0.0f64;
        for s in samples {
            let w = s.weight.max(1e-6);
            sum_w += w;
            for (j, m) in mean.iter_mut().enumerate() {
                *m += w * s.features[j];
            }
        }
        if sum_w > 0.0 {
            for m in &mut mean {
                *m /= sum_w;
            }
        }

        let mut var = [0.0f64; 14];
        for s in samples {
            let w = s.weight.max(1e-6);
            for (j, v) in var.iter_mut().enumerate() {
                let d = s.features[j] - mean[j];
                *v += w * d * d;
            }
        }

        let mut scale = [1.0f64; 14];
        for j in 0..14 {
            let v = if sum_w > 0.0 { var[j] / sum_w } else { 0.0 };
            let sd = v.sqrt();
            scale[j] = sd.max(MIN_FEATURE_SD[j]);
        }

        Self { mean, scale }
    }

    fn transform(&self, features: &[f64; 15]) -> [f64; 14] {
        let mut z = [0.0f64; 14];
        for j in 0..14 {
            z[j] = (features[j] - self.mean[j]) / self.scale[j];
        }
        z
    }
}

const MAHA_DIM: usize = 8; // z[4..12]: avg_ix, avg_iy, yaw, pitch, roll, cx, cy, scale

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MahalanobisEnvelope {
    cov_inv: Vec<f64>, // 8x8 row-major
}

impl MahalanobisEnvelope {
    fn fit(standardized: &[[f64; 14]], weights: &[f64]) -> Self {
        let mut cov = DMatrix::<f64>::zeros(MAHA_DIM, MAHA_DIM);
        let mut sum_w = 0.0f64;
        for (z, &w) in standardized.iter().zip(weights.iter()) {
            let w = w.max(1e-6);
            sum_w += w;
            for r in 0..MAHA_DIM {
                for c in 0..MAHA_DIM {
                    cov[(r, c)] += w * z[4 + r] * z[4 + c];
                }
            }
        }
        if sum_w > 0.0 {
            cov /= sum_w;
        }
        for i in 0..MAHA_DIM {
            cov[(i, i)] += 0.05;
        }
        let inv = cov
            .cholesky()
            .map(|ch| ch.inverse())
            .unwrap_or_else(|| DMatrix::<f64>::identity(MAHA_DIM, MAHA_DIM));
        let mut flat = Vec::with_capacity(MAHA_DIM * MAHA_DIM);
        for r in 0..MAHA_DIM {
            for c in 0..MAHA_DIM {
                flat.push(inv[(r, c)]);
            }
        }
        Self { cov_inv: flat }
    }

    fn confidence(&self, z: &[f64; 14], quality: f64) -> f32 {
        let q = if quality.is_finite() {
            quality.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if self.cov_inv.len() != MAHA_DIM * MAHA_DIM {
            return q as f32;
        }
        let mut d2 = 0.0f64;
        for r in 0..MAHA_DIM {
            let zr = z[4 + r];
            let mut row_dot = 0.0f64;
            for c in 0..MAHA_DIM {
                row_dot += self.cov_inv[r * MAHA_DIM + c] * z[4 + c];
            }
            d2 += zr * row_dot;
        }
        let d_dim = MAHA_DIM as f64;
        let excess = (d2.max(0.0) - d_dim).max(0.0);
        let maha = (-excess / (2.0 * d_dim)).exp();
        (maha * q).clamp(0.0, 1.0) as f32
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LinearRidgeParams {
    scaler: FeatureScaler,
    envelope: MahalanobisEnvelope,
    weights_x: Vec<f64>,
    weights_y: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RidgeGazeModel {
    pub bias_x: f64,
    pub bias_y: f64,
    #[serde(default)]
    params: Option<LinearRidgeParams>,
}

impl Default for RidgeGazeModel {
    fn default() -> Self {
        Self {
            bias_x: 960.0,
            bias_y: 540.0,
            params: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractionRidgeModel {
    pub bias_x: f64,
    pub bias_y: f64,
    params: LinearRidgeParams,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadEyeFusionModel {
    pub bias_x: f64,
    pub bias_y: f64,
    params: LinearRidgeParams,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KernelRidgeModel {
    pub bias_x: f64,
    pub bias_y: f64,
    mean_x: f64,
    mean_y: f64,
    gamma: f64,
    scaler: FeatureScaler,
    envelope: MahalanobisEnvelope,
    support_z: Vec<[f64; 14]>,
    alpha_x: Vec<f64>,
    alpha_y: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SerializedGazeModel {
    RidgePoly2(RidgeGazeModel),
    InteractionRidge(InteractionRidgeModel),
    HeadEyeFusion(HeadEyeFusionModel),
    KernelRidgeRbf(KernelRidgeModel),
}

/// Compact 20-term physics-informed Head + Eye vector fusion basis.
fn head_eye_fusion_expand(z: &[f64; 14]) -> Vec<f64> {
    vec![
        1.0,
        // Eye-in-head normalized ray + quadratic screen perspective curvature
        z[4],
        z[5],
        z[0],
        z[1],
        z[2],
        z[3],
        z[4] * z[4],
        z[5] * z[5],
        z[4] * z[5],
        // Head pointing pose + position + inverse distance scale
        z[6],
        z[7],
        z[8],
        z[9],
        z[10],
        z[12],
        // Head-eye & depth perspective coupling terms
        z[4] * z[6],
        z[5] * z[7],
        z[4] * z[12],
        z[5] * z[12],
    ]
}

fn poly2_expand(z: &[f64; 14]) -> Vec<f64> {
    let mut phi = Vec::with_capacity(57);
    phi.push(1.0);
    phi.extend_from_slice(z);
    for &v in z {
        phi.push(v * v);
    }
    for i in 4..12 {
        for j in (i + 1)..12 {
            phi.push(z[i] * z[j]);
        }
    }
    phi
}

fn interaction_expand(z: &[f64; 14]) -> Vec<f64> {
    let mut phi = Vec::with_capacity(35);
    phi.push(1.0);
    phi.extend_from_slice(z);
    phi.push(z[4] * z[5]);
    for j in 6..12 {
        phi.push(z[4] * z[j]);
        phi.push(z[5] * z[j]);
    }
    phi.push(z[6] * z[7]);
    phi.push(z[6] * z[11]);
    phi.push(z[7] * z[11]);
    phi.push(z[9] * z[11]);
    phi.push(z[10] * z[11]);
    phi.push(z[0] - z[2]);
    phi.push(z[1] - z[3]);
    phi
}

fn validate_samples(samples: &[CalibrationSample]) -> Result<(), ModelError> {
    if samples.len() < 4 {
        return Err(ModelError::InsufficientSamples(samples.len()));
    }
    for s in samples {
        if !s.target_x.is_finite()
            || !s.target_y.is_finite()
            || !s.weight.is_finite()
            || !s.features.iter().all(|v| v.is_finite())
        {
            return Err(ModelError::FitFailed(
                "non-finite calibration sample value".to_owned(),
            ));
        }
    }
    Ok(())
}

fn fit_linear_ridge_with_loocv<F>(
    samples: &[CalibrationSample],
    lambda: f64,
    expand: F,
) -> Result<(LinearRidgeParams, f64), ModelError>
where
    F: Fn(&[f64; 14]) -> Vec<f64>,
{
    validate_samples(samples)?;
    let n = samples.len();
    let scaler = FeatureScaler::fit(samples);
    let mut std_feats = Vec::with_capacity(n);
    let mut weights = Vec::with_capacity(n);
    let mut phis = Vec::with_capacity(n);
    let mut yx = DVector::<f64>::zeros(n);
    let mut yy = DVector::<f64>::zeros(n);

    for (i, s) in samples.iter().enumerate() {
        let z = scaler.transform(&s.features);
        phis.push(expand(&z));
        std_feats.push(z);
        weights.push(s.weight.max(1e-6));
        yx[i] = s.target_x;
        yy[i] = s.target_y;
    }

    let d = phis[0].len();
    let mut phi_mat = DMatrix::<f64>::zeros(n, d);
    let mut phi_w = DMatrix::<f64>::zeros(d, n);
    for i in 0..n {
        let w = weights[i];
        for j in 0..d {
            let v = phis[i][j];
            phi_mat[(i, j)] = v;
            phi_w[(j, i)] = w * v;
        }
    }

    let mut reg_mat = &phi_w * &phi_mat;
    // Keep bias term (index 0) lightly regularized so arbitrary screen coordinates fit cleanly.
    reg_mat[(0, 0)] += 1e-6;
    for j in 1..d {
        reg_mat[(j, j)] += lambda.max(1e-6);
    }

    let chol = reg_mat
        .cholesky()
        .ok_or_else(|| ModelError::FitFailed("Cholesky decomposition failed".to_owned()))?;

    let rhs_x = &phi_w * &yx;
    let rhs_y = &phi_w * &yy;
    let wx = chol.solve(&rhs_x);
    let wy = chol.solve(&rhs_y);

    // Exact LOOCV via hat matrix diagonal H_ii = w_i * phi_i^T * (Phi^T W Phi + lambda I)^-1 * phi_i.
    let inv_m = chol.inverse();
    let pred_x = &phi_mat * &wx;
    let pred_y = &phi_mat * &wy;
    let mut sum_sq_err = 0.0f64;
    for i in 0..n {
        let row_vec = DVector::from_iterator(d, phis[i].iter().copied());
        let h_ii = (weights[i] * row_vec.dot(&(&inv_m * &row_vec))).clamp(0.0, 0.9999);
        let denom = (1.0 - h_ii).max(1e-4);
        let ex = (yx[i] - pred_x[i]) / denom;
        let ey = (yy[i] - pred_y[i]) / denom;
        sum_sq_err += ex * ex + ey * ey;
    }
    let loocv_rmse = (sum_sq_err / (n as f64)).sqrt();

    let envelope = MahalanobisEnvelope::fit(&std_feats, &weights);
    let params = LinearRidgeParams {
        scaler,
        envelope,
        weights_x: wx.iter().copied().collect(),
        weights_y: wy.iter().copied().collect(),
    };
    Ok((params, loocv_rmse))
}

fn clamp_to_bounds(x: f64, y: f64, bounds: RectI32) -> (f64, f64) {
    let min_x = f64::from(bounds.x);
    let max_x = f64::from(bounds.x + bounds.width.max(0));
    let min_y = f64::from(bounds.y);
    let max_y = f64::from(bounds.y + bounds.height.max(0));
    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

fn predict_linear_unclamped<F>(
    params: &LinearRidgeParams,
    bias_x: f64,
    bias_y: f64,
    features: &[f64; 15],
    expand: F,
) -> (f64, f64, f32)
where
    F: Fn(&[f64; 14]) -> Vec<f64>,
{
    if !features[0..14].iter().all(|v| v.is_finite()) {
        return (bias_x, bias_y, 0.0);
    }
    let z = params.scaler.transform(features);
    let phi = expand(&z);
    let raw_x: f64 = phi
        .iter()
        .zip(params.weights_x.iter())
        .map(|(a, b)| a * b)
        .sum::<f64>()
        + bias_x;
    let raw_y: f64 = phi
        .iter()
        .zip(params.weights_y.iter())
        .map(|(a, b)| a * b)
        .sum::<f64>()
        + bias_y;
    let conf = params.envelope.confidence(&z, features[14]);
    (raw_x, raw_y, conf)
}

impl RidgeGazeModel {
    pub fn fit(samples: &[CalibrationSample], lambda: f64) -> Result<Self, ModelError> {
        let (model, _) = Self::fit_with_loocv(samples, lambda)?;
        Ok(model)
    }

    pub fn fit_with_loocv(
        samples: &[CalibrationSample],
        lambda: f64,
    ) -> Result<(Self, f64), ModelError> {
        let (params, loocv) = fit_linear_ridge_with_loocv(samples, lambda, poly2_expand)?;
        Ok((
            Self {
                bias_x: 0.0,
                bias_y: 0.0,
                params: Some(params),
            },
            loocv,
        ))
    }

    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|e| ModelError::Serialization(e.to_string()))?;
        if let Some(kind) = value.get("kind").and_then(|k| k.as_str()) {
            if kind != "ridge_poly2" {
                return Err(ModelError::Serialization(format!(
                    "expected ridge_poly2 model kind, got '{kind}'"
                )));
            }
            let tagged: SerializedGazeModel = serde_json::from_value(value)
                .map_err(|e| ModelError::Serialization(e.to_string()))?;
            match tagged {
                SerializedGazeModel::RidgePoly2(m) => Ok(m),
                _ => Err(ModelError::Serialization(
                    "expected ridge_poly2 model variant".to_owned(),
                )),
            }
        } else {
            serde_json::from_value(value).map_err(|e| ModelError::Serialization(e.to_string()))
        }
    }
}

impl GazeModel for RidgeGazeModel {
    fn kind_name(&self) -> &'static str {
        "ridge_poly2"
    }

    fn predict(&self, features: &[f64; 15], bounds: RectI32) -> (f64, f64, f32) {
        let (rx, ry, conf) = self.predict_unclamped(features);
        let (cx, cy) = clamp_to_bounds(rx, ry, bounds);
        (cx, cy, conf)
    }

    fn predict_unclamped(&self, features: &[f64; 15]) -> (f64, f64, f32) {
        if let Some(ref params) = self.params {
            predict_linear_unclamped(params, self.bias_x, self.bias_y, features, poly2_expand)
        } else {
            (self.bias_x, self.bias_y, 1.0)
        }
    }

    fn to_json(&self) -> Result<String, ModelError> {
        serde_json::to_string(&SerializedGazeModel::RidgePoly2(self.clone()))
            .map_err(|e| ModelError::Serialization(e.to_string()))
    }

    fn apply_bias_offset(&mut self, dx: f64, dy: f64) {
        if dx.is_finite() && dy.is_finite() {
            self.bias_x += dx;
            self.bias_y += dy;
        }
    }

    fn clone_box(&self) -> Box<dyn GazeModel> {
        Box::new(self.clone())
    }
}

impl InteractionRidgeModel {
    pub fn fit(samples: &[CalibrationSample], lambda: f64) -> Result<Self, ModelError> {
        let (model, _) = Self::fit_with_loocv(samples, lambda)?;
        Ok(model)
    }

    pub fn fit_with_loocv(
        samples: &[CalibrationSample],
        lambda: f64,
    ) -> Result<(Self, f64), ModelError> {
        let (params, loocv) = fit_linear_ridge_with_loocv(samples, lambda, interaction_expand)?;
        Ok((
            Self {
                bias_x: 0.0,
                bias_y: 0.0,
                params,
            },
            loocv,
        ))
    }

    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        if let Ok(SerializedGazeModel::InteractionRidge(m)) = serde_json::from_str(json) {
            return Ok(m);
        }
        serde_json::from_str(json).map_err(|e| ModelError::Serialization(e.to_string()))
    }
}

impl GazeModel for InteractionRidgeModel {
    fn kind_name(&self) -> &'static str {
        "interaction_ridge"
    }

    fn predict(&self, features: &[f64; 15], bounds: RectI32) -> (f64, f64, f32) {
        let (rx, ry, conf) = self.predict_unclamped(features);
        let (cx, cy) = clamp_to_bounds(rx, ry, bounds);
        (cx, cy, conf)
    }

    fn predict_unclamped(&self, features: &[f64; 15]) -> (f64, f64, f32) {
        predict_linear_unclamped(
            &self.params,
            self.bias_x,
            self.bias_y,
            features,
            interaction_expand,
        )
    }

    fn to_json(&self) -> Result<String, ModelError> {
        serde_json::to_string(&SerializedGazeModel::InteractionRidge(self.clone()))
            .map_err(|e| ModelError::Serialization(e.to_string()))
    }

    fn apply_bias_offset(&mut self, dx: f64, dy: f64) {
        if dx.is_finite() && dy.is_finite() {
            self.bias_x += dx;
            self.bias_y += dy;
        }
    }

    fn clone_box(&self) -> Box<dyn GazeModel> {
        Box::new(self.clone())
    }
}

impl HeadEyeFusionModel {
    pub fn fit(samples: &[CalibrationSample], lambda: f64) -> Result<Self, ModelError> {
        let (model, _) = Self::fit_with_loocv(samples, lambda)?;
        Ok(model)
    }

    pub fn fit_with_loocv(
        samples: &[CalibrationSample],
        lambda: f64,
    ) -> Result<(Self, f64), ModelError> {
        let (params, loocv) = fit_linear_ridge_with_loocv(samples, lambda, head_eye_fusion_expand)?;
        Ok((
            Self {
                bias_x: 0.0,
                bias_y: 0.0,
                params,
            },
            loocv,
        ))
    }

    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        if let Ok(SerializedGazeModel::HeadEyeFusion(m)) = serde_json::from_str(json) {
            return Ok(m);
        }
        serde_json::from_str(json).map_err(|e| ModelError::Serialization(e.to_string()))
    }
}

impl GazeModel for HeadEyeFusionModel {
    fn kind_name(&self) -> &'static str {
        "head_eye_fusion"
    }

    fn predict(&self, features: &[f64; 15], bounds: RectI32) -> (f64, f64, f32) {
        let (rx, ry, conf) = self.predict_unclamped(features);
        let (cx, cy) = clamp_to_bounds(rx, ry, bounds);
        (cx, cy, conf)
    }

    fn predict_unclamped(&self, features: &[f64; 15]) -> (f64, f64, f32) {
        predict_linear_unclamped(
            &self.params,
            self.bias_x,
            self.bias_y,
            features,
            head_eye_fusion_expand,
        )
    }

    fn to_json(&self) -> Result<String, ModelError> {
        serde_json::to_string(&SerializedGazeModel::HeadEyeFusion(self.clone()))
            .map_err(|e| ModelError::Serialization(e.to_string()))
    }

    fn apply_bias_offset(&mut self, dx: f64, dy: f64) {
        if dx.is_finite() && dy.is_finite() {
            self.bias_x += dx;
            self.bias_y += dy;
        }
    }

    fn clone_box(&self) -> Box<dyn GazeModel> {
        Box::new(self.clone())
    }
}

fn sq_dist_14(a: &[f64; 14], b: &[f64; 14]) -> f64 {
    let mut sum = 0.0f64;
    for i in 0..14 {
        let d = a[i] - b[i];
        sum += RBF_FEATURE_WEIGHTS[i] * d * d;
    }
    sum
}

impl KernelRidgeModel {
    pub fn fit(samples: &[CalibrationSample], gamma: f64, lambda: f64) -> Result<Self, ModelError> {
        let (model, _) = Self::fit_with_loocv(samples, gamma, lambda)?;
        Ok(model)
    }

    pub fn fit_with_loocv(
        samples: &[CalibrationSample],
        gamma: f64,
        lambda: f64,
    ) -> Result<(Self, f64), ModelError> {
        validate_samples(samples)?;
        let n = samples.len();
        let scaler = FeatureScaler::fit(samples);
        let mut support_z = Vec::with_capacity(n);
        let mut weights = Vec::with_capacity(n);
        let mut sum_w = 0.0f64;
        let mut mean_x = 0.0f64;
        let mut mean_y = 0.0f64;

        for s in samples {
            let w = s.weight.max(1e-6);
            support_z.push(scaler.transform(&s.features));
            weights.push(w);
            sum_w += w;
            mean_x += w * s.target_x;
            mean_y += w * s.target_y;
        }
        mean_x /= sum_w;
        mean_y /= sum_w;

        let gamma = gamma.max(1e-5);
        let lambda = lambda.max(1e-6);

        let mut k_mat = DMatrix::<f64>::zeros(n, n);
        let mut kw_mat = DMatrix::<f64>::zeros(n, n);
        let mut yx_w = DVector::<f64>::zeros(n);
        let mut yy_w = DVector::<f64>::zeros(n);

        for i in 0..n {
            let wi_sqrt = weights[i].sqrt();
            yx_w[i] = wi_sqrt * (samples[i].target_x - mean_x);
            yy_w[i] = wi_sqrt * (samples[i].target_y - mean_y);
            for j in i..n {
                let kij = (-gamma * sq_dist_14(&support_z[i], &support_z[j])).exp();
                k_mat[(i, j)] = kij;
                k_mat[(j, i)] = kij;
                let kwij = wi_sqrt * weights[j].sqrt() * kij;
                kw_mat[(i, j)] = kwij;
                kw_mat[(j, i)] = kwij;
            }
            kw_mat[(i, i)] += lambda;
        }

        let chol = kw_mat
            .cholesky()
            .ok_or_else(|| ModelError::FitFailed("RBF Kernel Cholesky failed".to_owned()))?;
        let beta_x = chol.solve(&yx_w);
        let beta_y = chol.solve(&yy_w);

        let mut alpha_x = vec![0.0f64; n];
        let mut alpha_y = vec![0.0f64; n];
        for i in 0..n {
            let wi_sqrt = weights[i].sqrt();
            alpha_x[i] = wi_sqrt * beta_x[i];
            alpha_y[i] = wi_sqrt * beta_y[i];
        }

        let ax_vec = DVector::from_column_slice(&alpha_x);
        let ay_vec = DVector::from_column_slice(&alpha_y);
        let pred_x = &k_mat * &ax_vec;
        let pred_y = &k_mat * &ay_vec;

        // Exact LOOCV shortcut: 1 - H_ii = lambda * (W^{1/2} K W^{1/2} + lambda I)^-1_{ii}.
        let inv_m = chol.inverse();
        let mut sum_sq_err = 0.0f64;
        for i in 0..n {
            let denom = (lambda * inv_m[(i, i)]).max(1e-4);
            let ex = ((samples[i].target_x - mean_x) - pred_x[i]) / denom;
            let ey = ((samples[i].target_y - mean_y) - pred_y[i]) / denom;
            sum_sq_err += ex * ex + ey * ey;
        }
        let loocv_rmse = (sum_sq_err / (n as f64)).sqrt();

        let envelope = MahalanobisEnvelope::fit(&support_z, &weights);
        let model = Self {
            bias_x: 0.0,
            bias_y: 0.0,
            mean_x,
            mean_y,
            gamma,
            scaler,
            envelope,
            support_z,
            alpha_x,
            alpha_y,
        };
        Ok((model, loocv_rmse))
    }

    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        if let Ok(SerializedGazeModel::KernelRidgeRbf(m)) = serde_json::from_str(json) {
            return Ok(m);
        }
        serde_json::from_str(json).map_err(|e| ModelError::Serialization(e.to_string()))
    }
}

impl GazeModel for KernelRidgeModel {
    fn kind_name(&self) -> &'static str {
        "kernel_ridge_rbf"
    }

    fn predict(&self, features: &[f64; 15], bounds: RectI32) -> (f64, f64, f32) {
        let (rx, ry, conf) = self.predict_unclamped(features);
        let (cx, cy) = clamp_to_bounds(rx, ry, bounds);
        (cx, cy, conf)
    }

    fn predict_unclamped(&self, features: &[f64; 15]) -> (f64, f64, f32) {
        if !features[0..14].iter().all(|v| v.is_finite()) {
            return (self.mean_x + self.bias_x, self.mean_y + self.bias_y, 0.0);
        }
        let z = self.scaler.transform(features);
        let mut sx = self.mean_x + self.bias_x;
        let mut sy = self.mean_y + self.bias_y;
        for (i, sz) in self.support_z.iter().enumerate() {
            let k = (-self.gamma * sq_dist_14(&z, sz)).exp();
            sx += k * self.alpha_x[i];
            sy += k * self.alpha_y[i];
        }
        let conf = self.envelope.confidence(&z, features[14]);
        (sx, sy, conf)
    }

    fn to_json(&self) -> Result<String, ModelError> {
        serde_json::to_string(&SerializedGazeModel::KernelRidgeRbf(self.clone()))
            .map_err(|e| ModelError::Serialization(e.to_string()))
    }

    fn apply_bias_offset(&mut self, dx: f64, dy: f64) {
        if dx.is_finite() && dy.is_finite() {
            self.bias_x += dx;
            self.bias_y += dy;
        }
    }

    fn clone_box(&self) -> Box<dyn GazeModel> {
        Box::new(self.clone())
    }
}

pub fn fit_best_model_with_loocv(
    samples: &[CalibrationSample],
) -> Result<(Box<dyn GazeModel>, f64), ModelError> {
    validate_samples(samples)?;

    let mut best_model: Option<Box<dyn GazeModel>> = None;
    let mut best_score = f64::INFINITY;

    let lambdas = [0.01, 0.1, 1.0, 10.0, 50.0];
    for &lambda in &lambdas {
        if let Ok((model, score)) = HeadEyeFusionModel::fit_with_loocv(samples, lambda) {
            if score.is_finite() && score < best_score {
                best_score = score;
                best_model = Some(Box::new(model));
            }
        }
        if let Ok((model, score)) = RidgeGazeModel::fit_with_loocv(samples, lambda) {
            if score.is_finite() && score < best_score {
                best_score = score;
                best_model = Some(Box::new(model));
            }
        }
        if let Ok((model, score)) = InteractionRidgeModel::fit_with_loocv(samples, lambda) {
            if score.is_finite() && score < best_score {
                best_score = score;
                best_model = Some(Box::new(model));
            }
        }
    }

    let gammas = [0.02, 0.08, 0.25, 0.8];
    let k_lambdas = [0.01, 0.1, 1.0, 10.0];
    for &gamma in &gammas {
        for &lambda in &k_lambdas {
            if let Ok((model, score)) = KernelRidgeModel::fit_with_loocv(samples, gamma, lambda) {
                if score.is_finite() && score < best_score {
                    best_score = score;
                    best_model = Some(Box::new(model));
                }
            }
        }
    }

    best_model
        .map(|m| (m, best_score))
        .ok_or_else(|| ModelError::FitFailed("all candidate gaze models failed to fit".to_owned()))
}

pub fn fit_best_model(samples: &[CalibrationSample]) -> Result<Box<dyn GazeModel>, ModelError> {
    let (model, _) = fit_best_model_with_loocv(samples)?;
    Ok(model)
}

pub fn model_from_json(json: &str) -> Result<Box<dyn GazeModel>, ModelError> {
    if let Ok(tagged) = serde_json::from_str::<SerializedGazeModel>(json) {
        return Ok(match tagged {
            SerializedGazeModel::RidgePoly2(m) => Box::new(m),
            SerializedGazeModel::InteractionRidge(m) => Box::new(m),
            SerializedGazeModel::HeadEyeFusion(m) => Box::new(m),
            SerializedGazeModel::KernelRidgeRbf(m) => Box::new(m),
        });
    }
    if let Ok(ridge) = serde_json::from_str::<RidgeGazeModel>(json) {
        return Ok(Box::new(ridge));
    }
    Err(ModelError::Serialization(
        "unrecognized gaze model JSON format".to_owned(),
    ))
}
