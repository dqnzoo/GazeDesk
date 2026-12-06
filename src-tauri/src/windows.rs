use gazedesk_core::traits::ScreenInfo;
use gazedesk_core::types::{EngineState, RectI32};
use gazedesk_platform::screens::WinScreenInfo;
use gazedesk_platform::window_styles::{
    apply_window_style, set_exclude_from_capture, WindowRoleStyle,
};
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, Position, Size, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

#[cfg(windows)]
fn hwnd_raw(win: &WebviewWindow) -> Option<isize> {
    win.hwnd().ok().map(|h| h.0 as isize)
}

#[cfg(not(windows))]
fn hwnd_raw(_win: &WebviewWindow) -> Option<isize> {
    None
}

fn apply_role_style(win: &WebviewWindow, style: WindowRoleStyle) {
    if let Some(raw) = hwnd_raw(win) {
        let ok = apply_window_style(raw, style);
        if !ok {
            tracing::debug!(
                label = win.label(),
                ?style,
                "apply_window_style returned false"
            );
        }
    }
}

pub fn setup_initial_windows(app: &AppHandle, initial_paused: bool) {
    if let Some(vision) = app.get_webview_window("vision") {
        let _ = vision.set_skip_taskbar(true);
        let _ = vision.set_decorations(false);
        let _ = vision.set_position(Position::Physical(PhysicalPosition::new(-32000, -32000)));
        apply_role_style(&vision, WindowRoleStyle::NoActivateTool);
        let _ = vision.show();
        apply_role_style(&vision, WindowRoleStyle::NoActivateTool);
    }

    if !initial_paused {
        sync_overlay_windows(app, true);
    }
}

pub fn sync_overlay_windows(app: &AppHandle, show: bool) {
    let monitors = WinScreenInfo::new().monitors();
    for (idx, mon) in monitors.into_iter().enumerate() {
        let label = if idx == 0 {
            "overlay".to_owned()
        } else {
            format!("overlay-{idx}")
        };
        if show {
            if let Err(err) = ensure_overlay_window(app, &label, mon.rect) {
                tracing::warn!(%label, %err, "failed to create overlay window");
            }
        } else if let Some(existing) = app.get_webview_window(&label) {
            let _ = existing.hide();
        }
    }
}

pub fn ensure_overlay_window(app: &AppHandle, label: &str, rect: RectI32) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window(label) {
        let _ = existing.set_position(Position::Physical(PhysicalPosition::new(rect.x, rect.y)));
        let _ = existing.set_size(Size::Physical(PhysicalSize::new(
            rect.width.max(1) as u32,
            rect.height.max(1) as u32,
        )));
        let _ = existing.set_ignore_cursor_events(true);
        let _ = existing.show();
        apply_role_style(&existing, WindowRoleStyle::ClickThroughOverlay);
        return Ok(());
    }

    let win = WebviewWindowBuilder::new(
        app,
        label,
        WebviewUrl::App("src/windows/overlay/index.html".into()),
    )
    .title("GazeDesk Overlay")
    .position(f64::from(rect.x), f64::from(rect.y))
    .inner_size(f64::from(rect.width.max(1)), f64::from(rect.height.max(1)))
    .transparent(true)
    .decorations(false)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    .visible(false)
    .build()
    .map_err(|e| e.to_string())?;

    let _ = win.set_position(Position::Physical(PhysicalPosition::new(rect.x, rect.y)));
    let _ = win.set_size(Size::Physical(PhysicalSize::new(
        rect.width.max(1) as u32,
        rect.height.max(1) as u32,
    )));
    let _ = win.set_ignore_cursor_events(true);
    apply_role_style(&win, WindowRoleStyle::ClickThroughOverlay);
    let _ = win.show();
    let _ = win.set_ignore_cursor_events(true);
    apply_role_style(&win, WindowRoleStyle::ClickThroughOverlay);
    Ok(())
}

pub fn open_calibration_window(app: &AppHandle, rect: RectI32) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("calibration") {
        let _ = win.set_position(Position::Physical(PhysicalPosition::new(rect.x, rect.y)));
        let _ = win.set_size(Size::Physical(PhysicalSize::new(
            rect.width.max(1) as u32,
            rect.height.max(1) as u32,
        )));
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }

    let win = WebviewWindowBuilder::new(
        app,
        "calibration",
        WebviewUrl::App("src/windows/calibration/index.html".into()),
    )
    .title("GazeDesk Calibration")
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(true)
    .visible(true)
    .build()
    .map_err(|e| e.to_string())?;

    let _ = win.set_position(Position::Physical(PhysicalPosition::new(rect.x, rect.y)));
    let _ = win.set_size(Size::Physical(PhysicalSize::new(
        rect.width.max(1) as u32,
        rect.height.max(1) as u32,
    )));
    let _ = win.set_focus();
    Ok(())
}

