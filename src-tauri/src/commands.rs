use std::sync::Arc;

use gazedesk_core::config::Config;
use gazedesk_core::frame_codec::decode_frame;
use gazedesk_core::model::model_from_json;
use gazedesk_core::traits::ScreenInfo;
use gazedesk_core::types::{
    Action, CalibrationPointEvent, CameraEvent, ConfigWarning, EngineState, InteractionMode,
    KeyboardKeyPayload, MonitorLayoutSignature, ProfileInfo, SelectorChoice, SystemAlert,
    VisionPreviewFrame,
};
use gazedesk_platform::screens::WinScreenInfo;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Emitter, State, Webview};

use crate::profiles;
use crate::state::AppState;
use crate::windows;

fn ensure_allowed_window(webview: &Webview, allowed: &[&str]) -> Result<(), String> {
    let label = webview.label();
    if allowed.contains(&label) {
        Ok(())
    } else {
        Err(format!(
            "unauthorized window '{label}' for command (allowed: {allowed:?})"
        ))
    }
}

fn current_layout_signature() -> MonitorLayoutSignature {
    WinScreenInfo::new().layout_signature()
}

fn keyboard_payload_to_actions(payload: &KeyboardKeyPayload) -> Vec<Action> {
    match payload.kind.as_str() {
        "suggestion" => {
            if payload.value.is_empty() {
                Vec::new()
            } else {
                vec![Action::Key {
                    combo: format!("text:{} ", payload.value),
                }]
            }
        }
        "shortcut" | "vk" => {
            if payload.value.is_empty() {
                Vec::new()
            } else if payload.modifiers.is_empty() {
                vec![Action::Key {
                    combo: payload.value.clone(),
                }]
            } else {
                let mut parts = payload.modifiers.clone();
                parts.push(payload.value.clone());
                vec![Action::Key {
                    combo: parts.join("+"),
                }]
            }
        }
        "char" => {
            if payload.value.is_empty() {
                Vec::new()
            } else if payload.modifiers.is_empty() {
                vec![Action::Key {
                    combo: format!("text:{}", payload.value),
                }]
            } else {
                let mut parts = payload.modifiers.clone();
                parts.push(payload.value.clone());
                vec![Action::Key {
                    combo: parts.join("+"),
                }]
            }
        }
        _ => Vec::new(),
    }
}

#[tauri::command]
pub fn ingest_frame(
    webview: Webview,
    request: Request<'_>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["vision"])?;
    let bytes = match request.body() {
        InvokeBody::Raw(bytes) => bytes.as_slice(),
        InvokeBody::Json(_) => {
            return Err("ingest_frame requires raw binary body".to_owned());
        }
    };
    let t_recv = state.now_s();
    let frame = decode_frame(bytes, t_recv).map_err(|e| e.to_string())?;
    state.record_frame_arrival(t_recv);
    state.latest_frame.store(Some(Arc::new(frame)));
    Ok(())
}

#[tauri::command]
pub fn report_camera_event(
    webview: Webview,
    app: AppHandle,
    event: CameraEvent,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["vision"])?;
    tracing::info!(kind = ?event.kind, detail = %event.detail, "camera event");
    let _ = app.emit("camera_event", event);
    Ok(())
}

#[tauri::command]
pub fn send_preview_frame(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    frame: VisionPreviewFrame,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["vision"])?;
    if state.is_preview_active() {
        let _ = app.emit_to("main", "vision_preview", frame);
    }
    Ok(())
}

#[tauri::command]
pub async fn get_config(webview: Webview, state: State<'_, AppState>) -> Result<Config, String> {
    ensure_allowed_window(&webview, &["main"])?;
    Ok(state.engine.lock().config().clone())
}

#[tauri::command]
pub async fn get_engine_state(
    webview: Webview,
    state: State<'_, AppState>,
) -> Result<EngineState, String> {
    ensure_allowed_window(&webview, &["main"])?;
    Ok(state.snapshot_state())
}

#[tauri::command]
pub async fn save_config(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    config: Config,
) -> Result<Vec<ConfigWarning>, String> {
    ensure_allowed_window(&webview, &["main"])?;
    let warnings = config.validate().map_err(|e| e.to_string())?;
    let profile_name = config.profile.clone();
    {
        let mut engine = state.engine.lock();
        engine.update_config(config.clone());
    }
    state.sync_switch_config(&config);
    if let Ok(app_data) = profiles::gazedesk_data_dir(&app) {
        profiles::save_profile_config(
            &app_data,
            &profile_name,
            &config,
            Some(current_layout_signature()),
        )?;
    }
    Ok(warnings)
}

