#[derive(Debug)]
pub struct HighResTimerGuard {
    period_ms: u32,
}

impl HighResTimerGuard {
    #[must_use]
    pub fn new(period_ms: u32) -> Self {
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
