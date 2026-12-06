mod profiles;
mod state;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gazedesk_core::config::{CalibrationMethod, Config};
use gazedesk_core::frame_codec::decode_frame;
use gazedesk_core::model::model_from_json;
use gazedesk_core::traits::{InputInjector, ScreenInfo};
use gazedesk_core::types::{
    Action, CameraEvent, InteractionMode, KeyboardKeyPayload, RectI32, SelectorChoice, SystemAlert,
    VisionPreviewFrame,
};
use gazedesk_platform::capture::capture_screen_region;
use gazedesk_platform::dpi::enable_per_monitor_dpi_awareness;
use gazedesk_platform::hooks::LowLevelHooksGuard;
use gazedesk_platform::hotkeys::PanicHotkeyGuard;
use gazedesk_platform::injector::WinInputInjector;
use gazedesk_platform::screens::WinScreenInfo;
use gazedesk_platform::timer::HighResTimerGuard;
use gazedesk_platform::uia::WinElementProvider;
use gazedesk_platform::window_styles::{
    apply_window_style, set_exclude_from_capture, WindowRoleStyle,
};
use napi::bindgen_prelude::Uint8Array;
use napi::threadsafe_function::{ErrorStrategy, ThreadsafeFunction, ThreadsafeFunctionCallMode};
use napi_derive::napi;
use parking_lot::Mutex;
use serde::Serialize;

use crate::state::AppState;

const BUNDLED_WORDS_TXT: &str = include_str!("../../../src/assets/words.txt");

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Envelope<'a, T: Serialize> {
    event: &'a str,
    payload: T,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WindowSyncPayload {
    paused: bool,
    keyboard_open: bool,
    menu_open: bool,
    magnifier_active: bool,
    magnifier_bounds: Option<RectI32>,
    gaze_x: f64,
    gaze_y: f64,
    primary_monitor: RectI32,
}

fn err_reason(msg: impl ToString) -> napi::Error {
    napi::Error::from_reason(msg.to_string())
}

fn emit_event<T: Serialize>(
    tsfn: &Arc<Mutex<Option<ThreadsafeFunction<String, ErrorStrategy::Fatal>>>>,
    event: &str,
    payload: &T,
) {
    let guard = tsfn.lock();
    let Some(cb) = guard.as_ref() else {
        return;
    };
    if let Ok(json) = serde_json::to_string(&Envelope { event, payload }) {
        let _ = cb.call(json, ThreadsafeFunctionCallMode::NonBlocking);
    }
}

fn emit_window_sync(
    tsfn: &Arc<Mutex<Option<ThreadsafeFunction<String, ErrorStrategy::Fatal>>>>,
    snap: &gazedesk_core::types::EngineState,
    primary_monitor: RectI32,
) {
    let payload = WindowSyncPayload {
        paused: snap.paused,
        keyboard_open: snap.keyboard_open,
        menu_open: snap.menu_open,
        magnifier_active: snap.magnifier_active,
        magnifier_bounds: snap.magnifier_bounds,
        gaze_x: snap.gaze_x,
        gaze_y: snap.gaze_y,
        primary_monitor,
    };
    emit_event(tsfn, "window_sync", &payload);
}

#[must_use]
pub fn decode_hwnd_bytes(bytes: &[u8]) -> Option<isize> {
    if bytes.len() >= 8 {
        let mut arr = [0u8; 8];
        arr.copy_from_slice(&bytes[..8]);
        Some(i64::from_le_bytes(arr) as isize)
    } else if bytes.len() >= 4 {
        let mut arr = [0u8; 4];
        arr.copy_from_slice(&bytes[..4]);
        Some(i32::from_le_bytes(arr) as isize)
    } else {
        None
    }
}