#[tauri::command]
pub async fn list_profiles(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<ProfileInfo>, String> {
    ensure_allowed_window(&webview, &["main"])?;
    let active = state.engine.lock().config().profile.clone();
    let app_data = profiles::gazedesk_data_dir(&app)?;
    profiles::list_profiles(&app_data, &active)
}

#[tauri::command]
pub async fn select_profile(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<ProfileInfo, String> {
    ensure_allowed_window(&webview, &["main"])?;
    let app_data = profiles::gazedesk_data_dir(&app)?;
    let sig = current_layout_signature();
    let (data, info) = profiles::load_profile(&app_data, &name, Some(&sig))?;
    if let Some(profile_data) = data {
        let cfg = profile_data.config.clone();
        {
            let mut engine = state.engine.lock();
            engine.update_config(profile_data.config);
            engine.set_ear_baseline(profile_data.ear_baseline);
            if let Some(model_json) = profile_data.model_json.as_deref() {
                match model_from_json(model_json) {
                    Ok(model) => engine.set_model(model),
                    Err(err) => {
                        tracing::warn!(%err, "failed to deserialize saved profile model");
                    }
                }
            }
        }
        state.sync_switch_config(&cfg);
    } else {
        let mut cfg = state.engine.lock().config().clone();
        cfg.profile = name.clone();
        state.engine.lock().update_config(cfg.clone());
        state.sync_switch_config(&cfg);
    }
    let _ = profiles::save_active_profile_name(&app_data, &name);

    if info.layout_mismatch {
        let _ = app.emit(
            "system_alert",
            SystemAlert {
                level: "warn".to_owned(),
                code: "LAYOUT_MISMATCH".to_owned(),
                message:
                    "Monitor layout changed since profile calibration; recalibration recommended."
                        .to_owned(),
            },
        );
    }
    Ok(info)
}

#[tauri::command]
pub async fn delete_profile(webview: Webview, app: AppHandle, name: String) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main"])?;
    let app_data = profiles::gazedesk_data_dir(&app)?;
    profiles::delete_profile(&app_data, &name)
}

#[tauri::command]
pub fn set_preview_active(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    active: bool,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main"])?;
    state.set_preview_active(active);
    let _ = app.emit_to("vision", "preview_active", active);
    Ok(())
}

#[tauri::command]
pub fn start_switch_capture(webview: Webview, state: State<'_, AppState>) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main"])?;
    state.set_switch_capture(true);
    Ok(())
}

#[tauri::command]
pub fn cancel_switch_capture(webview: Webview, state: State<'_, AppState>) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main"])?;
    state.set_switch_capture(false);
    Ok(())
}

#[tauri::command]
pub async fn start_calibration(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    monitor_id: Option<String>,
    points: Option<u8>,
) -> Result<CalibrationPointEvent, String> {
    ensure_allowed_window(&webview, &["main"])?;
    let screen = WinScreenInfo::new();
    let target_rect = monitor_id
        .and_then(|id| {
            screen
                .monitors()
                .into_iter()
                .find(|m| m.id == id)
                .map(|m| m.rect)
        })
        .unwrap_or_else(|| screen.primary_monitor().rect);

    let now = state.now_s();
    let event = {
        let mut engine = state.engine.lock();
        if let Some(pts) = points {
            let mut cfg = engine.config().clone();
            cfg.calibration.points = pts;
            cfg.validate().map_err(|e| e.to_string())?;
            engine.update_config(cfg);
        }
        engine.start_calibration(target_rect, now)
    };
    let app_win = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        windows::open_calibration_window(&app_win, target_rect)
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("calibration_point", &event);
    Ok(event)
}

#[tauri::command]
pub async fn cancel_calibration(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main", "calibration"])?;
    if let Some(ev) = state.engine.lock().cancel_calibration() {
        let _ = app.emit("calibration_point", ev);
    }
    let app_win = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        windows::close_window_if_open(&app_win, "calibration");
    })
    .await;
    Ok(())
}

#[tauri::command]
pub async fn quick_correction(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CalibrationPointEvent, String> {
    ensure_allowed_window(&webview, &["main", "selector"])?;
    let rect = WinScreenInfo::new().primary_monitor().rect;
    let now = state.now_s();
    let ev = state.engine.lock().start_quick_correction(rect, now);
    let app_win = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        windows::open_calibration_window(&app_win, rect)
    })
    .await;
    let _ = app.emit("calibration_point", &ev);
    Ok(ev)
}

#[tauri::command]
pub async fn set_mode(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    mode: InteractionMode,
    locked: bool,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main", "selector"])?;
    {
        let mut engine = state.engine.lock();
        engine.set_mode(mode, locked);
    }
    let _ = app.emit("engine_state", state.snapshot_state());
    Ok(())
}

#[tauri::command]
pub async fn selector_choose(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    choice: SelectorChoice,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["selector"])?;
    let (actions, alerts) = {
        let mut engine = state.engine.lock();
        let actions = engine.apply_selector_choice(choice);
        let alerts = engine.take_alerts();
        (actions, alerts)
    };
    if matches!(choice, SelectorChoice::QuickCorrection) {
        let rect = WinScreenInfo::new().primary_monitor().rect;
        let now = state.now_s();
        let ev = state.engine.lock().start_quick_correction(rect, now);
        let app_win = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            windows::open_calibration_window(&app_win, rect)
        })
        .await;
        let _ = app.emit("calibration_point", ev);
    }
    state.execute_actions(&actions);
    for alert in alerts {
        let _ = app.emit("system_alert", alert);
    }
    let snap = state.snapshot_state();
    state.set_hooks_paused(snap.paused);
    let primary = WinScreenInfo::new().primary_monitor().rect;
    let app_win = app.clone();
    let snap_win = snap.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        windows::sync_aux_windows_from_state(&app_win, &snap_win, primary);
    })
    .await;
    let _ = app.emit("engine_state", snap);
    Ok(())
}

