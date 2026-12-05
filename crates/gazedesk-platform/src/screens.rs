use gazedesk_core::traits::ScreenInfo;
use gazedesk_core::types::{MonitorInfo, MonitorLayoutSignature, RectI32};

#[derive(Debug, Default, Clone)]
pub struct WinScreenInfo;

impl WinScreenInfo {
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    #[must_use]
    pub fn layout_signature(&self) -> MonitorLayoutSignature {
        MonitorLayoutSignature {
            virtual_desktop: self.virtual_desktop(),
            monitors: self.monitors(),
        }
    }
}

#[cfg(windows)]
fn enumerate_win_monitors() -> Vec<MonitorInfo> {
    use core::mem::size_of;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    };
    use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

    unsafe extern "system" fn enum_proc(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _lprect: *mut RECT,
        dw_data: LPARAM,
    ) -> BOOL {
        // SAFETY: `dw_data` points to `Vec<MonitorInfo>` alive for the duration of EnumDisplayMonitors.
        let list = unsafe { &mut *(dw_data.0 as *mut Vec<MonitorInfo>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let ok =
            unsafe { GetMonitorInfoW(hmonitor, (&raw mut info).cast::<MONITORINFO>()).as_bool() };
        if ok {
            let rc = info.monitorInfo.rcMonitor;
            let width = (rc.right - rc.left).max(1);
            let height = (rc.bottom - rc.top).max(1);
            let nul_pos = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let raw_name = String::from_utf16_lossy(&info.szDevice[..nul_pos]);
            let clean_id = raw_name.trim_start_matches(r"\\.\").to_owned();
            let id = if clean_id.is_empty() {
                format!("MONITOR_{}", list.len() + 1)
            } else {
                clean_id
            };
            let is_primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
            let scale_factor = crate::dpi::scale_factor_for_monitor(hmonitor.0 as isize);
            let display_name = if is_primary {
                format!("{id} (Primary)")
            } else {
                id.clone()
            };
            list.push(MonitorInfo {
                id,
                name: display_name,
                rect: RectI32 {
                    x: rc.left,
                    y: rc.top,
                    width,
                    height,
                },
                scale_factor,
                is_primary,
            });
        }
        BOOL(1)
    }

    let mut monitors: Vec<MonitorInfo> = Vec::new();
    let ptr = (&raw mut monitors) as isize;
    // SAFETY: Callback receives valid pointer to local `monitors` vector for synchronous call.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(enum_proc), LPARAM(ptr)) };
    monitors.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then_with(|| a.rect.x.cmp(&b.rect.x))
            .then_with(|| a.rect.y.cmp(&b.rect.y))
    });
    monitors
}

impl ScreenInfo for WinScreenInfo {
    fn virtual_desktop(&self) -> RectI32 {
        #[cfg(windows)]
        {
            use windows::Win32::UI::WindowsAndMessaging::{
                GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
                SM_YVIRTUALSCREEN,
            };
            // SAFETY: Read-only system metrics query.
            unsafe {
                let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
                let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
                let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
                let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
                if w > 0 && h > 0 {
                    return RectI32 {
                        x,
                        y,
                        width: w,
                        height: h,
                    };
                }
            }
        }
        RectI32 {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }
    }

    fn monitors(&self) -> Vec<MonitorInfo> {
        #[cfg(windows)]
        {
            let enumerated = enumerate_win_monitors();
            if !enumerated.is_empty() {
                return enumerated;
            }
        }
        vec![self.primary_monitor()]
    }

    fn primary_monitor(&self) -> MonitorInfo {
        #[cfg(windows)]
        {
            let enumerated = enumerate_win_monitors();
            if let Some(primary) = enumerated.into_iter().find(|m| m.is_primary) {
                return primary;
            }
        }
        let desktop = self.virtual_desktop();
        MonitorInfo {
            id: "DISPLAY1".to_owned(),
            name: "Primary".to_owned(),
            rect: desktop,
            scale_factor: 1.0,
            is_primary: true,
        }
    }
}
