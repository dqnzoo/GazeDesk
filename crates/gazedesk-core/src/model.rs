use nalgebra::Vector2;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::types::RectI32;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ModelError {
    #[error("insufficient calibration samples: {0}")]
    InsufficientSamples(usize),
    #[error("model fitting failed: {0}")]
    FitFailed(String),
    #[error("model serialization error: {0}")]
    Serialization(String),
}

pub trait GazeModel: Send + Sync {
    fn kind_name(&self) -> &'static str;
    fn predict(&self, features: &[f64; 15], bounds: RectI32) -> (f64, f64, f32);
    fn to_json(&self) -> Result<String, ModelError>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RidgeGazeModel {
    pub bias_x: f64,
    pub bias_y: f64,
}

impl Default for RidgeGazeModel {
    fn default() -> Self {
        Self {
            bias_x: 960.0,
            bias_y: 540.0,
        }
    }
}

impl RidgeGazeModel {
    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        serde_json::from_str(json).map_err(|e| ModelError::Serialization(e.to_string()))
    }
}

impl GazeModel for RidgeGazeModel {
    fn kind_name(&self) -> &'static str {
        "ridge_poly2"
    }

    fn predict(&self, _features: &[f64; 15], bounds: RectI32) -> (f64, f64, f32) {
        let min_x = f64::from(bounds.x);
        let max_x = f64::from(bounds.x + bounds.width);
        let min_y = f64::from(bounds.y);
        let max_y = f64::from(bounds.y + bounds.height);
        let pt = Vector2::new(
            self.bias_x.clamp(min_x, max_x),
            self.bias_y.clamp(min_y, max_y),
        );
        (pt.x, pt.y, 1.0)
    }

    fn to_json(&self) -> Result<String, ModelError> {
        serde_json::to_string(self).map_err(|e| ModelError::Serialization(e.to_string()))
    }
}