pub fn ensure_tool_window(
    app: &AppHandle,
    label: &str,
    title: &str,
    url: &str,
    rect: RectI32,
    exclude_from_capture: bool,
) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.set_position(Position::Physical(PhysicalPosition::new(rect.x, rect.y)));
        let _ = win.set_size(Size::Physical(PhysicalSize::new(
            rect.width.max(1) as u32,
            rect.height.max(1) as u32,
        )));
        let _ = win.show();
        apply_role_style(&win, WindowRoleStyle::NoActivateTool);
        if exclude_from_capture {
            if let Some(raw) = hwnd_raw(&win) {
                let _ = set_exclude_from_capture(raw, true);
            }
        }
        return Ok(());
    }

    let win = WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title(title)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;

    let _ = win.set_position(Position::Physical(PhysicalPosition::new(rect.x, rect.y)));
    let _ = win.set_size(Size::Physical(PhysicalSize::new(
        rect.width.max(1) as u32,
        rect.height.max(1) as u32,
    )));
    apply_role_style(&win, WindowRoleStyle::NoActivateTool);
    if exclude_from_capture {
        if let Some(raw) = hwnd_raw(&win) {
            let _ = set_exclude_from_capture(raw, true);
        }
    }
    let _ = win.show();
    apply_role_style(&win, WindowRoleStyle::NoActivateTool);
    Ok(())
}

#[must_use]
pub fn magnifier_hwnd(app: &AppHandle) -> Option<isize> {
    app.get_webview_window("magnifier")
        .and_then(|w| hwnd_raw(&w))
}

pub fn sync_aux_windows_from_state(app: &AppHandle, state: &EngineState, primary: RectI32) {
    sync_overlay_windows(app, !state.paused);

    if state.keyboard_open {
        let kw = (primary.width * 7 / 10).clamp(640, 1280);
        let kh = (primary.height / 3).clamp(260, 420);
        let kx = primary.x + (primary.width - kw) / 2;
        let ky = primary.y + primary.height - kh - 24;
        let _ = ensure_tool_window(
            app,
            "keyboard",
            "GazeDesk Keyboard",
            "src/windows/keyboard/index.html",
            RectI32 {
                x: kx,
                y: ky,
                width: kw,
                height: kh,
            },
            false,
        );
    } else {
        close_window_if_open(app, "keyboard");
    }

    if state.menu_open || !state.paused {
        let sw = 680.min(primary.width.max(1));
        let sh = if state.menu_open {
            440.min(primary.height.max(1))
        } else {
            96.min(primary.height.max(1))
        };
        let sx = primary.x + (primary.width - sw) / 2;
        let max_y = primary.y + (primary.height - sh).max(0);
        let sy = (primary.y + 32).clamp(primary.y, max_y.max(primary.y));
        let _ = ensure_tool_window(
            app,
            "selector",
            "GazeDesk Selector",
            "src/windows/selector/index.html",
            RectI32 {
                x: sx,
                y: sy,
                width: sw,
                height: sh,
            },
            false,
        );
    } else {
        close_window_if_open(app, "selector");
    }

    if state.magnifier_active {
        let bounds = state.magnifier_bounds.unwrap_or_else(|| {
            let w = 180;
            let h = 180;
            let max_x = primary.x + (primary.width - w).max(0);
            let max_y = primary.y + (primary.height - h).max(0);
            let cx = (state.gaze_x.round() as i32) - w / 2;
            let cy = (state.gaze_y.round() as i32) - h / 2;
            RectI32 {
                x: cx.clamp(primary.x, max_x.max(primary.x)),
                y: cy.clamp(primary.y, max_y.max(primary.y)),
                width: w,
                height: h,
            }
        });
        let win_w = (bounds.width.max(1) * 2).min(primary.width.max(1));
        let win_h = (bounds.height.max(1) * 2 + 48).min(primary.height.max(1));
        let cx = bounds.x + bounds.width / 2;
        let cy = bounds.y + bounds.height / 2;
        let max_x = primary.x + (primary.width - win_w).max(0);
        let max_y = primary.y + (primary.height - win_h).max(0);
        let wx = (cx - win_w / 2).clamp(primary.x, max_x.max(primary.x));
        let wy = (cy - win_h / 2).clamp(primary.y, max_y.max(primary.y));
        let _ = ensure_tool_window(
            app,
            "magnifier",
            "GazeDesk Magnifier",
            "src/windows/magnifier/index.html",
            RectI32 {
                x: wx,
                y: wy,
                width: win_w,
                height: win_h,
            },
            true,
        );
    } else {
        close_window_if_open(app, "magnifier");
    }
}

pub fn close_window_if_open(app: &AppHandle, label: &str) {
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.close();
    }
}
