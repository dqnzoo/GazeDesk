mod commands;
mod profiles;
mod state;
mod tray;
mod windows;

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gazedesk_core::model::model_from_json;
use gazedesk_core::traits::{InputInjector, ScreenInfo};
use gazedesk_core::types::{Action, SystemAlert};
use gazedesk_platform::capture::capture_screen_region;
use gazedesk_platform::hooks::LowLevelHooksGuard;
use gazedesk_platform::hotkeys::PanicHotkeyGuard;
use gazedesk_platform::injector::WinInputInjector;
use gazedesk_platform::screens::WinScreenInfo;
use gazedesk_platform::timer::HighResTimerGuard;
use gazedesk_platform::uia::WinElementProvider;
use state::AppState;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

const BUNDLED_WORDS_TXT: &str = include_str!("../../src/assets/words.txt");

fn spawn_engine_loop(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("gazedesk-engine".to_owned())
        .spawn(move || {
            let _timer_guard = HighResTimerGuard::new(1);
            let state = app.state::<AppState>();
            let screens = WinScreenInfo::new();
            let mut elements = WinElementProvider::new();

            let mut last_quality_emit_s = -1.0_f64;
            let mut last_magnifier_emit_s = -1.0_f64;
            let mut last_vision_reload_s = -100.0_f64;
            let mut last_browser_a11y_empty = false;
            let initial_snap = state.snapshot_state();
            state.set_hooks_paused(initial_snap.paused);
            windows::sync_aux_windows_from_state(&app, &initial_snap, screens.primary_monitor().rect);
            let mut prev_paused = initial_snap.paused;
            let mut prev_keyboard_open = initial_snap.keyboard_open;
            let mut prev_menu_open = initial_snap.menu_open;
            let mut prev_magnifier_active = initial_snap.magnifier_active;

            let frame_period = Duration::from_micros(16_667);

            while !state.shutdown.load(Ordering::Acquire) {
                let tick_start = Instant::now();
                let now = state.now_s();

                if state.panic_requested.swap(false, Ordering::AcqRel) {
                    let panic_actions = state.engine.lock().panic_stop();
                    state.execute_actions(&panic_actions);
                    state.release_all_now();
                    let _ = app.emit("engine_state", state.snapshot_state());
                    let _ = app.emit(
                        "system_alert",
                        SystemAlert {
                            level: "warn".to_owned(),
                            code: "PANIC_HOTKEY".to_owned(),
                            message: "Panic hotkey triggered: tracking paused and inputs released."
                                .to_owned(),
                        },
                    );
                }

                if state.switch_capture_active.load(Ordering::Relaxed) {
                    if let Some(captured) = state.raw_switches.lock().poll_captured() {
                        state.set_switch_capture(false);
                        let _ = app.emit_to("main", "switch_captured", captured);
                    }
                }

                let latest_frame = state.latest_frame.swap(None);
                let tick_out = {
                    let mut engine = state.engine.lock();
                    let mut switches = state.raw_switches.lock();
                    let mut injector = state.injector.lock();
                    engine.tick(
                        now,
                        latest_frame.as_deref(),
                        &mut *switches,
                        &mut elements,
                        &screens,
                        &mut *injector,
                    )
                };

                let snap = state.snapshot_state();

                if snap.browser_a11y_empty && !last_browser_a11y_empty {
                    let _ = app.emit(
                        "system_alert",
                        SystemAlert {
                            level: "info".to_owned(),
                            code: "BROWSER_A11Y_EMPTY".to_owned(),
                            message: "Browser accessibility tree returned no targets; use Magnifier for precise clicks.".to_owned(),
                        },
                    );
                }
                last_browser_a11y_empty = snap.browser_a11y_empty;

                if snap.paused != prev_paused
                    || snap.keyboard_open != prev_keyboard_open
                    || snap.menu_open != prev_menu_open
                    || snap.magnifier_active != prev_magnifier_active
                {
                    if snap.paused != prev_paused {
                        state.set_hooks_paused(snap.paused);
                    }
                    let primary = screens.primary_monitor().rect;
                    windows::sync_aux_windows_from_state(&app, &snap, primary);
                    prev_paused = snap.paused;
                    prev_keyboard_open = snap.keyboard_open;
                    prev_menu_open = snap.menu_open;
                    prev_magnifier_active = snap.magnifier_active;
                }

                if snap.magnifier_active && (now - last_magnifier_emit_s >= 1.0 / 20.0) {
                    last_magnifier_emit_s = now;
                    let bounds = snap.magnifier_bounds.unwrap_or_else(|| {
                        let cx = snap.gaze_x.round() as i32;
                        let cy = snap.gaze_y.round() as i32;
                        gazedesk_core::types::RectI32 {
                            x: cx - 90,
                            y: cy - 90,
                            width: 180,
                            height: 180,
                        }
                    });
                    let exclude = windows::magnifier_hwnd(&app);
                    if let Ok(mag_frame) = capture_screen_region(
                        bounds.x,
                        bounds.y,
                        bounds.width.max(1) as u32,
                        bounds.height.max(1) as u32,
                        2.0,
                        exclude,
                    ) {
                        let _ = app.emit_to("magnifier", "magnifier_frame", mag_frame);
                    }
                }

                if tick_out.state_changed {
                    let _ = app.emit("engine_state", &snap);
                }

                if let Some(quality) = tick_out.tracking_quality {
                    if now - last_quality_emit_s >= 0.2 {
                        last_quality_emit_s = now;
                        let _ = app.emit_to("main", "tracking_quality", quality);
                    }
                }

                if let Some(cal_pt) = tick_out.calibration_point {
                    let _ = app.emit("calibration_point", cal_pt);
                }

                if let Some(cal_res) = tick_out.calibration_result {
                    if cal_res.passed {
                        let (active_profile, model_json, ear_baseline) = {
                            let engine = state.engine.lock();
                            (
                                engine.config().profile.clone(),
                                engine.export_model_json().ok(),
                                engine.ear_baseline(),
                            )
                        };
                        if let Ok(data_dir) = profiles::gazedesk_data_dir(&app) {
                            if let Err(err) = profiles::save_profile_calibration(
                                &data_dir,
                                &active_profile,
                                model_json,
                                ear_baseline,
                                cal_res.median_error_px,
                                screens.layout_signature(),
                            ) {
                                tracing::warn!(%err, "failed to persist calibration profile");
                            }
                        }
                    }
                    let _ = app.emit("calibration_result", cal_res);
                }

                for alert in tick_out.alerts {
                    let _ = app.emit("system_alert", alert);
                }

                // Frame watchdog: if vision stops sending frames for > 4s while active, reload vision webview.
                if let Some(last_arrival) = state.last_frame_arrival_s() {
                    if !snap.paused
                        && (now - last_arrival) > 4.0
                        && (now - last_vision_reload_s) > 10.0
                    {
                        last_vision_reload_s = now;
                        tracing::warn!(
                            stalled_s = now - last_arrival,
                            "vision frame watchdog triggered reload"
                        );
                        if let Some(vision) = app.get_webview_window("vision") {
                            let _ = vision.eval("window.location.reload()");
                        }
                        let _ = app.emit(
                            "system_alert",
                            SystemAlert {
                                level: "warn".to_owned(),
                                code: "VISION_WATCHDOG_RELOAD".to_owned(),
                                message: "Camera landmark stream stalled; reloaded vision worker."
                                    .to_owned(),
                            },
                        );
                    }
                }

                let elapsed = tick_start.elapsed();
                if elapsed < frame_period {
                    std::thread::sleep(frame_period - elapsed);
                }
            }

            state.release_all_now();
        });
}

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
                let _ = win.unminimize();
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

            let app_handle = app.handle().clone();
            let state = app.state::<AppState>();

            // Load word frequency list into engine predictor.
            {
                let mut engine = state.engine.lock();
                engine.set_word_list(BUNDLED_WORDS_TXT);
            }

            // Load active profile from %APPDATA%/GazeDesk/profiles/<name>/profile.json.
            let mut layout_mismatch_alert = false;
            let mut has_saved_model = false;
            if let Ok(data_dir) = profiles::gazedesk_data_dir(&app_handle) {
                let active_name = profiles::load_active_profile_name(&data_dir);
                let sig = WinScreenInfo::new().layout_signature();
                if let Ok((Some(profile_data), info)) =
                    profiles::load_profile(&data_dir, &active_name, Some(&sig))
                {
                    let mut engine = state.engine.lock();
                    engine.update_config(profile_data.config);
                    engine.set_ear_baseline(profile_data.ear_baseline);
                    if let Some(model_json) = profile_data.model_json.as_deref() {
                        match model_from_json(model_json) {
                            Ok(model) => {
                                engine.set_model(model);
                                has_saved_model = true;
                            }
                            Err(err) => {
                                tracing::warn!(%err, "failed to deserialize saved profile model");
                            }
                        }
                    }
                    layout_mismatch_alert = info.layout_mismatch;
                }
            }

            if !has_saved_model {
                let _ = state.engine.lock().pause();
            }

            let active_cfg = state.engine.lock().config().clone();
            let initial_paused = state.snapshot_state().paused;
            let hooks = LowLevelHooksGuard::new();
            hooks.update_swallow_config(&active_cfg.switches);
            hooks.set_paused(initial_paused);
            *state.hooks_guard.lock() = Some(hooks);
            state.sync_switch_config(&active_cfg);

            let panic_flag = Arc::clone(&state.panic_requested);
            let hotkey = PanicHotkeyGuard::start(&active_cfg.safety.panic_hotkey, move || {
                panic_flag.store(true, Ordering::SeqCst);
            });
            *state.hotkey_guard.lock() = Some(hotkey);

            windows::setup_initial_windows(&app_handle, initial_paused);
            tray::setup_tray(&app_handle)?;

            if layout_mismatch_alert {
                let _ = app_handle.emit(
                    "system_alert",
                    SystemAlert {
                        level: "warn".to_owned(),
                        code: "LAYOUT_MISMATCH".to_owned(),
                        message: "Monitor layout changed since profile calibration; recalibration recommended.".to_owned(),
                    },
                );
            }

            spawn_engine_loop(app_handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let app_handle = window.app_handle();
                    let state = app_handle.state::<AppState>();
                    if state.snapshot_state().paused {
                        state.shutdown.store(true, Ordering::SeqCst);
                        state.set_hooks_paused(true);
                        state.release_all_now();
                        app_handle.exit(0);
                    } else {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::ingest_frame,
            commands::report_camera_event,
            commands::send_preview_frame,
            commands::get_config,
            commands::get_engine_state,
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
            commands::quit_app,
        ])
        .build(tauri::generate_context!())
        .expect("error while building GazeDesk Tauri application")
        .run(|app_handle, event| {
            if matches!(event, RunEvent::Exit | RunEvent::ExitRequested { .. }) {
                let state = app_handle.state::<AppState>();
                state.shutdown.store(true, Ordering::SeqCst);
                let _ = state.hotkey_guard.lock().take();
                let _ = state.hooks_guard.lock().take();
                state.release_all_now();
            }
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn capabilities_overlay_and_calibration_grant_readonly_window_metrics() {
        let overlay: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/overlay.json"))
                .expect("overlay.json valid JSON");
        let calibration: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/calibration.json"))
                .expect("calibration.json valid JSON");

        for (name, cap) in [("overlay", &overlay), ("calibration", &calibration)] {
            let perms: Vec<&str> = cap["permissions"]
                .as_array()
                .expect("permissions array")
                .iter()
                .filter_map(|v| v.as_str())
                .collect();
            assert!(
                perms.contains(&"core:event:default"),
                "{name} missing core:event:default"
            );
            assert!(
                perms.contains(&"core:window:allow-inner-position"),
                "{name} missing core:window:allow-inner-position"
            );
            assert!(
                perms.contains(&"core:window:allow-scale-factor"),
                "{name} missing core:window:allow-scale-factor"
            );
            assert!(
                !perms.iter().any(|p| p.starts_with("core:window:allow-set-")
                    || *p == "core:window:default"
                    || *p == "core:default"
                    || *p == "core:window:allow-close"
                    || *p == "core:window:allow-hide"
                    || *p == "core:window:allow-show"),
                "{name} must not grant mutating window permissions: {perms:?}"
            );
        }

        let overlay_perms: Vec<&str> = overlay["permissions"]
            .as_array()
            .expect("overlay permissions")
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert!(
            overlay_perms.iter().all(|p| p.starts_with("core:")),
            "overlay must remain strictly read-only/listen-only without app commands"
        );
    }
}
