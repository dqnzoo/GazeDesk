#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowRoleStyle {
    NoActivateTool,
    ClickThroughOverlay,
}

#[cfg(windows)]
#[must_use]
pub fn ex_style_bits(style: WindowRoleStyle) -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };
    match style {
        WindowRoleStyle::NoActivateTool => WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0,
        WindowRoleStyle::ClickThroughOverlay => {
            WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0
        }
    }
}

#[cfg(not(windows))]
#[must_use]
pub fn ex_style_bits(style: WindowRoleStyle) -> u32 {
    match style {
        WindowRoleStyle::NoActivateTool => 0x0800_0080,
        WindowRoleStyle::ClickThroughOverlay => 0x0808_00A0,
    }
}

#[cfg(windows)]
pub fn apply_window_style(hwnd_raw: isize, style: WindowRoleStyle) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    };

    if hwnd_raw == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let add_bits = ex_style_bits(style) as isize;
    // SAFETY: Valid HWND checked above; reading and updating GWL_EXSTYLE bits.
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let updated = current | add_bits;
        let _prev = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, updated);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & add_bits) == add_bits
    }
}

#[cfg(not(windows))]
pub fn apply_window_style(_hwnd_raw: isize, _style: WindowRoleStyle) -> bool {
    true
}

#[cfg(windows)]
#[must_use]
pub fn get_window_ex_style(hwnd_raw: isize) -> Option<u32> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, GWL_EXSTYLE};

    if hwnd_raw == 0 {
        return None;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    // SAFETY: Read-only query on non-null HWND.
    let val = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    Some(val as u32)
}

#[cfg(not(windows))]
#[must_use]
pub fn get_window_ex_style(_hwnd_raw: isize) -> Option<u32> {
    None
}

#[cfg(windows)]
pub fn set_exclude_from_capture(hwnd_raw: isize, exclude: bool) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    };

    if hwnd_raw == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let affinity = if exclude {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    // SAFETY: Non-null HWND passed to SetWindowDisplayAffinity.
    unsafe { SetWindowDisplayAffinity(hwnd, affinity).is_ok() }
}

#[cfg(not(windows))]
pub fn set_exclude_from_capture(_hwnd_raw: isize, _exclude: bool) -> bool {
    true
}
