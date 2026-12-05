#[cfg(windows)]
mod win_tests {
    use std::time::Instant;

    use gazedesk_core::traits::{ElementProvider, InputInjector, ScreenInfo};
    use gazedesk_core::types::RectI32;
    use gazedesk_platform::capture::capture_screen_region;
    use gazedesk_platform::dpi::{dpi_for_point, enable_per_monitor_dpi_awareness};
    use gazedesk_platform::injector::{map_virtual_desktop_to_abs, WinInputInjector};
    use gazedesk_platform::screens::WinScreenInfo;
    use gazedesk_platform::timer::HighResTimerGuard;
    use gazedesk_platform::uia::{classify_risky_label, WinElementProvider};
    use gazedesk_platform::window_styles::{
        apply_window_style, ex_style_bits, get_window_ex_style, WindowRoleStyle,
    };

    #[test]
    fn virtual_desktop_and_monitors_are_valid() {
        let _ = enable_per_monitor_dpi_awareness();
        let screens = WinScreenInfo::new();
        let vd = screens.virtual_desktop();
        assert!(vd.width > 0 && vd.height > 0);

        let monitors = screens.monitors();
        assert!(!monitors.is_empty());
        assert!(monitors.iter().any(|m| m.is_primary));
        for mon in &monitors {
            assert!(mon.rect.width > 0 && mon.rect.height > 0);
            assert!(mon.scale_factor >= 1.0 && mon.scale_factor <= 6.0);
        }

        let primary = screens.primary_monitor();
        assert!(primary.is_primary);
        assert!(dpi_for_point(primary.rect.x + 1, primary.rect.y + 1) >= 96);
    }

    #[test]
    fn coordinate_to_65535_handles_negative_virtual_desktop() {
        let dual = RectI32 {
            x: -1920,
            y: -1080,
            width: 3840,
            height: 2160,
        };
        assert_eq!(map_virtual_desktop_to_abs(-1920, -1080, dual), (0, 0));
        assert_eq!(map_virtual_desktop_to_abs(-5000, -5000, dual), (0, 0));
        assert_eq!(map_virtual_desktop_to_abs(1919, 1079, dual), (65535, 65535));
        assert_eq!(map_virtual_desktop_to_abs(9000, 9000, dual), (65535, 65535));

        let (mid_x, mid_y) = map_virtual_desktop_to_abs(0, 0, dual);
        assert!((32760..=32785).contains(&mid_x), "mid_x={mid_x}");
        assert!((32760..=32785).contains(&mid_y), "mid_y={mid_y}");
    }

    #[test]
    fn double_click_time_and_cursor_pos_are_positive() {
        use gazedesk_core::traits::PlatformError;

        let injector = WinInputInjector::new();
        let dct = injector.double_click_time_ms();
        assert!(dct > 0 && dct <= 5000);
        match injector.cursor_pos() {
            Ok((_x, _y)) => {
                assert_eq!(injector.physical_mouse_moved(10), Ok(false));
            }
            Err(PlatformError::Unavailable(msg))
                if msg.contains("Access is denied") || msg.contains("0x80070005") =>
            {
                // Non-interactive or locked desktop denies GetCursorPos; physical_mouse_moved
                // before any injected Move must still report Ok(false).
                assert_eq!(injector.physical_mouse_moved(10), Ok(false));
            }
            Err(other) => panic!("unexpected cursor_pos failure: {other:?}"),
        }
    }

    #[test]
    fn uia_query_respects_budget_and_risky_classification() {
        assert!(classify_risky_label("Delete file"));
        assert!(classify_risky_label("Close Window"));
        assert!(classify_risky_label("Submit Form"));
        assert!(!classify_risky_label("Open Settings"));

        let mut provider = WinElementProvider::new();
        let screens = WinScreenInfo::new();
        let primary = screens.primary_monitor().rect;
        let cx = primary.x + primary.width / 2;
        let cy = primary.y + primary.height / 2;

        let start = Instant::now();
        let res = provider.elements_near(cx, cy, 120);
        let elapsed = start.elapsed();
        assert!(
            elapsed.as_millis() <= 450,
            "UIA query took too long: {elapsed:?}"
        );
        // Second call within spatial cache window should be near-instant.
        let start_cached = Instant::now();
        let res_cached = provider.elements_near(cx + 4, cy + 4, 120);
        assert!(start_cached.elapsed().as_millis() < 20);
        assert_eq!(res.targets.len(), res_cached.targets.len());
    }

    #[test]
    fn window_styles_apply_non_destructively() {
        use core::mem::size_of;
        use windows::core::w;
        use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, WINDOW_EX_STYLE,
            WINDOW_STYLE, WNDCLASSEXW, WS_POPUP,
        };

        unsafe extern "system" fn test_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        let class_name = w!("GazeDeskStyleTestWindow");
        // SAFETY: Temporary hidden popup window created and destroyed inside this test.
        unsafe {
            let hmod = GetModuleHandleW(None).unwrap_or_default();
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(test_wnd_proc),
                hInstance: hmod.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("Test"),
                WINDOW_STYLE(WS_POPUP.0),
                0,
                0,
                16,
                16,
                None,
                None,
                Some(hmod.into()),
                None,
            )
            .expect("create temporary window");

            let raw = hwnd.0 as isize;
            assert!(apply_window_style(raw, WindowRoleStyle::NoActivateTool));
            let ex1 = get_window_ex_style(raw).expect("style readable");
            let want1 = ex_style_bits(WindowRoleStyle::NoActivateTool);
            assert_eq!(ex1 & want1, want1);

            assert!(apply_window_style(
                raw,
                WindowRoleStyle::ClickThroughOverlay
            ));
            let ex2 = get_window_ex_style(raw).expect("style readable");
            let want2 = ex_style_bits(WindowRoleStyle::ClickThroughOverlay);
            assert_eq!(ex2 & want2, want2);

            let _ = DestroyWindow(hwnd);
        }
    }

    #[test]
    fn high_res_timer_and_screen_capture_smoke() {
        use base64::Engine;
        use gazedesk_core::traits::PlatformError;

        let guard = HighResTimerGuard::new(1);
        assert_eq!(guard.period_ms(), 1);
        assert!(matches!(
            capture_screen_region(0, 0, 0, 32, 2.0, None),
            Err(PlatformError::InvalidAction(_))
        ));

        let screens = WinScreenInfo::new();
        let primary = screens.primary_monitor().rect;
        match capture_screen_region(primary.x, primary.y, 32, 32, 2.0, None) {
            Ok(frame) => {
                assert_eq!(frame.width, 32);
                assert_eq!(frame.height, 32);
                let decoded = base64::engine::general_purpose::STANDARD
                    .decode(&frame.rgba_base64)
                    .expect("valid base64 RGBA");
                assert_eq!(decoded.len(), 32 * 32 * 4);
            }
            Err(PlatformError::Unavailable(msg))
                if msg.contains("Access is denied")
                    || msg.contains("0x80070005")
                    || msg.contains("The handle is invalid")
                    || msg.contains("0x80070006") =>
            {
                // Locked/non-interactive Windows session denies BitBlt on screen DC.
            }
            Err(other) => panic!("unexpected screen capture failure: {other:?}"),
        }
    }
}
