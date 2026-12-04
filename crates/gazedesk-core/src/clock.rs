use std::time::Instant;

/// Monotonic clock abstraction so core logic never reads system time directly.
pub trait Clock: Send + Sync {
    /// Monotonic time in seconds.
    fn now(&self) -> f64;
}

/// Real OS monotonic clock anchored at construction time.
#[derive(Debug, Clone)]
pub struct MonotonicClock {
    origin: Instant,
}

impl MonotonicClock {
    #[must_use]
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for MonotonicClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for MonotonicClock {
    fn now(&self) -> f64 {
        self.origin.elapsed().as_secs_f64()
    }
}