#[tauri::command]
pub async fn keyboard_key(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    payload: KeyboardKeyPayload,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["keyboard"])?;
    let mut actions = {
        let mut engine = state.engine.lock();
        engine.handle_keyboard_key(&payload)
    };
    if actions.is_empty() {
        actions = keyboard_payload_to_actions(&payload);
    }
    state.execute_actions(&actions);
    let _ = app.emit("engine_state", state.snapshot_state());
    Ok(())
}

#[tauri::command]
pub async fn pause(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main", "selector", "keyboard"])?;
    let (actions, snap) = {
        let mut engine = state.engine.lock();
        let actions = engine.pause();
        let snap = engine.state().clone();
        (actions, snap)
    };
    state.set_hooks_paused(snap.paused);
    state.execute_actions(&actions);
    let primary = WinScreenInfo::new().primary_monitor().rect;
    let app_win = app.clone();
    let snap_win = snap.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        windows::sync_aux_windows_from_state(&app_win, &snap_win, primary);
    })
    .await;
    let _ = app.emit("engine_state", snap);
    Ok(())
}

#[tauri::command]
pub async fn resume(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main", "selector", "keyboard"])?;
    let snap = {
        let mut engine = state.engine.lock();
        engine.resume();
        engine.state().clone()
    };
    state.set_hooks_paused(snap.paused);
    let primary = WinScreenInfo::new().primary_monitor().rect;
    let app_win = app.clone();
    let snap_win = snap.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        windows::sync_aux_windows_from_state(&app_win, &snap_win, primary);
    })
    .await;
    let _ = app.emit("engine_state", snap);
    Ok(())
}

#[tauri::command]
pub async fn confirm_risky(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    accepted: bool,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["selector", "main"])?;
    let actions = {
        let mut engine = state.engine.lock();
        engine.confirm_risky(accepted)
    };
    state.execute_actions(&actions);
    let _ = app.emit("engine_state", state.snapshot_state());
    Ok(())
}

#[tauri::command]
pub async fn magnifier_click(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    x: i32,
    y: i32,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["magnifier"])?;
    let (actions, alerts, snap) = {
        let mut engine = state.engine.lock();
        let actions = engine.magnifier_click(x, y);
        let alerts = engine.take_alerts();
        let snap = engine.state().clone();
        (actions, alerts, snap)
    };
    let primary = WinScreenInfo::new().primary_monitor().rect;
    let app_win = app.clone();
    let snap_win = snap.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        windows::sync_aux_windows_from_state(&app_win, &snap_win, primary);
    })
    .await;
    state.execute_actions(&actions);
    for alert in alerts {
        let _ = app.emit("system_alert", alert);
    }
    let _ = app.emit("engine_state", snap);
    Ok(())
}

#[tauri::command]
pub async fn magnifier_dismiss(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["magnifier"])?;
    let snap = {
        let mut engine = state.engine.lock();
        engine.magnifier_dismiss();
        engine.state().clone()
    };
    let primary = WinScreenInfo::new().primary_monitor().rect;
    let app_win = app.clone();
    let snap_win = snap.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        windows::sync_aux_windows_from_state(&app_win, &snap_win, primary);
    })
    .await;
    let _ = app.emit("engine_state", snap);
    Ok(())
}

#[tauri::command]
pub async fn quit_app(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main"])?;
    state
        .shutdown
        .store(true, std::sync::atomic::Ordering::SeqCst);
    state.set_hooks_paused(true);
    state.release_all_now();
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_payload_maps_to_actions() {
        let ch = KeyboardKeyPayload {
            kind: "char".to_owned(),
            value: "é".to_owned(),
            modifiers: Vec::new(),
        };
        assert_eq!(
            keyboard_payload_to_actions(&ch),
            vec![Action::Key {
                combo: "text:é".to_owned(),
            }]
        );

        let sc = KeyboardKeyPayload {
            kind: "shortcut".to_owned(),
            value: "C".to_owned(),
            modifiers: vec!["Ctrl".to_owned()],
        };
        assert_eq!(
            keyboard_payload_to_actions(&sc),
            vec![Action::Key {
                combo: "Ctrl+C".to_owned(),
            }]
        );

        let sug = KeyboardKeyPayload {
            kind: "suggestion".to_owned(),
            value: "hello".to_owned(),
            modifiers: Vec::new(),
        };
        assert_eq!(
            keyboard_payload_to_actions(&sug),
            vec![Action::Key {
                combo: "text:hello ".to_owned(),
            }]
        );
    }
}