#[must_use]
pub fn keyboard_payload_to_actions(payload: &KeyboardKeyPayload) -> Vec<Action> {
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

#[napi]
pub struct NativeGazeDesk {
    state: Arc<AppState>,
    events_tsfn: Arc<Mutex<Option<ThreadsafeFunction<String, ErrorStrategy::Fatal>>>>,
    engine_thread: Mutex<Option<JoinHandle<()>>>,
}

#[napi]
impl NativeGazeDesk {
    #[napi(constructor)]
    pub fn new(data_dir: String, log_dir: String) -> napi::Result<Self> {
        let _ = enable_per_monitor_dpi_awareness();

        let original_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let mut inj = WinInputInjector::new();
            let _ = inj.execute(&Action::ReleaseAll);
            original_hook(info);
        }));

        if !log_dir.trim().is_empty() {
            let log_path = PathBuf::from(&log_dir);
            let _ = std::fs::create_dir_all(&log_path);
            let file_appender = tracing_appender::rolling::daily(log_path, "gazedesk.log");
            let _ = tracing_subscriber::fmt()
                .with_writer(file_appender)
                .with_ansi(false)
                .with_env_filter("info")
                .try_init();
        } else {
            let _ = tracing_subscriber::fmt().with_env_filter("info").try_init();
        }

        let state = Arc::new(AppState::new(PathBuf::from(data_dir)));
        {
            let mut engine = state.engine.lock();
            engine.set_word_list(BUNDLED_WORDS_TXT);
        }

        let mut layout_mismatch_alert = false;
        let mut has_saved_model = false;
        let active_name = profiles::load_active_profile_name(&state.data_dir);
        let sig = WinScreenInfo::new().layout_signature();
        if let Ok((Some(profile_data), info)) =
            profiles::load_profile(&state.data_dir, &active_name, Some(&sig))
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

        let events_tsfn: Arc<Mutex<Option<ThreadsafeFunction<String, ErrorStrategy::Fatal>>>> =
            Arc::new(Mutex::new(None));

        let engine_thread = spawn_engine_loop(
            Arc::clone(&state),
            Arc::clone(&events_tsfn),
            layout_mismatch_alert,
        );

        Ok(Self {
            state,
            events_tsfn,
            engine_thread: Mutex::new(engine_thread),
        })
    }

    #[napi]
    pub fn start_events(
        &self,
        callback: ThreadsafeFunction<String, ErrorStrategy::Fatal>,
    ) -> napi::Result<()> {
        *self.events_tsfn.lock() = Some(callback);
        let snap = self.state.snapshot_state();
        let primary = WinScreenInfo::new().primary_monitor().rect;
        emit_event(&self.events_tsfn, "engine_state", &snap);
        emit_window_sync(&self.events_tsfn, &snap, primary);
        Ok(())
    }

    #[napi]
    pub fn ingest_frame(&self, bytes: Uint8Array) -> napi::Result<()> {
        let t_recv = self.state.now_s();
        let frame = decode_frame(bytes.as_ref(), t_recv).map_err(err_reason)?;
        self.state.record_frame_arrival(t_recv);
        self.state.latest_frame.store(Some(Arc::new(frame)));
        Ok(())
    }

    #[napi]
    pub fn report_camera_event(&self, event_json: String) -> napi::Result<()> {
        let event: CameraEvent = serde_json::from_str(&event_json).map_err(err_reason)?;
        tracing::info!(kind = ?event.kind, detail = %event.detail, "camera event");
        emit_event(&self.events_tsfn, "camera_event", &event);
        Ok(())
    }

    #[napi]
    pub fn send_preview_frame(&self, frame_json: String) -> napi::Result<()> {
        if self.state.is_preview_active() {
            let frame: VisionPreviewFrame =
                serde_json::from_str(&frame_json).map_err(err_reason)?;
            emit_event(&self.events_tsfn, "vision_preview", &frame);
        }
        Ok(())
    }

    #[napi]
    pub fn get_config_json(&self) -> napi::Result<String> {
        let cfg = self.state.engine.lock().config().clone();
        serde_json::to_string(&cfg).map_err(err_reason)
    }

    #[napi]
    pub fn get_engine_state_json(&self) -> napi::Result<String> {
        let snap = self.state.snapshot_state();
        serde_json::to_string(&snap).map_err(err_reason)
    }

    #[napi]
    pub fn save_config_json(&self, config_json: String) -> napi::Result<String> {
        let config: Config = serde_json::from_str(&config_json).map_err(err_reason)?;
        let warnings = config.validate().map_err(err_reason)?;
        let profile_name = config.profile.clone();
        {
            let mut engine = self.state.engine.lock();
            engine.update_config(config.clone());
        }
        self.state.sync_switch_config(&config);
        let sig = WinScreenInfo::new().layout_signature();
        profiles::save_profile_config(&self.state.data_dir, &profile_name, &config, Some(sig))
            .map_err(err_reason)?;
        serde_json::to_string(&warnings).map_err(err_reason)
    }

    #[napi]
    pub fn list_profiles_json(&self) -> napi::Result<String> {
        let active = self.state.engine.lock().config().profile.clone();
        let list = profiles::list_profiles(&self.state.data_dir, &active).map_err(err_reason)?;
        serde_json::to_string(&list).map_err(err_reason)
    }

    #[napi]
    pub fn select_profile_json(&self, name: String) -> napi::Result<String> {
        let sig = WinScreenInfo::new().layout_signature();
        let (data, info) =
            profiles::load_profile(&self.state.data_dir, &name, Some(&sig)).map_err(err_reason)?;
        if let Some(profile_data) = data {
            let cfg = profile_data.config.clone();
            {
                let mut engine = self.state.engine.lock();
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
            self.state.sync_switch_config(&cfg);
        } else {
            let mut cfg = self.state.engine.lock().config().clone();
            cfg.profile = name.clone();
            self.state.engine.lock().update_config(cfg.clone());
            self.state.sync_switch_config(&cfg);
        }
        let _ = profiles::save_active_profile_name(&self.state.data_dir, &name);

        if info.layout_mismatch {
            emit_event(
                &self.events_tsfn,
                "system_alert",
                &SystemAlert {
                    level: "warn".to_owned(),
                    code: "LAYOUT_MISMATCH".to_owned(),
                    message:
                        "Monitor layout changed since profile calibration; recalibration recommended."
                            .to_owned(),
                },
            );
        }
        serde_json::to_string(&info).map_err(err_reason)
    }

    #[napi]
    pub fn delete_profile(&self, name: String) -> napi::Result<()> {
        profiles::delete_profile(&self.state.data_dir, &name).map_err(err_reason)
    }

    #[napi]
    pub fn set_preview_active(&self, active: bool) -> napi::Result<()> {
        self.state.set_preview_active(active);
        emit_event(&self.events_tsfn, "preview_active", &active);
        Ok(())
    }

    #[napi]
    pub fn is_preview_active(&self) -> bool {
        self.state.is_preview_active()
    }

    #[napi]
    pub fn start_switch_capture(&self) -> napi::Result<()> {
        self.state.set_switch_capture(true);
        Ok(())
    }

    #[napi]
    pub fn cancel_switch_capture(&self) -> napi::Result<()> {
        self.state.set_switch_capture(false);
        Ok(())
    }

    #[napi]
    pub fn start_calibration_json(
        &self,
        monitor_id: Option<String>,
        points: Option<u32>,
        mode: Option<String>,
    ) -> napi::Result<String> {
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

        let now = self.state.now_s();
        let parsed_mode = match mode.as_deref() {
            Some("head_and_eye") => Some(CalibrationMethod::HeadAndEye),
            Some("eyes_only") => Some(CalibrationMethod::EyesOnly),
            Some(other) => {
                return Err(err_reason(format!(
                    "unsupported calibration mode '{other}'"
                )));
            }
            None => None,
        };
        let event = {
            let mut engine = self.state.engine.lock();
            if points.is_some() || parsed_mode.is_some() {
                let mut cfg = engine.config().clone();
                if let Some(pts) = points {
                    cfg.calibration.points = pts as u8;
                }
                if let Some(m) = parsed_mode {
                    cfg.calibration.mode = m;
                }
                cfg.validate().map_err(err_reason)?;
                engine.update_config(cfg);
            }
            engine.start_calibration(target_rect, now)
        };
        emit_event(&self.events_tsfn, "open_calibration", &target_rect);
        emit_event(&self.events_tsfn, "calibration_point", &event);
        serde_json::to_string(&event).map_err(err_reason)
    }

    #[napi]
    pub fn cancel_calibration(&self) -> napi::Result<()> {
        if let Some(ev) = self.state.engine.lock().cancel_calibration() {
            emit_event(&self.events_tsfn, "calibration_point", &ev);
        }
        emit_event(&self.events_tsfn, "close_calibration", &true);
        Ok(())
    }

    #[napi]
    pub fn quick_correction_json(&self) -> napi::Result<String> {
        let rect = WinScreenInfo::new().primary_monitor().rect;
        let now = self.state.now_s();
        let ev = self.state.engine.lock().start_quick_correction(rect, now);
        emit_event(&self.events_tsfn, "open_calibration", &rect);
        emit_event(&self.events_tsfn, "calibration_point", &ev);
        serde_json::to_string(&ev).map_err(err_reason)
    }

    #[napi]
    pub fn set_mode(&self, mode_json: String, locked: bool) -> napi::Result<()> {
        let mode: InteractionMode = serde_json::from_str(&mode_json).map_err(err_reason)?;
        {
            let mut engine = self.state.engine.lock();
            engine.set_mode(mode, locked);
        }
        emit_event(
            &self.events_tsfn,
            "engine_state",
            &self.state.snapshot_state(),
        );
        Ok(())
    }

    #[napi]
    pub fn selector_choose(&self, choice_json: String) -> napi::Result<()> {
        let choice: SelectorChoice = serde_json::from_str(&choice_json).map_err(err_reason)?;
        let (actions, alerts) = {
            let mut engine = self.state.engine.lock();
            let actions = engine.apply_selector_choice(choice);
            let alerts = engine.take_alerts();
            (actions, alerts)
        };
        if matches!(choice, SelectorChoice::QuickCorrection) {
            let rect = WinScreenInfo::new().primary_monitor().rect;
            let now = self.state.now_s();
            let ev = self.state.engine.lock().start_quick_correction(rect, now);
            emit_event(&self.events_tsfn, "open_calibration", &rect);
            emit_event(&self.events_tsfn, "calibration_point", &ev);
        }
        self.state.execute_actions(&actions);
        for alert in alerts {
            emit_event(&self.events_tsfn, "system_alert", &alert);
        }
        let snap = self.state.snapshot_state();
        self.state.set_hooks_paused(snap.paused);
        let primary = WinScreenInfo::new().primary_monitor().rect;
        emit_window_sync(&self.events_tsfn, &snap, primary);
        emit_event(&self.events_tsfn, "engine_state", &snap);
        Ok(())
    }

    #[napi]
    pub fn keyboard_key_json(&self, payload_json: String) -> napi::Result<()> {
        let payload: KeyboardKeyPayload =
            serde_json::from_str(&payload_json).map_err(err_reason)?;
        let mut actions = {
            let mut engine = self.state.engine.lock();
            engine.handle_keyboard_key(&payload)
        };
        if actions.is_empty() {
            actions = keyboard_payload_to_actions(&payload);
        }
        self.state.execute_actions(&actions);
        emit_event(
            &self.events_tsfn,
            "engine_state",
            &self.state.snapshot_state(),
        );
        Ok(())
    }

    #[napi]
    pub fn pause(&self) -> napi::Result<()> {
        let (actions, snap) = {
            let mut engine = self.state.engine.lock();
            let actions = engine.pause();
            let snap = engine.state().clone();
            (actions, snap)
        };
        self.state.set_hooks_paused(snap.paused);
        self.state.execute_actions(&actions);
        let primary = WinScreenInfo::new().primary_monitor().rect;
        emit_window_sync(&self.events_tsfn, &snap, primary);
        emit_event(&self.events_tsfn, "engine_state", &snap);
        Ok(())
    }

    #[napi]
    pub fn resume(&self) -> napi::Result<()> {
        let snap = {
            let mut engine = self.state.engine.lock();
            engine.resume();
            engine.state().clone()
        };
        self.state.set_hooks_paused(snap.paused);
        let primary = WinScreenInfo::new().primary_monitor().rect;
        emit_window_sync(&self.events_tsfn, &snap, primary);
        emit_event(&self.events_tsfn, "engine_state", &snap);
        Ok(())
    }

    #[napi]
    pub fn undo_last(&self) -> napi::Result<()> {
        let (actions, alerts, snap) = {
            let mut engine = self.state.engine.lock();
            let actions = engine.undo_last();
            let alerts = engine.take_alerts();
            let snap = engine.state().clone();
            (actions, alerts, snap)
        };
        self.state.execute_actions(&actions);
        for alert in alerts {
            emit_event(&self.events_tsfn, "system_alert", &alert);
        }
        emit_event(&self.events_tsfn, "engine_state", &snap);
        Ok(())
    }

    #[napi]
    pub fn confirm_risky(&self, accepted: bool) -> napi::Result<()> {
        let actions = {
            let mut engine = self.state.engine.lock();
            engine.confirm_risky(accepted)
        };
        self.state.execute_actions(&actions);
        emit_event(
            &self.events_tsfn,
            "engine_state",
            &self.state.snapshot_state(),
        );
        Ok(())
    }

    #[napi]
    pub fn magnifier_click(&self, x: i32, y: i32) -> napi::Result<()> {
        let (actions, alerts, snap) = {
            let mut engine = self.state.engine.lock();
            let actions = engine.magnifier_click(x, y);
            let alerts = engine.take_alerts();
            let snap = engine.state().clone();
            (actions, alerts, snap)
        };
        let primary = WinScreenInfo::new().primary_monitor().rect;
        emit_window_sync(&self.events_tsfn, &snap, primary);
        self.state.execute_actions(&actions);
        for alert in alerts {
            emit_event(&self.events_tsfn, "system_alert", &alert);
        }
        emit_event(&self.events_tsfn, "engine_state", &snap);
        Ok(())
    }

    #[napi]
    pub fn magnifier_dismiss(&self) -> napi::Result<()> {
        let snap = {
            let mut engine = self.state.engine.lock();
            engine.magnifier_dismiss();
            engine.state().clone()
        };
        let primary = WinScreenInfo::new().primary_monitor().rect;
        emit_window_sync(&self.events_tsfn, &snap, primary);
        emit_event(&self.events_tsfn, "engine_state", &snap);
        Ok(())
    }

    #[napi]
    pub fn get_monitors_json(&self) -> napi::Result<String> {
        let monitors = WinScreenInfo::new().monitors();
        serde_json::to_string(&monitors).map_err(err_reason)
    }

    #[napi]
    pub fn apply_window_style_hwnd(
        &self,
        hwnd_bytes: Uint8Array,
        role: String,
        exclude_from_capture: bool,
    ) -> napi::Result<bool> {
        let Some(hwnd) = decode_hwnd_bytes(hwnd_bytes.as_ref()) else {
            return Ok(false);
        };
        let style = match role.as_str() {
            "overlay" => WindowRoleStyle::ClickThroughOverlay,
            _ => WindowRoleStyle::NoActivateTool,
        };
        let ok = apply_window_style(hwnd, style);
        if exclude_from_capture {
            self.state.magnifier_hwnd.store(hwnd, Ordering::Release);
            let _ = set_exclude_from_capture(hwnd, true);
        }
        Ok(ok)
    }

    #[napi]
    pub fn clear_magnifier_hwnd(&self) -> napi::Result<()> {
        self.state.magnifier_hwnd.store(0, Ordering::Release);
        Ok(())
    }

    #[napi]
    pub fn shutdown(&self) -> napi::Result<()> {
        self.state.shutdown.store(true, Ordering::SeqCst);
        self.state.set_hooks_paused(true);
        let _ = self.state.hotkey_guard.lock().take();
        let _ = self.state.hooks_guard.lock().take();
        self.state.release_all_now();
        if let Some(handle) = self.engine_thread.lock().take() {
            let _ = handle.join();
        }
        *self.events_tsfn.lock() = None;
        Ok(())
    }
}

