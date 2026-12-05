#[derive(Debug, Clone)]
pub struct OneEuro {
    mincutoff: f64,
    beta: f64,
    dcutoff: f64,
    x_prev: Option<f64>,
    dx_prev: f64,
    t_prev: f64,
}

impl OneEuro {
    #[must_use]
    pub fn new(mincutoff: f64, beta: f64, dcutoff: f64) -> Self {
        Self {
            mincutoff: mincutoff.max(1e-4),
            beta: beta.max(0.0),
            dcutoff: dcutoff.max(1e-4),
            x_prev: None,
            dx_prev: 0.0,
            t_prev: 0.0,
        }
    }

    pub fn set_params(&mut self, mincutoff: f64, beta: f64) {
        self.mincutoff = mincutoff.max(1e-4);
        self.beta = beta.max(0.0);
    }

    fn alpha(cutoff: f64, dt: f64) -> f64 {
        let tau = 1.0 / (2.0 * std::f64::consts::PI * cutoff.max(1e-4));
        1.0 / (1.0 + tau / dt)
    }

    pub fn filter(&mut self, x: f64, t: f64) -> f64 {
        if !x.is_finite() || !t.is_finite() {
            return self.x_prev.unwrap_or(0.0);
        }
        let Some(x_prev) = self.x_prev else {
            self.x_prev = Some(x);
            self.dx_prev = 0.0;
            self.t_prev = t;
            return x;
        };
        let dt = (t - self.t_prev).max(1e-3);
        let dx = (x - x_prev) / dt;
        let a_d = Self::alpha(self.dcutoff, dt);
        let dx_hat = a_d * dx + (1.0 - a_d) * self.dx_prev;
        let cutoff = self.mincutoff + self.beta * dx_hat.abs();
        let a = Self::alpha(cutoff, dt);
        let x_hat = a * x + (1.0 - a) * x_prev;
        self.x_prev = Some(x_hat);
        self.dx_prev = dx_hat;
        self.t_prev = t;
        x_hat
    }

    pub fn reset(&mut self) {
        self.x_prev = None;
        self.dx_prev = 0.0;
        self.t_prev = 0.0;
    }
}

#[derive(Debug, Clone, Default)]
pub struct DeadzoneFilter {
    anchor: Option<(f64, f64)>,
}

impl DeadzoneFilter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn filter(&mut self, x: f64, y: f64, radius_px: f64) -> (f64, f64) {
        if !x.is_finite() || !y.is_finite() {
            return self.anchor.unwrap_or((0.0, 0.0));
        }
        let radius = radius_px.max(0.0);
        let Some((ax, ay)) = self.anchor else {
            self.anchor = Some((x, y));
            return (x, y);
        };
        let dx = x - ax;
        let dy = y - ay;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist <= radius || dist <= f64::EPSILON {
            (ax, ay)
        } else {
            // Smooth easing once outside the deadzone: gentle near boundary, fast on saccades.
            let excess = dist - radius;
            let ease = (0.35 + 0.65 * (excess / (excess + radius.max(1.0)))).clamp(0.35, 1.0);
            let nx = ax + ease * dx;
            let ny = ay + ease * dy;
            self.anchor = Some((nx, ny));
            (nx, ny)
        }
    }

    #[must_use]
    pub fn current_anchor(&self) -> Option<(f64, f64)> {
        self.anchor
    }

    pub fn reset(&mut self) {
        self.anchor = None;
    }
}
