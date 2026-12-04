use crate::types::Observation;

#[derive(Debug, Clone)]
pub struct AdaptationSample {
    pub t: f64,
    pub features: [f64; 15],
    pub target_x: f64,
    pub target_y: f64,
}

#[derive(Debug, Clone, Default)]
pub struct AdaptationManager {
    samples: Vec<AdaptationSample>,
    drift_detected: bool,
}

impl AdaptationManager {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_confirmed_click(&mut self, sample: AdaptationSample) {
        if self.samples.len() >= 200 {
            self.samples.remove(0);
        }
        self.samples.push(sample);
    }

    #[must_use]
    pub fn check_drift(&mut self, _obs: &Observation) -> bool {
        self.drift_detected
    }

    #[must_use]
    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    pub fn reset(&mut self) {
        self.samples.clear();
        self.drift_detected = false;
    }
}
