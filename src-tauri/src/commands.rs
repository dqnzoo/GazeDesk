use std::sync::Arc;

use gazedesk_core::config::Config;
use gazedesk_core::frame_codec::decode_frame;
use gazedesk_core::traits::ScreenInfo;
use gazedesk_core::types::{
    CalibrationPointEvent, CameraEvent, ConfigWarning, InteractionMode, KeyboardKeyPayload,
    MonitorLayoutSignature, ProfileInfo, SelectorChoice, SystemAlert, VisionPreviewFrame,
};
use gazedesk_platform::screens::WinScreenInfo;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Emitter, Manager, State, Webview};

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
    let screen = WinScreenInfo::new();
    MonitorLayoutSignature {
        virtual_desktop: screen.virtual_desktop(),
        monitors: screen.monitors(),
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
pub fn get_config(webview: Webview, state: State<'_, AppState>) -> Result<Config, String> {
    ensure_allowed_window(&webview, &["main"])?;
    Ok(state.engine.lock().config().clone())
}

#[tauri::command]
pub fn save_config(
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
    if let Ok(app_data) = app.path().app_data_dir() {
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
pub fn list_profiles(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<ProfileInfo>, String> {
    ensure_allowed_window(&webview, &["main"])?;
    let active = state.engine.lock().config().profile.clone();
    let app_data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    profiles::list_profiles(&app_data, &active)
}

#[tauri::command]
pub fn select_profile(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<ProfileInfo, String> {
    ensure_allowed_window(&webview, &["main"])?;
    let app_data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let sig = current_layout_signature();
    let (data, info) = profiles::load_profile(&app_data, &name, Some(&sig))?;
    if let Some(profile_data) = data {
        state.engine.lock().update_config(profile_data.config);
    } else {
        let mut cfg = state.engine.lock().config().clone();
        cfg.profile = name;
        state.engine.lock().update_config(cfg);
    }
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
pub fn delete_profile(webview: Webview, app: AppHandle, name: String) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main"])?;
    let app_data = app.path().app_data_dir().map_err(|e| e.to_string())?;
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
    state
        .switch_capture_active
        .store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
pub fn cancel_switch_capture(webview: Webview, state: State<'_, AppState>) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main"])?;
    state
        .switch_capture_active
        .store(false, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
pub fn start_calibration(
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
    let _ = windows::ensure_aux_window(
        &app,
        "calibration",
        "GazeDesk Calibration",
        "src/windows/calibration/index.html",
        f64::from(target_rect.width),
        f64::from(target_rect.height),
    );
    let _ = app.emit("calibration_point", &event);
    Ok(event)
}

#[tauri::command]
pub fn cancel_calibration(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main", "calibration"])?;
    if let Some(ev) = state.engine.lock().cancel_calibration() {
        let _ = app.emit("calibration_point", ev);
    }
    windows::close_window_if_open(&app, "calibration");
    Ok(())
}

#[tauri::command]
pub fn quick_correction(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CalibrationPointEvent, String> {
    ensure_allowed_window(&webview, &["main", "selector"])?;
    let rect = WinScreenInfo::new().primary_monitor().rect;
    let now = state.now_s();
    let ev = state.engine.lock().start_quick_correction(rect, now);
    let _ = app.emit("calibration_point", &ev);
    Ok(ev)
}

#[tauri::command]
pub fn set_mode(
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
pub fn selector_choose(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    choice: SelectorChoice,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["selector"])?;
    {
        let mut engine = state.engine.lock();
        let _ = engine.apply_selector_choice(choice);
    }
    let _ = app.emit("engine_state", state.snapshot_state());
    Ok(())
}

#[tauri::command]
pub fn keyboard_key(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    payload: KeyboardKeyPayload,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["keyboard"])?;
    {
        let mut engine = state.engine.lock();
        let _ = engine.handle_keyboard_key(&payload);
    }
    let _ = app.emit("engine_state", state.snapshot_state());
    Ok(())
}

#[tauri::command]
pub fn pause(webview: Webview, app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main", "selector", "keyboard"])?;
    {
        let mut engine = state.engine.lock();
        let _ = engine.pause();
    }
    let _ = app.emit("engine_state", state.snapshot_state());
    Ok(())
}

#[tauri::command]
pub fn resume(webview: Webview, app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    ensure_allowed_window(&webview, &["main", "selector", "keyboard"])?;
    {
        let mut engine = state.engine.lock();
        engine.resume();
    }
    let _ = app.emit("engine_state", state.snapshot_state());
    Ok(())
}

#[tauri::command]
pub fn confirm_risky(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    accepted: bool,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["selector", "main"])?;
    {
        let mut engine = state.engine.lock();
        let _ = engine.confirm_risky(accepted);
    }
    let _ = app.emit("engine_state", state.snapshot_state());
    Ok(())
}

#[tauri::command]
pub fn magnifier_click(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
    x: i32,
    y: i32,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["magnifier"])?;
    let _ = (x, y);
    windows::close_window_if_open(&app, "magnifier");
    let _ = app.emit("engine_state", state.snapshot_state());
    Ok(())
}

#[tauri::command]
pub fn magnifier_dismiss(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    ensure_allowed_window(&webview, &["magnifier"])?;
    windows::close_window_if_open(&app, "magnifier");
    let _ = app.emit("engine_state", state.snapshot_state());
    Ok(())
}