fn spawn_engine_loop(
    state: Arc<AppState>,
    events_tsfn: Arc<Mutex<Option<ThreadsafeFunction<String, ErrorStrategy::Fatal>>>>,
    layout_mismatch_alert: bool,
) -> Option<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("gazedesk-engine".to_owned())
        .spawn(move || {
            let _timer_guard = HighResTimerGuard::new(1);
            let screens = WinScreenInfo::new();
            let mut elements = WinElementProvider::new();

            let mut last_quality_emit_s = -1.0_f64;
            let mut last_magnifier_emit_s = -1.0_f64;
            let mut last_vision_reload_s = -100.0_f64;
            let mut last_browser_a11y_empty = false;
            let mut sent_layout_alert = false;

            let initial_snap = state.snapshot_state();
            let mut prev_paused = initial_snap.paused;
            let mut prev_keyboard_open = initial_snap.keyboard_open;
            let mut prev_menu_open = initial_snap.menu_open;
            let mut prev_magnifier_active = initial_snap.magnifier_active;

            let frame_period = Duration::from_micros(16_667);

            while !state.shutdown.load(Ordering::Acquire) {
                let tick_start = Instant::now();
                let now = state.now_s();

                if layout_mismatch_alert && !sent_layout_alert && events_tsfn.lock().is_some() {
                    sent_layout_alert = true;
                    emit_event(
                        &events_tsfn,
                        "system_alert",
                        &SystemAlert {
                            level: "warn".to_owned(),
                            code: "LAYOUT_MISMATCH".to_owned(),
                            message: "Monitor layout changed since profile calibration; recalibration recommended.".to_owned(),
                        },
                    );
                }

                if state.panic_requested.swap(false, Ordering::AcqRel) {
                    let panic_actions = state.engine.lock().panic_stop();
                    state.execute_actions(&panic_actions);
                    state.release_all_now();
                    let snap = state.snapshot_state();
                    state.set_hooks_paused(snap.paused);
                    emit_event(&events_tsfn, "engine_state", &snap);
                    emit_window_sync(&events_tsfn, &snap, screens.primary_monitor().rect);
                    emit_event(
                        &events_tsfn,
                        "system_alert",
                        &SystemAlert {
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
                        emit_event(&events_tsfn, "switch_captured", &captured);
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
                    emit_event(
                        &events_tsfn,
                        "system_alert",
                        &SystemAlert {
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
                    emit_window_sync(&events_tsfn, &snap, screens.primary_monitor().rect);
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
                        RectI32 {
                            x: cx - 90,
                            y: cy - 90,
                            width: 180,
                            height: 180,
                        }
                    });
                    let raw_hwnd = state.magnifier_hwnd.load(Ordering::Acquire);
                    let exclude = if raw_hwnd != 0 { Some(raw_hwnd) } else { None };
                    if let Ok(mag_frame) = capture_screen_region(
                        bounds.x,
                        bounds.y,
                        bounds.width.max(1) as u32,
                        bounds.height.max(1) as u32,
                        2.0,
                        exclude,
                    ) {
                        emit_event(&events_tsfn, "magnifier_frame", &mag_frame);
                    }
                }

                if tick_out.state_changed {
                    emit_event(&events_tsfn, "engine_state", &snap);
                }

                if let Some(quality) = tick_out.tracking_quality {
                    if now - last_quality_emit_s >= 0.2 {
                        last_quality_emit_s = now;
                        emit_event(&events_tsfn, "tracking_quality", &quality);
                    }
                }

                if let Some(cal_pt) = tick_out.calibration_point {
                    emit_event(&events_tsfn, "calibration_point", &cal_pt);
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
                        if let Err(err) = profiles::save_profile_calibration(
                            &state.data_dir,
                            &active_profile,
                            model_json,
                            ear_baseline,
                            cal_res.median_error_px,
                            screens.layout_signature(),
                        ) {
                            tracing::warn!(%err, "failed to persist calibration profile");
                        }
                    }
                    emit_event(&events_tsfn, "calibration_result", &cal_res);
                }

                for alert in tick_out.alerts {
                    emit_event(&events_tsfn, "system_alert", &alert);
                }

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
                        emit_event(&events_tsfn, "vision_reload", &true);
                        emit_event(
                            &events_tsfn,
                            "system_alert",
                            &SystemAlert {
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
        })
        .ok()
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
    }

    #[test]
    fn decode_hwnd_handles_8_and_4_byte_buffers() {
        let h64 = 0x0000_0000_0004_0382_i64.to_le_bytes();
        assert_eq!(decode_hwnd_bytes(&h64), Some(0x40382));
        let h32 = 0x0003_0242_i32.to_le_bytes();
        assert_eq!(decode_hwnd_bytes(&h32), Some(0x30242));
        assert_eq!(decode_hwnd_bytes(&[1, 2]), None);
    }
}
