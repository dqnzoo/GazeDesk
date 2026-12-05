use gazedesk_core::traits::ScreenInfo;
use gazedesk_core::types::Action;
use gazedesk_platform::screens::WinScreenInfo;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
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

    let _tray = TrayIconBuilder::with_id("gazedesk-tray")
        .menu(&menu)
        .tooltip("GazeDesk")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "start_stop" => {
                let state = app.state::<AppState>();
                let actions = {
                    let mut engine = state.engine.lock();
                    if engine.state().paused {
                        engine.resume();
                        Vec::new()
                    } else {
                        engine.pause()
                    }
                };
                state.execute_actions(&actions);
                let _ = app.emit("engine_state", state.snapshot_state());
            }
            "pause" => {
                let state = app.state::<AppState>();
                let actions = state.engine.lock().pause();
                state.execute_actions(&actions);
                let _ = app.emit("engine_state", state.snapshot_state());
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
                let drag_active = state.engine.lock().state().drag_active;
                if drag_active {
                    state.release_all_now();
                } else {
                    state.execute_actions(&[Action::Key {
                        combo: "Ctrl+Z".to_owned(),
                    }]);
                }
                let _ = app.emit("engine_state", state.snapshot_state());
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
