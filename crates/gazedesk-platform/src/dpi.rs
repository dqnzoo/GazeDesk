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

#[cfg(windows)]
#[must_use]
pub fn dpi_for_monitor_handle(hmonitor_raw: isize) -> u32 {
    use windows::Win32::Graphics::Gdi::HMONITOR;
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

    if hmonitor_raw == 0 {
        return 96;
    }
    let hmonitor = HMONITOR(hmonitor_raw as *mut core::ffi::c_void);
    let mut dpi_x: u32 = 96;
    let mut dpi_y: u32 = 96;
    // SAFETY: Valid output pointers passed to GetDpiForMonitor.
    let res = unsafe { GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    if res.is_ok() && dpi_x > 0 {
        dpi_x
    } else {
        96
    }
}

#[cfg(not(windows))]
#[must_use]
pub fn dpi_for_monitor_handle(_hmonitor_raw: isize) -> u32 {
    96
}

#[must_use]
pub fn scale_factor_for_monitor(hmonitor_raw: isize) -> f64 {
    f64::from(dpi_for_monitor_handle(hmonitor_raw)) / 96.0
}

#[cfg(windows)]
#[must_use]
pub fn dpi_for_window(hwnd_raw: isize) -> u32 {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;

    if hwnd_raw == 0 {
        return 96;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    // SAFETY: GetDpiForWindow safely handles invalid/valid HWNDs and returns 0 on failure.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi > 0 {
        dpi
    } else {
        96
    }
}

#[cfg(not(windows))]
#[must_use]
pub fn dpi_for_window(_hwnd_raw: isize) -> u32 {
    96
}

#[cfg(windows)]
#[must_use]
pub fn dpi_for_point(x: i32, y: i32) -> u32 {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST};

    // SAFETY: Pure query returning nearest HMONITOR for physical point.
    let hmonitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    dpi_for_monitor_handle(hmonitor.0 as isize)
}

#[cfg(not(windows))]
#[must_use]
pub fn dpi_for_point(_x: i32, _y: i32) -> u32 {
    96
}
