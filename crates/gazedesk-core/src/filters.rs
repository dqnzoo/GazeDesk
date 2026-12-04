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
            mincutoff,
            beta,
            dcutoff,
            x_prev: None,
            dx_prev: 0.0,
            t_prev: 0.0,
        }
    }

    fn alpha(cutoff: f64, dt: f64) -> f64 {
        let tau = 1.0 / (2.0 * std::f64::consts::PI * cutoff);
        1.0 / (1.0 + tau / dt)
    }

    pub fn filter(&mut self, x: f64, t: f64) -> f64 {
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
        let Some((ax, ay)) = self.anchor else {
            self.anchor = Some((x, y));
            return (x, y);
        };
        let dist = ((x - ax).powi(2) + (y - ay).powi(2)).sqrt();
        if dist <= radius_px {
            (ax, ay)
        } else {
            self.anchor = Some((x, y));
            (x, y)
        }
    }

    pub fn reset(&mut self) {
        self.anchor = None;
    }
}
