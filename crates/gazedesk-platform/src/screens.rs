use gazedesk_core::traits::ScreenInfo;
use gazedesk_core::types::{MonitorInfo, RectI32};

#[derive(Debug, Default, Clone)]
pub struct WinScreenInfo;

impl WinScreenInfo {
    #[must_use]
    pub fn new() -> Self {
        Self
    }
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
        vec![self.primary_monitor()]
    }

    fn primary_monitor(&self) -> MonitorInfo {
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
