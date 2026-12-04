#[cfg(windows)]
pub fn enable_per_monitor_dpi_awareness() -> bool {
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    // SAFETY: Process-wide DPI awareness setup called once at startup before window creation.
    let ok = unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_ok()
    };
    tracing::debug!(per_monitor_v2 = ok, "configured process DPI awareness");
    ok
}

#[cfg(not(windows))]
pub fn enable_per_monitor_dpi_awareness() -> bool {
    tracing::debug!("DPI awareness skipped on non-Windows host");
    false
}
