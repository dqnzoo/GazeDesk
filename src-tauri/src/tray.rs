use gazedesk_core::traits::ScreenInfo;
use gazedesk_platform::screens::WinScreenInfo;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;
use crate::windows;

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let start_stop = MenuItem::with_id(app, "start_stop", "Start / Stop", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause", true, None::<&str>)?;
    let quick_correction = MenuItem::with_id(
        app,
        "quick_correction",
        "Quick correction",
        true,
        None::<&str>,
    )?;
    let undo = MenuItem::with_id(app, "undo", "Undo", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Exit", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &start_stop,
            &pause,
            &quick_correction,
            &undo,
            &settings,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("gazedesk-tray")
        .menu(&menu)
        .tooltip("GazeDesk")
        .show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    } else if let Ok(icon) = Image::from_app_icon_resource(32) {
        builder = builder.icon(icon);
    }

    let _tray = builder
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Some(win) = tray.app_handle().get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
            }
        })
        .on_menu_event(|app, event| match event.id.as_ref() {
            "start_stop" => {
                let state = app.state::<AppState>();
                let (actions, snap) = {
                    let mut engine = state.engine.lock();
                    let actions = if engine.state().paused {
                        engine.resume();
                        Vec::new()
                    } else {
                        engine.pause()
                    };
                    let snap = engine.state().clone();
                    (actions, snap)
                };
                state.set_hooks_paused(snap.paused);
                state.execute_actions(&actions);
                let primary = WinScreenInfo::new().primary_monitor().rect;
                windows::sync_aux_windows_from_state(app, &snap, primary);
                let _ = app.emit("engine_state", snap);
            }
            "pause" => {
                let state = app.state::<AppState>();
                let (actions, snap) = {
                    let mut engine = state.engine.lock();
                    let actions = engine.pause();
                    let snap = engine.state().clone();
                    (actions, snap)
                };
                state.set_hooks_paused(snap.paused);
                state.execute_actions(&actions);
                let primary = WinScreenInfo::new().primary_monitor().rect;
                windows::sync_aux_windows_from_state(app, &snap, primary);
                let _ = app.emit("engine_state", snap);
            }
            "quick_correction" => {
                let state = app.state::<AppState>();
                let rect = WinScreenInfo::new().primary_monitor().rect;
                let now = state.now_s();
                let ev = state.engine.lock().start_quick_correction(rect, now);
                let _ = windows::open_calibration_window(app, rect);
                let _ = app.emit("calibration_point", ev);
            }
            "undo" => {
                let state = app.state::<AppState>();
                let (actions, alerts, snap) = {
                    let mut engine = state.engine.lock();
                    let actions = engine.undo_last();
                    let alerts = engine.take_alerts();
                    let snap = engine.state().clone();
                    (actions, alerts, snap)
                };
                state.execute_actions(&actions);
                for alert in alerts {
                    let _ = app.emit("system_alert", alert);
                }
                let _ = app.emit("engine_state", snap);
            }
            "settings" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
            }
            "quit" => {
                let state = app.state::<AppState>();
                state
                    .shutdown
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                state.release_all_now();
                app.exit(0);
            }
            _ => {}
        })
        .build(app)?;

    Ok(())
}
