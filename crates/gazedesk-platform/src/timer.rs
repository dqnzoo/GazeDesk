#[derive(Debug)]
pub struct HighResTimerGuard {
    period_ms: u32,
}

impl HighResTimerGuard {
    #[must_use]
    pub fn new(period_ms: u32) -> Self {
        let period_ms = period_ms.max(1);
        #[cfg(windows)]
        {
            use windows::Win32::Media::timeBeginPeriod;
            // SAFETY: Balanced with timeEndPeriod in Drop.
            unsafe {
                let _ = timeBeginPeriod(period_ms);
            }
        }
        Self { period_ms }
    }

    #[must_use]
    pub fn period_ms(&self) -> u32 {
        self.period_ms
    }
}

impl Drop for HighResTimerGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use windows::Win32::Media::timeEndPeriod;
            // SAFETY: Balances timeBeginPeriod in new().
            unsafe {
                let _ = timeEndPeriod(self.period_ms);
            }
        }
    }
}
