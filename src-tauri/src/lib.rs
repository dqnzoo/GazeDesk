mod commands;
mod profiles;
mod state;
mod tray;
mod windows;

use gazedesk_core::traits::InputInjector;
use gazedesk_core::types::Action;
use gazedesk_platform::injector::WinInputInjector;
use state::AppState;
use tauri::{Manager, RunEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let mut inj = WinInputInjector::new();
        let _ = inj.execute(&Action::ReleaseAll);
        original_hook(info);
    }));

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
                let _ = win.set_focus();
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .manage(AppState::new())
        .setup(|app| {
            if let Ok(log_dir) = app.path().app_log_dir() {
                let _ = std::fs::create_dir_all(&log_dir);
                let file_appender = tracing_appender::rolling::daily(log_dir, "gazedesk.log");
                let _ = tracing_subscriber::fmt()
                    .with_writer(file_appender)
                    .with_ansi(false)
                    .with_env_filter("info")
                    .try_init();
            } else {
                let _ = tracing_subscriber::fmt().with_env_filter("info").try_init();
            }
            tray::setup_tray(app.handle())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::ingest_frame,
            commands::report_camera_event,
            commands::send_preview_frame,
            commands::get_config,
            commands::save_config,
            commands::list_profiles,
            commands::select_profile,
            commands::delete_profile,
            commands::set_preview_active,
            commands::start_switch_capture,
            commands::cancel_switch_capture,
            commands::start_calibration,
            commands::cancel_calibration,
            commands::quick_correction,
            commands::set_mode,
            commands::selector_choose,
            commands::keyboard_key,
            commands::pause,
            commands::resume,
            commands::confirm_risky,
            commands::magnifier_click,
            commands::magnifier_dismiss,
        ])
        .build(tauri::generate_context!())
        .expect("error while building GazeDesk Tauri application")
        .run(|_app_handle, event| {
            if matches!(event, RunEvent::Exit | RunEvent::ExitRequested { .. }) {
                let mut inj = WinInputInjector::new();
                let _ = inj.execute(&Action::ReleaseAll);
            }
        });
}
