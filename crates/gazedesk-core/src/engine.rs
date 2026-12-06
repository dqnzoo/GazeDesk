use std::collections::VecDeque;

use crate::adapt::{AdaptationManager, AdaptationSample};
use crate::blink::BlinkDetector;
use crate::calibration::CalibrationManager;
use crate::config::Config;
use crate::dwell::DwellTracker;
use crate::features::{diagnose_quality, feature_vector_15, FeatureExtractor};
use crate::filters::{DeadzoneFilter, OneEuro};
use crate::fixation::{Fixation, FixationDetector};
use crate::keyboard_predict::WordPredictor;
use crate::model::{GazeModel, ModelError, RidgeGazeModel};
use crate::modes::ModeController;
use crate::safety::{RiskyDecision, SafetyController};
use crate::snap::SnapScorer;
use crate::switches::{SwitchCommand, SwitchRecognizer};
use crate::traits::{ElementProvider, InputInjector, ScreenInfo, SwitchSource};
use crate::types::{
    Action, CalibrationPointEvent, CalibrationResult, ClickTarget, CursorMode, DwellPhase,
    EngineState, FreezeReason, InteractionMode, KeyboardKeyPayload, LandmarkFrame, MouseButton,
    Observation, RectI32, SelectorChoice, SwitchEvent, SwitchId, SystemAlert, TrackingQualityEvent,
};

const WATCHDOG_FREEZE_S: f64 = 0.500;
const LOW_CONFIDENCE_THRESHOLD: f32 = 0.20;
const LOW_CONFIDENCE_FREEZE_S: f64 = 0.300;
const PHYSICAL_MOUSE_FREEZE_S: f64 = 2.000;
const PHYSICAL_MOUSE_TOLERANCE_PX: i32 = 16;
const OFFSCREEN_MARGIN_PX: f64 = 120.0;
const OFFSCREEN_PAUSE_S: f64 = 2.000;
const MAGNIFIER_FIXATION_S: f64 = 0.700;
const MAGNIFIER_SOURCE_SIZE: i32 = 180;
const MAGNIFIER_SCALE: f64 = 2.0;
const MAGNIFIER_LOOK_AWAY_MARGIN_PX: f64 = 120.0;
const MAGNIFIER_LOOK_AWAY_S: f64 = 0.500;
const UNDO_HISTORY_LIMIT: usize = 32;

#[derive(Debug, Clone, Default)]
pub struct EngineTickOutput {
    pub actions: Vec<Action>,
    pub state_changed: bool,
    pub calibration_point: Option<CalibrationPointEvent>,
    pub calibration_result: Option<CalibrationResult>,
    pub tracking_quality: Option<TrackingQualityEvent>,
    pub alerts: Vec<SystemAlert>,
}

#[derive(Debug, Clone)]
enum UndoEntry {
    ReversibleAction,
    NonUndoable(&'static str),
}

pub struct InteractionEngine {
    config: Config,
    state: EngineState,
    features: FeatureExtractor,
    blinks: BlinkDetector,
    calibration: CalibrationManager,
    model: Box<dyn GazeModel>,
    adaptation: AdaptationManager,
    filter_x: OneEuro,
    filter_y: OneEuro,
    deadzone: DeadzoneFilter,
    fixation: FixationDetector,
    dwell: DwellTracker,
    modes: ModeController,
    switches: SwitchRecognizer,
    safety: SafetyController,
    snap: SnapScorer,
    predictor: WordPredictor,

    last_frame_t: Option<f64>,
    last_face_t: Option<f64>,
    low_conf_since: Option<f64>,
    offscreen_since: Option<f64>,
    physical_mouse_freeze_until: f64,
    last_injected_cursor: Option<(i32, i32)>,
    last_valid_features: Option<[f64; 15]>,
    last_fixation: Option<Fixation>,
    last_snap_target: Option<ClickTarget>,
    last_query_target_count: usize,
    prev_switch_a_connected: bool,
    prev_switch_b_connected: bool,

    assisted_magnifier_enabled: bool,
    magnifier_dwell_start: Option<f64>,
    magnifier_look_away_start: Option<f64>,

    current_prefix: String,
    prev_word: Option<String>,
    undo_history: VecDeque<UndoEntry>,
    pending_alerts: Vec<SystemAlert>,
    pending_risky_action: Option<(i32, i32, InteractionMode)>,
    dwell_modifier_active: bool,
    active_switch_button: Option<MouseButton>,
}

impl InteractionEngine {
    #[must_use]
    pub fn new(config: Config) -> Self {
        let filter_x = OneEuro::new(config.filter.mincutoff, config.filter.beta, 1.0);
        let filter_y = OneEuro::new(config.filter.mincutoff, config.filter.beta, 1.0);
        Self {
            config,
            state: EngineState::default(),
            features: FeatureExtractor::new(),
            blinks: BlinkDetector::new(),
            calibration: CalibrationManager::new(),
            model: Box::new(RidgeGazeModel::default()),
            adaptation: AdaptationManager::new(),
            filter_x,
            filter_y,
            deadzone: DeadzoneFilter::new(),
            fixation: FixationDetector::new(),
            dwell: DwellTracker::new(),
            modes: ModeController::new(),
            switches: SwitchRecognizer::new(),
            safety: SafetyController::new(),
            snap: SnapScorer::new(),
            predictor: WordPredictor::new(),

            last_frame_t: None,
            last_face_t: None,
            low_conf_since: None,
            offscreen_since: None,
            physical_mouse_freeze_until: -1.0,
            last_injected_cursor: None,
            last_valid_features: None,
            last_fixation: None,
            last_snap_target: None,
            last_query_target_count: 0,
            prev_switch_a_connected: true,
            prev_switch_b_connected: true,

            assisted_magnifier_enabled: false,
            magnifier_dwell_start: None,
            magnifier_look_away_start: None,

            current_prefix: String::new(),
            prev_word: None,
            undo_history: VecDeque::new(),
            pending_alerts: Vec::new(),
            pending_risky_action: None,
            dwell_modifier_active: false,
            active_switch_button: None,
        }
    }

    pub fn set_word_list(&mut self, contents: &str) {
        self.predictor = WordPredictor::from_word_list(contents);
        if self.state.keyboard_open {
            self.refresh_keyboard_suggestions();
        }
    }

    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    #[must_use]
    pub fn state(&self) -> &EngineState {
        &self.state
    }

    #[must_use]
    pub fn ear_baseline(&self) -> Option<[f32; 2]> {
        self.blinks.ear_baseline()
    }

    pub fn set_ear_baseline(&mut self, baseline: Option<[f32; 2]>) {
        self.blinks.set_ear_baseline(baseline);
    }

    #[must_use]
    pub fn adaptation_sample_count(&self) -> usize {
        self.adaptation.sample_count()
    }

    pub fn set_cursor_mode(&mut self, mode: CursorMode) {
        self.state.cursor_mode = mode;
        self.assisted_magnifier_enabled = mode == CursorMode::Assisted;
    }

    pub fn take_alerts(&mut self) -> Vec<SystemAlert> {
        std::mem::take(&mut self.pending_alerts)
    }

    pub fn update_config(&mut self, config: Config) {
        self.filter_x
            .set_params(config.filter.mincutoff, config.filter.beta);
        self.filter_y
            .set_params(config.filter.mincutoff, config.filter.beta);
        self.config = config;
    }

    pub fn set_model(&mut self, model: Box<dyn GazeModel>) {
        self.model = model;
    }

    pub fn export_model_json(&self) -> Result<String, ModelError> {
        self.model.to_json()
    }

    pub fn pause(&mut self) -> Vec<Action> {
        self.state.paused = true;
        self.state.cursor_mode = CursorMode::Frozen;
        self.state.freeze_reason = Some(FreezeReason::Paused);
        self.state.dwell_phase = DwellPhase::Idle;
        self.state.dwell_progress = 0.0;
        self.state.drag_active = false;
        self.state.menu_open = false;
        self.state.magnifier_active = false;
        self.state.magnifier_bounds = None;
        self.state.snap_rect = None;
        self.state.snap_label = None;
        self.state.risky_pending = None;
        self.modes.set_menu_open(false);
        self.safety.clear_risky();
        self.pending_risky_action = None;
        self.switches.release_all();
        self.dwell.reset_all();
        self.snap.clear();
        self.last_snap_target = None;
        self.magnifier_dwell_start = None;
        self.magnifier_look_away_start = None;
        self.dwell_modifier_active = false;
        self.active_switch_button = None;

        let actions = self
            .safety
            .sanitize_actions(vec![SafetyController::release_all_action()]);
        self.state.held_buttons = self.safety.held_buttons().to_vec();
        actions
    }

    pub fn resume(&mut self) {
        self.state.paused = false;
        self.state.cursor_mode = CursorMode::Gaze;
        self.state.freeze_reason = None;
        self.last_frame_t = None;
        self.last_face_t = None;
        self.low_conf_since = None;
        self.offscreen_since = None;
    }

    pub fn panic_stop(&mut self) -> Vec<Action> {
        self.pause()
    }

    pub fn set_mode(&mut self, mode: InteractionMode, locked: bool) {
        self.modes.set_mode(mode, locked);
        self.state.mode = mode;
        self.state.mode_locked = locked;
    }

    pub fn apply_selector_choice(&mut self, choice: SelectorChoice) -> Vec<Action> {
        match choice {
            SelectorChoice::ModeLeft => {
                self.set_mode(InteractionMode::Left, self.state.mode_locked)
            }
            SelectorChoice::ModeRight => {
                self.set_mode(InteractionMode::Right, self.state.mode_locked)
            }
            SelectorChoice::ModeDouble => {
                self.set_mode(InteractionMode::Double, self.state.mode_locked)
            }
            SelectorChoice::ModeMiddle => {
                self.set_mode(InteractionMode::Middle, self.state.mode_locked)
            }
            SelectorChoice::ModeDrag => {
                self.set_mode(InteractionMode::Drag, self.state.mode_locked)
            }
            SelectorChoice::ModeScroll => {
                self.set_mode(InteractionMode::Scroll, self.state.mode_locked)
            }
            SelectorChoice::ToggleKeyboard => {
                self.state.keyboard_open = !self.state.keyboard_open;
                if self.state.keyboard_open {
                    self.refresh_keyboard_suggestions();
                } else {
                    self.state.keyboard_suggestions.clear();
                }
            }
            SelectorChoice::TogglePause => {
                if self.state.paused {
                    self.resume();
                } else {
                    return self.pause();
                }
            }
            SelectorChoice::OpenMagnifier => {
                self.open_magnifier_at(self.state.gaze_x, self.state.gaze_y, None);
            }
            SelectorChoice::ToggleSnap => {
                self.config.snap.enabled = !self.config.snap.enabled;
                if !self.config.snap.enabled {
                    self.snap.clear();
                    self.last_snap_target = None;
                    self.state.snap_rect = None;
                    self.state.snap_label = None;
                }
            }
            SelectorChoice::QuickCorrection => {}
            SelectorChoice::Undo => return self.undo_last(),
        }
        Vec::new()
    }

    pub fn handle_keyboard_key(&mut self, payload: &KeyboardKeyPayload) -> Vec<Action> {
        let mut actions = Vec::new();
        match payload.kind.as_str() {
            "suggestion" => {
                let word = payload.value.trim();
                if !word.is_empty() {
                    let prefix_chars = self.current_prefix.chars().count();
                    for _ in 0..prefix_chars {
                        actions.push(Action::Key {
                            combo: "Back".to_owned(),
                        });
                    }
                    actions.push(Action::Key {
                        combo: format!("text:{word} "),
                    });
                    self.predictor
                        .record_committed_word(self.prev_word.as_deref(), word);
                    self.prev_word = Some(word.to_ascii_lowercase());
                    self.current_prefix.clear();
                    self.push_undo(UndoEntry::ReversibleAction);
                }
            }
            "vk" => {
                if !payload.value.is_empty() {
                    if payload.value.eq_ignore_ascii_case("Back")
                        || payload.value.eq_ignore_ascii_case("Backspace")
                    {
                        self.current_prefix.pop();
                    } else if (payload.value.eq_ignore_ascii_case("Space")
                        || payload.value.eq_ignore_ascii_case("Return")
                        || payload.value.eq_ignore_ascii_case("Enter")
                        || payload.value.eq_ignore_ascii_case("Tab"))
                        && !self.current_prefix.is_empty()
                    {
                        let committed = self.current_prefix.clone();
                        self.predictor
                            .record_committed_word(self.prev_word.as_deref(), &committed);
                        self.prev_word = Some(committed.to_ascii_lowercase());
                        self.current_prefix.clear();
                    }

                    let combo = if payload.modifiers.is_empty() {
                        payload.value.clone()
                    } else {
                        let mut parts = payload.modifiers.clone();
                        parts.push(payload.value.clone());
                        parts.join("+")
                    };
                    actions.push(Action::Key { combo });
                    self.push_undo(UndoEntry::ReversibleAction);
                }
            }
            "shortcut" => {
                if !payload.value.is_empty() {
                    let combo = if payload.modifiers.is_empty() {
                        payload.value.clone()
                    } else {
                        let mut parts = payload.modifiers.clone();
                        parts.push(payload.value.clone());
                        parts.join("+")
                    };
                    actions.push(Action::Key { combo });
                    self.push_undo(UndoEntry::ReversibleAction);
                }
            }
            "char" if !payload.value.is_empty() => {
                if payload.modifiers.is_empty() {
                    for ch in payload.value.chars() {
                        if ch.is_ascii_alphabetic() || ch == '\'' || ch == '-' {
                            self.current_prefix.push(ch.to_ascii_lowercase());
                        } else if !self.current_prefix.is_empty() {
                            let committed = self.current_prefix.clone();
                            self.predictor
                                .record_committed_word(self.prev_word.as_deref(), &committed);
                            self.prev_word = Some(committed.to_ascii_lowercase());
                            self.current_prefix.clear();
                        }
                    }
                    actions.push(Action::Key {
                        combo: format!("text:{}", payload.value),
                    });
                } else {
                    let mut parts = payload.modifiers.clone();
                    parts.push(payload.value.clone());
                    actions.push(Action::Key {
                        combo: parts.join("+"),
                    });
                }
                self.push_undo(UndoEntry::ReversibleAction);
            }
            _ => {}
        }

        self.refresh_keyboard_suggestions();
        actions
    }

    fn refresh_keyboard_suggestions(&mut self) {
        self.state.keyboard_suggestions = self
            .predictor
            .suggest(&self.current_prefix, self.prev_word.as_deref());
    }

    pub fn start_calibration(&mut self, monitor_rect: RectI32, now: f64) -> CalibrationPointEvent {
        self.calibration
            .start(&self.config.calibration, monitor_rect, now)
    }

    pub fn start_quick_correction(
        &mut self,
        monitor_rect: RectI32,
        now: f64,
    ) -> CalibrationPointEvent {
        self.calibration.start_quick_correction(monitor_rect, now)
    }

    pub fn cancel_calibration(&mut self) -> Option<CalibrationPointEvent> {
        self.calibration.cancel()
    }

    pub fn confirm_risky(&mut self, accepted: bool) -> Vec<Action> {
        let pending_action = self.pending_risky_action.take();
        self.safety.clear_risky();
        self.state.risky_pending = None;
        if accepted {
            if let Some((x, y, mode)) = pending_action {
                let mut raw = vec![Action::Move { x, y }];
                raw.extend(self.actions_for_click_mode(mode));
                let sanitized = self.safety.sanitize_actions(raw);
                self.state.held_buttons = self.safety.held_buttons().to_vec();
                self.state.drag_active =
                    self.safety.is_button_held(MouseButton::Left) || self.dwell.is_drag_active();
                self.push_undo(UndoEntry::ReversibleAction);
                return sanitized;
            }
            Vec::new()
        } else {
            self.dwell.reset_all();
            let out = self
                .safety
                .sanitize_actions(vec![SafetyController::release_all_action()]);
            self.state.held_buttons = self.safety.held_buttons().to_vec();
            self.state.drag_active = false;
            self.active_switch_button = None;
            out
        }
    }

    #[must_use]
    pub fn unproject_magnifier(&self, lens_x: f64, lens_y: f64) -> Option<(i32, i32)> {
        let bounds = self.state.magnifier_bounds?;
        if !lens_x.is_finite() || !lens_y.is_finite() {
            return None;
        }
        let sx = f64::from(bounds.x) + (lens_x - f64::from(bounds.x)) / MAGNIFIER_SCALE;
        let sy = f64::from(bounds.y) + (lens_y - f64::from(bounds.y)) / MAGNIFIER_SCALE;
        let clamped_x = (sx.round() as i32).clamp(bounds.x, bounds.x + bounds.width.max(1));
        let clamped_y = (sy.round() as i32).clamp(bounds.y, bounds.y + bounds.height.max(1));
        Some((clamped_x, clamped_y))
    }

    pub fn magnifier_click(&mut self, screen_x: i32, screen_y: i32) -> Vec<Action> {
        self.magnifier_dismiss();
        let mut raw = vec![Action::Move {
            x: screen_x,
            y: screen_y,
        }];
        raw.extend(self.actions_for_click_mode(self.modes.mode()));
        let sanitized = self.safety.sanitize_actions(raw);
        self.state.held_buttons = self.safety.held_buttons().to_vec();
        self.push_undo(UndoEntry::ReversibleAction);
        self.modes.consume_one_shot();
        self.state.mode = self.modes.mode();
        sanitized
    }

    pub fn magnifier_dismiss(&mut self) {
        self.state.magnifier_active = false;
        self.state.magnifier_bounds = None;
        self.magnifier_dwell_start = None;
        self.magnifier_look_away_start = None;
    }

    pub fn undo_last(&mut self) -> Vec<Action> {
        if self.state.drag_active || self.safety.has_held_buttons() || self.dwell.is_drag_active() {
            self.dwell.reset_all();
            self.switches.release_all();
            self.state.drag_active = false;
            self.active_switch_button = None;
            let sanitized = self
                .safety
                .sanitize_actions(vec![SafetyController::release_all_action()]);
            self.state.held_buttons = self.safety.held_buttons().to_vec();
            return sanitized;
        }

        match self.undo_history.pop_back() {
            Some(UndoEntry::ReversibleAction) => vec![Action::Key {
                combo: "Ctrl+Z".to_owned(),
            }],
            Some(UndoEntry::NonUndoable(reason)) => {
                self.pending_alerts.push(SystemAlert {
                    level: "info".to_owned(),
                    code: "UNDO_UNAVAILABLE".to_owned(),
                    message: format!("Cannot undo: {reason}"),
                });
                Vec::new()
            }
            None => {
                self.pending_alerts.push(SystemAlert {
                    level: "info".to_owned(),
                    code: "UNDO_UNAVAILABLE".to_owned(),
                    message: "No recent reversible action to undo.".to_owned(),
                });
                Vec::new()
            }
        }
    }

    fn push_undo(&mut self, entry: UndoEntry) {
        if self.undo_history.len() >= UNDO_HISTORY_LIMIT {
            self.undo_history.pop_front();
        }
        self.undo_history.push_back(entry);
    }

    fn open_magnifier_at(&mut self, cx: f64, cy: f64, monitor_rect: Option<RectI32>) {
        let half = MAGNIFIER_SOURCE_SIZE / 2;
        let mut ox = cx.round() as i32 - half;
        let mut oy = cy.round() as i32 - half;
        if let Some(mon) = monitor_rect {
            let max_x = mon.x + (mon.width - MAGNIFIER_SOURCE_SIZE).max(0);
            let max_y = mon.y + (mon.height - MAGNIFIER_SOURCE_SIZE).max(0);
            ox = ox.clamp(mon.x, max_x.max(mon.x));
            oy = oy.clamp(mon.y, max_y.max(mon.y));
        }
        self.state.magnifier_active = true;
        self.state.magnifier_bounds = Some(RectI32 {
            x: ox,
            y: oy,
            width: MAGNIFIER_SOURCE_SIZE,
            height: MAGNIFIER_SOURCE_SIZE,
        });
        self.magnifier_dwell_start = None;
        self.magnifier_look_away_start = None;
        self.dwell.reset();
    }

    fn actions_for_click_mode(&mut self, mode: InteractionMode) -> Vec<Action> {
        match mode {
            InteractionMode::Left => vec![Action::Click {
                button: MouseButton::Left,
            }],
            InteractionMode::Right => vec![Action::Click {
                button: MouseButton::Right,
            }],
            InteractionMode::Double => vec![Action::DoubleClick],
            InteractionMode::Middle => vec![Action::Click {
                button: MouseButton::Middle,
            }],
            InteractionMode::Drag => {
                if self.state.drag_active || self.safety.is_button_held(MouseButton::Left) {
                    self.dwell.end_drag();
                    vec![Action::MouseUp {
                        button: MouseButton::Left,
                    }]
                } else {
                    vec![Action::MouseDown {
                        button: MouseButton::Left,
                    }]
                }
            }
            InteractionMode::Scroll => Vec::new(),
        }
    }

    pub fn tick(
        &mut self,
        now: f64,
        latest_frame: Option<&LandmarkFrame>,
        switches: &mut dyn SwitchSource,
        elements: &mut dyn ElementProvider,
        screens: &dyn ScreenInfo,
        injector: &mut dyn InputInjector,
    ) -> EngineTickOutput {
        let prev_state = self.state.clone();
        let mut out = EngineTickOutput::default();
        let mut raw_actions: Vec<Action> = Vec::new();
        let bounds = screens.virtual_desktop();

        // 1. Poll switch events & verify switch connection safety.
        let switch_events = switches.poll_events();
        let a_conn = switches.is_connected(SwitchId::A);
        let b_conn = if self.config.switches.inputs.b.is_some() {
            switches.is_connected(SwitchId::B)
        } else {
            true
        };
        let disconnected_while_active =
            (self.prev_switch_a_connected && !a_conn) || (self.prev_switch_b_connected && !b_conn);
        let disconnected_while_held =
            (!a_conn || !b_conn) && (self.safety.has_held_buttons() || self.switches.is_any_held());
        if disconnected_while_active || disconnected_while_held {
            self.switches.release_all();
            self.dwell.reset_all();
            self.state.drag_active = false;
            self.active_switch_button = None;
            raw_actions.push(SafetyController::release_all_action());
            out.alerts.push(SystemAlert {
                level: "error".to_owned(),
                code: "SWITCH_DISCONNECTED".to_owned(),
                message: "Adaptive switch disconnected; released all held inputs.".to_owned(),
            });
        }
        self.prev_switch_a_connected = a_conn;
        self.prev_switch_b_connected = b_conn;

        // 2. Physical mouse override (2 s freeze).
        if !self.state.paused
            && injector
                .physical_mouse_moved(PHYSICAL_MOUSE_TOLERANCE_PX)
                .unwrap_or(false)
        {
            self.physical_mouse_freeze_until = now + PHYSICAL_MOUSE_FREEZE_S;
            self.dwell.reset();
            self.fixation.reset();
        }

        // 3. Dwell drag 30 s safety timeout.
        if self.dwell.check_drag_timeout(now) {
            self.state.drag_active = false;
            raw_actions.push(SafetyController::release_all_action());
            out.alerts.push(SystemAlert {
                level: "warn".to_owned(),
                code: "DWELL_DRAG_TIMEOUT".to_owned(),
                message: "Dwell drag auto-released after 30 s safety timeout.".to_owned(),
            });
        }

        // 4. Process incoming landmark frame (or frame/no-face watchdog).
        let mut latest_obs: Option<Observation> = None;
        let mut watchdog_frozen = false;

        if let Some(frame) = latest_frame {
            self.last_frame_t = Some(frame.t_recv);
            let obs = self.features.extract(frame, self.blinks.ear_baseline());
            out.tracking_quality = Some(diagnose_quality(&obs));
            self.state.drift_hint = self.adaptation.check_drift(&obs);

            if obs.face_found {
                self.last_face_t = Some(now);
            }

            if let Some(vec15) = feature_vector_15(&obs) {
                let (raw_x, raw_y, conf) = self.model.predict_unclamped(&vec15);
                let eff_conf = if obs.face_found { conf } else { 0.0 };

                let far_offscreen = obs.face_found
                    && (raw_x < f64::from(bounds.x) - OFFSCREEN_MARGIN_PX
                        || raw_x > f64::from(bounds.x + bounds.width) + OFFSCREEN_MARGIN_PX
                        || raw_y < f64::from(bounds.y) - OFFSCREEN_MARGIN_PX
                        || raw_y > f64::from(bounds.y + bounds.height) + OFFSCREEN_MARGIN_PX);

                if far_offscreen && !self.state.paused && !self.calibration.is_active() {
                    let since = *self.offscreen_since.get_or_insert(now);
                    if now - since >= OFFSCREEN_PAUSE_S {
                        self.offscreen_since = None;
                        raw_actions.extend(self.pause());
                        out.alerts.push(SystemAlert {
                            level: "warn".to_owned(),
                            code: "AUTO_PAUSE_OFFSCREEN".to_owned(),
                            message: "Gaze remained far off-screen for 2 s; tracking paused."
                                .to_owned(),
                        });
                    }
                } else {
                    self.offscreen_since = None;
                }

                if eff_conf < LOW_CONFIDENCE_THRESHOLD || !obs.face_found {
                    self.low_conf_since.get_or_insert(now);
                } else {
                    self.low_conf_since = None;
                }

                let clamped_x = raw_x.clamp(
                    f64::from(bounds.x),
                    f64::from(bounds.x + bounds.width.max(0)),
                );
                let clamped_y = raw_y.clamp(
                    f64::from(bounds.y),
                    f64::from(bounds.y + bounds.height.max(0)),
                );

                let blink_out =
                    self.blinks
                        .update(&obs, Some((clamped_x, clamped_y)), &self.config.click);
                if blink_out.blinking {
                    self.dwell.suppress_blink(now);
                }

                if let Some(blink_ev) = blink_out.event {
                    self.dwell.suppress_blink(now);
                    if !self.state.paused
                        && !self.calibration.is_active()
                        && !self.state.menu_open
                        && self.config.click.mode.contains("blink")
                    {
                        let (bx, by) = blink_ev
                            .latched_gaze
                            .map_or((self.state.gaze_x, self.state.gaze_y), |s| (s.x, s.y));
                        self.trigger_click_at(
                            now,
                            bx,
                            by,
                            self.modes.mode(),
                            false,
                            bounds,
                            elements,
                            &mut raw_actions,
                            &mut out.alerts,
                        );
                    }
                }

                self.state.gaze_confidence = eff_conf;
                self.state.gaze_valid = obs.face_found;

                if obs.face_found && !blink_out.blinking && eff_conf >= LOW_CONFIDENCE_THRESHOLD {
                    if self.state.drag_active {
                        self.filter_x.set_params(
                            (self.config.filter.mincutoff * 0.45).max(0.2),
                            self.config.filter.beta * 0.45,
                        );
                        self.filter_y.set_params(
                            (self.config.filter.mincutoff * 0.45).max(0.2),
                            self.config.filter.beta * 0.45,
                        );
                    } else {
                        self.filter_x
                            .set_params(self.config.filter.mincutoff, self.config.filter.beta);
                        self.filter_y
                            .set_params(self.config.filter.mincutoff, self.config.filter.beta);
                    }

                    let fx = self.filter_x.filter(clamped_x, now);
                    let fy = self.filter_y.filter(clamped_y, now);
                    let (dz_x, dz_y) =
                        self.deadzone
                            .filter(fx, fy, f64::from(self.config.filter.deadzone_px));
                    let fix = self.fixation.update(now, dz_x, dz_y, &self.config.fixation);

                    self.state.gaze_x = dz_x;
                    self.state.gaze_y = dz_y;
                    self.last_fixation = fix;
                    self.last_valid_features = Some(vec15);
                    self.switches.record_gaze(now, dz_x, dz_y, true);
                }
            } else {
                self.state.gaze_valid = false;
                self.state.gaze_confidence = 0.0;
                self.low_conf_since.get_or_insert(now);
            }

            latest_obs = Some(obs);
        } else if let Some(last_t) = self.last_frame_t {
            let elapsed = (now - last_t).max(0.0);
            let auto_pause_s = f64::from(self.config.safety.auto_pause_no_face_s.max(1));
            if elapsed >= auto_pause_s && !self.state.paused && !self.calibration.is_active() {
                raw_actions.extend(self.pause());
                out.alerts.push(SystemAlert {
                    level: "warn".to_owned(),
                    code: "AUTO_PAUSE_NO_FACE".to_owned(),
                    message: "No landmark frames received; tracking auto-paused.".to_owned(),
                });
            } else if elapsed >= WATCHDOG_FREEZE_S && !self.state.paused {
                self.state.gaze_valid = false;
                watchdog_frozen = true;
            }
        }

        // Also auto-pause if frames arrive continuously with face_found == false for auto_pause_no_face_s.
        if !self.state.paused && !self.calibration.is_active() {
            if let Some(last_face) = self.last_face_t {
                let no_face_elapsed = (now - last_face).max(0.0);
                let auto_pause_s = f64::from(self.config.safety.auto_pause_no_face_s.max(1));
                if no_face_elapsed >= auto_pause_s {
                    raw_actions.extend(self.pause());
                    out.alerts.push(SystemAlert {
                        level: "warn".to_owned(),
                        code: "AUTO_PAUSE_NO_FACE".to_owned(),
                        message: "No face detected; tracking auto-paused.".to_owned(),
                    });
                }
            }
        }

        // 5. Calibration state machine takes priority when active.
        if self.calibration.is_active() {
            let cal_out = self.calibration.step_with_model(
                now,
                latest_obs.as_ref(),
                &self.config.calibration,
                Some(self.model.as_ref()),
            );
            out.calibration_point = cal_out.point_event;
            if let Some(res) = cal_out.completed {
                if let Some(new_model) = self.calibration.take_fitted_model() {
                    self.model = new_model;
                }
                let cal_samples = self.calibration.calibration_samples().to_vec();
                if !cal_samples.is_empty() {
                    self.adaptation.set_calibration_samples(cal_samples, now);
                    self.state.drift_hint = false;
                } else if res.passed {
                    if let Some(qf) = self.calibration.quick_median_features() {
                        self.adaptation.set_baseline_envelope(
                            [qf[9] as f32, qf[10] as f32],
                            qf[11] as f32,
                            [qf[6] as f32, qf[7] as f32, qf[8] as f32],
                        );
                        self.state.drift_hint = false;
                    }
                }
                out.calibration_result = Some(res);
            }
            self.state.cursor_mode = CursorMode::Frozen;
            self.state.freeze_reason = Some(FreezeReason::Calibration);
            self.finish_actions(raw_actions, injector, &mut out);
            out.alerts.extend(self.take_alerts());
            out.state_changed = self.state != prev_state;
            return out;
        }

        // 6. Compute FreezeReason & CursorMode.
        let double_click_frozen = now < self.switches.double_click_freeze_until();
        let low_conf_frozen = self
            .low_conf_since
            .is_some_and(|t| now - t >= LOW_CONFIDENCE_FREEZE_S)
            || (self.last_frame_t.is_some() && !self.state.gaze_valid);

        let freeze_reason = if self.state.paused {
            Some(FreezeReason::Paused)
        } else if watchdog_frozen {
            Some(FreezeReason::WatchdogTimeout)
        } else if now < self.physical_mouse_freeze_until {
            Some(FreezeReason::PhysicalMouseOverride)
        } else if low_conf_frozen {
            Some(FreezeReason::LowConfidence)
        } else if self.blinks.is_blinking() {
            Some(FreezeReason::Blink)
        } else if self.state.menu_open {
            Some(FreezeReason::MenuOpen)
        } else if double_click_frozen {
            Some(FreezeReason::ButtonHeld)
        } else {
            None
        };
        let is_frozen = freeze_reason.is_some();
        self.state.freeze_reason = freeze_reason;

        // 7. Fixation-only target snapping (disabled during drag).
        let in_fixation = self.last_fixation.is_some();
        if !self.state.paused
            && !self.state.drag_active
            && !self.state.magnifier_active
            && self.config.snap.enabled
            && in_fixation
            && !is_frozen
        {
            let query = elements.elements_near(
                self.state.gaze_x.round() as i32,
                self.state.gaze_y.round() as i32,
                self.config.snap.radius_px as i32,
            );
            self.state.browser_a11y_empty = query.browser_a11y_empty;
            self.last_query_target_count = query.targets.len();

            if let Some(best) = self.snap.pick_best_if_fixated(
                self.state.gaze_x,
                self.state.gaze_y,
                true,
                &query.targets,
                &self.config.snap,
            ) {
                self.state.snap_rect = Some(best.rect);
                self.state.snap_label = Some(best.name.clone());
                self.last_snap_target = Some(best.clone());
            } else {
                self.state.snap_rect = None;
                self.state.snap_label = None;
                self.last_snap_target = None;
            }
        } else if self.state.drag_active || !in_fixation || !self.config.snap.enabled {
            self.snap.clear();
            self.state.snap_rect = None;
            self.state.snap_label = None;
            self.last_snap_target = None;
            if !in_fixation {
                self.last_query_target_count = 0;
            }
        }

        // Expire risky confirmation if gaze moved to a different target or timed out.
        let current_target_id = self.last_snap_target.as_ref().map(|t| t.id.as_str());
        self.safety.expire_risky_if_stale(now, current_target_id);
        self.state.risky_pending = self.safety.risky_pending().map(str::to_owned);
        if self.state.risky_pending.is_none() {
            self.pending_risky_action = None;
        }

        // Update CursorMode (Frozen / Assisted / Gaze).
        self.state.cursor_mode = if is_frozen {
            CursorMode::Frozen
        } else if self.state.snap_rect.is_some()
            || self.state.magnifier_active
            || self.assisted_magnifier_enabled
        {
            CursorMode::Assisted
        } else {
            CursorMode::Gaze
        };

        // 8. Magnifier look-away dismiss or 700 ms auto-activation.
        let active_mon = active_monitor_for(self.state.gaze_x, self.state.gaze_y, screens);
        if self.state.magnifier_active {
            if self.state.magnifier_bounds.is_none() {
                self.open_magnifier_at(self.state.gaze_x, self.state.gaze_y, Some(active_mon));
            }
            if let Some(mb) = self.state.magnifier_bounds {
                let lens_w = f64::from(mb.width) * MAGNIFIER_SCALE;
                let lens_h = f64::from(mb.height) * MAGNIFIER_SCALE;
                let outside = self.state.gaze_x < f64::from(mb.x) - MAGNIFIER_LOOK_AWAY_MARGIN_PX
                    || self.state.gaze_x > f64::from(mb.x) + lens_w + MAGNIFIER_LOOK_AWAY_MARGIN_PX
                    || self.state.gaze_y < f64::from(mb.y) - MAGNIFIER_LOOK_AWAY_MARGIN_PX
                    || self.state.gaze_y > f64::from(mb.y) + lens_h + MAGNIFIER_LOOK_AWAY_MARGIN_PX;
                if outside && self.state.gaze_valid {
                    let away_start = *self.magnifier_look_away_start.get_or_insert(now);
                    if now - away_start >= MAGNIFIER_LOOK_AWAY_S {
                        self.magnifier_dismiss();
                    }
                } else {
                    self.magnifier_look_away_start = None;
                }
            }
        } else if !self.state.paused
            && !self.state.menu_open
            && !self.state.keyboard_open
            && !self.state.drag_active
            && !is_frozen
            && in_fixation
        {
            let dense_targets = self.last_query_target_count > 6;
            let zero_assisted = self.last_query_target_count == 0
                && (self.state.browser_a11y_empty || self.assisted_magnifier_enabled);
            if dense_targets || zero_assisted {
                let start = *self.magnifier_dwell_start.get_or_insert(now);
                if now - start >= MAGNIFIER_FIXATION_S {
                    self.open_magnifier_at(self.state.gaze_x, self.state.gaze_y, Some(active_mon));
                }
            } else {
                self.magnifier_dwell_start = None;
            }
        } else {
            self.magnifier_dwell_start = None;
        }

        // 9. 1500 ms empty-area radial menu dwell.
        if !self.state.paused
            && !self.state.magnifier_active
            && !self.state.keyboard_open
            && !self.state.drag_active
            && !is_frozen
        {
            let has_targets = self.last_snap_target.is_some()
                || self.last_query_target_count > 6
                || self.state.browser_a11y_empty;
            if self.modes.update_empty_area_menu(
                now,
                self.state.gaze_x,
                self.state.gaze_y,
                in_fixation,
                has_targets,
                self.dwell.is_suppressed(now),
            ) {
                self.state.menu_open = true;
                self.state.menu_highlight = self.modes.menu_highlight();
                self.dwell.reset();
            }
        }

        // 10. Process 1/2-button switch events & gestures.
        let filtered_switch_events: Vec<SwitchEvent> = switch_events
            .into_iter()
            .filter(|ev| match ev.id {
                SwitchId::A => a_conn,
                SwitchId::B => b_conn,
            })
            .collect();
        let switch_cmds = self.switches.process_events(
            now,
            &filtered_switch_events,
            &self.config.switches,
            injector.double_click_time_ms(),
        );
        if self.switches.take_max_hold_alert() {
            out.alerts.push(SystemAlert {
                level: "warn".to_owned(),
                code: "MAX_HOLD_RELEASED".to_owned(),
                message: format!(
                    "Switch held past {} s limit; auto-released until physical release.",
                    self.config.switches.max_hold_s
                ),
            });
        }

        for cmd in switch_cmds {
            if self.state.menu_open {
                match cmd {
                    SwitchCommand::CycleModeNext => {
                        self.state.menu_highlight = self.modes.cycle_menu_highlight();
                    }
                    SwitchCommand::CycleModePrev => {
                        self.state.menu_highlight = self.modes.cycle_menu_highlight_prev();
                    }
                    SwitchCommand::MouseCurrentDown
                    | SwitchCommand::MouseCurrentClick
                    | SwitchCommand::Action(Action::Click {
                        button: MouseButton::Left,
                    })
                    | SwitchCommand::Action(Action::MouseDown {
                        button: MouseButton::Left,
                    }) => {
                        let choice = self.modes.selected_menu_choice();
                        self.modes.set_menu_open(false);
                        self.state.menu_open = false;
                        raw_actions.extend(self.apply_selector_choice(choice));
                    }
                    SwitchCommand::ToggleMenu => {
                        self.modes.set_menu_open(false);
                        self.state.menu_open = false;
                    }
                    SwitchCommand::TogglePause => {
                        raw_actions.extend(self.pause());
                    }
                    _ => {}
                }
                continue;
            }

            if self.state.paused {
                if matches!(cmd, SwitchCommand::TogglePause) {
                    self.resume();
                } else if matches!(cmd, SwitchCommand::Action(Action::ReleaseAll)) {
                    raw_actions.push(Action::ReleaseAll);
                }
                continue;
            }

            match cmd {
                SwitchCommand::TogglePause => {
                    raw_actions.extend(self.pause());
                }
                SwitchCommand::CycleModeNext => {
                    let m = self.modes.cycle_next();
                    self.state.mode = m;
                }
                SwitchCommand::CycleModePrev => {
                    let m = self.modes.cycle_prev();
                    self.state.mode = m;
                }
                SwitchCommand::ToggleSnap => {
                    raw_actions.extend(self.apply_selector_choice(SelectorChoice::ToggleSnap));
                }
                SwitchCommand::ToggleMenu => {
                    let open = self.modes.toggle_menu();
                    self.state.menu_open = open;
                    self.state.menu_highlight = self.modes.menu_highlight();
                    if open {
                        self.dwell.reset();
                    }
                }
                SwitchCommand::ToggleKeyboard => {
                    raw_actions.extend(self.apply_selector_choice(SelectorChoice::ToggleKeyboard));
                }
                SwitchCommand::OpenMagnifier => {
                    self.open_magnifier_at(self.state.gaze_x, self.state.gaze_y, Some(active_mon));
                }
                SwitchCommand::QuickCorrection => {}
                SwitchCommand::Undo => {
                    raw_actions.extend(self.undo_last());
                }
                SwitchCommand::DwellModifierActive(active) => {
                    self.dwell_modifier_active = active;
                }
                SwitchCommand::MouseDragToggle => {
                    let (gx, gy) = self
                        .switches
                        .last_latched_gaze()
                        .unwrap_or((self.state.gaze_x, self.state.gaze_y));
                    self.trigger_click_at(
                        now,
                        gx,
                        gy,
                        InteractionMode::Drag,
                        self.config.switches.snap_on_press,
                        bounds,
                        elements,
                        &mut raw_actions,
                        &mut out.alerts,
                    );
                }
                SwitchCommand::MouseCurrentClick => {
                    let (gx, gy) = self
                        .switches
                        .last_latched_gaze()
                        .unwrap_or((self.state.gaze_x, self.state.gaze_y));
                    self.trigger_click_at(
                        now,
                        gx,
                        gy,
                        self.modes.mode(),
                        self.config.switches.snap_on_press,
                        bounds,
                        elements,
                        &mut raw_actions,
                        &mut out.alerts,
                    );
                }
                SwitchCommand::MouseCurrentDown => {
                    let (gx, gy) = self
                        .switches
                        .last_latched_gaze()
                        .unwrap_or((self.state.gaze_x, self.state.gaze_y));
                    let mode = self.modes.mode();
                    if matches!(
                        mode,
                        InteractionMode::Left | InteractionMode::Right | InteractionMode::Middle
                    ) {
                        let btn = match mode {
                            InteractionMode::Right => MouseButton::Right,
                            InteractionMode::Middle => MouseButton::Middle,
                            _ => MouseButton::Left,
                        };
                        if self.trigger_mouse_down_at(
                            now,
                            gx,
                            gy,
                            btn,
                            self.config.switches.snap_on_press,
                            bounds,
                            elements,
                            &mut raw_actions,
                            &mut out.alerts,
                        ) {
                            self.active_switch_button = Some(btn);
                        }
                    } else {
                        self.trigger_click_at(
                            now,
                            gx,
                            gy,
                            mode,
                            self.config.switches.snap_on_press,
                            bounds,
                            elements,
                            &mut raw_actions,
                            &mut out.alerts,
                        );
                    }
                }
                SwitchCommand::MouseCurrentUp => {
                    let btn = self.active_switch_button.take().or_else(|| {
                        let mode_btn = match self.modes.mode() {
                            InteractionMode::Right => MouseButton::Right,
                            InteractionMode::Middle => MouseButton::Middle,
                            _ => MouseButton::Left,
                        };
                        if self.safety.is_button_held(mode_btn) {
                            Some(mode_btn)
                        } else {
                            self.safety.held_buttons().first().copied()
                        }
                    });
                    if let Some(button) = btn {
                        if self.safety.is_button_held(button) {
                            raw_actions.push(Action::MouseUp { button });
                            self.modes.consume_one_shot();
                            self.state.mode = self.modes.mode();
                        }
                    }
                }
                SwitchCommand::Action(act) => match act {
                    Action::ReleaseAll => {
                        self.dwell.reset_all();
                        self.active_switch_button = None;
                        raw_actions.push(Action::ReleaseAll);
                    }
                    Action::MouseUp { button } => {
                        raw_actions.push(Action::MouseUp { button });
                    }
                    Action::MouseDown { button } => {
                        let (gx, gy) = self
                            .switches
                            .last_latched_gaze()
                            .unwrap_or((self.state.gaze_x, self.state.gaze_y));
                        self.trigger_mouse_down_at(
                            now,
                            gx,
                            gy,
                            button,
                            self.config.switches.snap_on_press,
                            bounds,
                            elements,
                            &mut raw_actions,
                            &mut out.alerts,
                        );
                    }
                    Action::Click { button } => {
                        let (gx, gy) = self
                            .switches
                            .last_latched_gaze()
                            .unwrap_or((self.state.gaze_x, self.state.gaze_y));
                        let mode = match button {
                            MouseButton::Left => InteractionMode::Left,
                            MouseButton::Right => InteractionMode::Right,
                            MouseButton::Middle => InteractionMode::Middle,
                        };
                        self.trigger_click_at(
                            now,
                            gx,
                            gy,
                            mode,
                            self.config.switches.snap_on_press,
                            bounds,
                            elements,
                            &mut raw_actions,
                            &mut out.alerts,
                        );
                    }
                    Action::DoubleClick => {
                        let (gx, gy) = self
                            .switches
                            .last_latched_gaze()
                            .unwrap_or((self.state.gaze_x, self.state.gaze_y));
                        self.trigger_click_at(
                            now,
                            gx,
                            gy,
                            InteractionMode::Double,
                            self.config.switches.snap_on_press,
                            bounds,
                            elements,
                            &mut raw_actions,
                            &mut out.alerts,
                        );
                    }
                    other => raw_actions.push(other),
                },
            }
        }

        // 11. Scroll mode & Dwell interaction (when not paused/menu/frozen).
        if !self.state.paused && !self.state.menu_open && !is_frozen {
            let in_scroll = self.modes.mode() == InteractionMode::Scroll && !self.state.drag_active;
            if in_scroll {
                self.dwell.reset();
                if let Some(notches) = self.dwell.update_scroll(
                    now,
                    self.state.gaze_y,
                    active_mon,
                    true,
                    self.state.paused,
                ) {
                    raw_actions.push(Action::Scroll { notches });
                    self.push_undo(UndoEntry::NonUndoable("scroll actions are not undone"));
                }
            } else if self.config.click.mode.contains("dwell") {
                let mut effective_click_cfg = self.config.click.clone();
                if self.dwell_modifier_active {
                    effective_click_cfg.dwell_ms =
                        (effective_click_cfg.dwell_ms / 2).clamp(400, 2500);
                }
                let fire = self.dwell.update(
                    now,
                    self.state.gaze_x,
                    self.state.gaze_y,
                    in_fixation,
                    &effective_click_cfg,
                );
                if let Some(dwell_pt) = fire {
                    if self.state.magnifier_active {
                        if let Some((ux, uy)) =
                            self.unproject_magnifier(f64::from(dwell_pt.x), f64::from(dwell_pt.y))
                        {
                            self.magnifier_dismiss();
                            self.trigger_click_at(
                                now,
                                f64::from(ux),
                                f64::from(uy),
                                self.modes.mode(),
                                false,
                                bounds,
                                elements,
                                &mut raw_actions,
                                &mut out.alerts,
                            );
                        }
                    } else if self.state.drag_active || self.dwell.is_drag_active() {
                        self.dwell.end_drag();
                        raw_actions.push(Action::Move {
                            x: dwell_pt.x,
                            y: dwell_pt.y,
                        });
                        raw_actions.push(Action::MouseUp {
                            button: MouseButton::Left,
                        });
                        self.modes.consume_one_shot();
                        self.state.mode = self.modes.mode();
                    } else {
                        let mode = self.modes.mode();
                        let started = self.trigger_click_at(
                            now,
                            f64::from(dwell_pt.x),
                            f64::from(dwell_pt.y),
                            mode,
                            true,
                            bounds,
                            elements,
                            &mut raw_actions,
                            &mut out.alerts,
                        );
                        if started && mode == InteractionMode::Drag {
                            self.dwell.start_drag(now);
                        }
                    }
                }
            }
        } else {
            self.dwell.reset();
        }
        self.state.dwell_phase = self.dwell.phase();
        self.state.dwell_progress = self.dwell.progress();

        // 12. Cursor movement injection when active & unfrozen.
        if !self.state.paused && !is_frozen && self.state.gaze_valid && !self.state.magnifier_active
        {
            let (target_x, target_y) = if !self.state.drag_active {
                if let Some(rect) = self.state.snap_rect {
                    (
                        rect.x + rect.width.max(0) / 2,
                        rect.y + rect.height.max(0) / 2,
                    )
                } else {
                    (
                        self.state.gaze_x.round() as i32,
                        self.state.gaze_y.round() as i32,
                    )
                }
            } else {
                (
                    self.state.gaze_x.round() as i32,
                    self.state.gaze_y.round() as i32,
                )
            };
            let cx = target_x.clamp(bounds.x, bounds.x + bounds.width.max(0));
            let cy = target_y.clamp(bounds.y, bounds.y + bounds.height.max(0));
            let already_moved_there = raw_actions
                .iter()
                .rev()
                .find_map(|a| match a {
                    Action::Move { x, y } => Some((*x, *y)),
                    _ => None,
                })
                .is_some_and(|pos| pos == (cx, cy));
            if !already_moved_there && self.last_injected_cursor != Some((cx, cy)) {
                raw_actions.push(Action::Move { x: cx, y: cy });
            }
        }

        // 13. Sanitize actions, update held_buttons/drag_active, and execute on InputInjector.
        self.finish_actions(raw_actions, injector, &mut out);
        out.alerts.extend(self.take_alerts());
        out.state_changed = self.state != prev_state;
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_target_at(
        &mut self,
        gx: f64,
        gy: f64,
        allow_snap: bool,
        elements: &mut dyn ElementProvider,
    ) -> (i32, i32, Option<ClickTarget>) {
        if allow_snap && self.config.snap.enabled && !self.state.drag_active {
            if let Some(ref current) = self.last_snap_target {
                let (cx, cy) = SnapScorer::target_center(current);
                if (gx - f64::from(cx)).hypot(gy - f64::from(cy))
                    <= f64::from(self.config.snap.radius_px) * self.config.snap.hysteresis
                {
                    return (cx, cy, Some(current.clone()));
                }
            }
            let query = elements.elements_near(
                gx.round() as i32,
                gy.round() as i32,
                self.config.snap.radius_px as i32,
            );
            if let Some(best) = self
                .snap
                .pick_best(gx, gy, &query.targets, &self.config.snap)
            {
                let (cx, cy) = SnapScorer::target_center(best);
                return (cx, cy, Some(best.clone()));
            }
        }
        (gx.round() as i32, gy.round() as i32, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn trigger_click_at(
        &mut self,
        now: f64,
        gx: f64,
        gy: f64,
        mode: InteractionMode,
        allow_snap: bool,
        bounds: RectI32,
        elements: &mut dyn ElementProvider,
        raw_actions: &mut Vec<Action>,
        alerts: &mut Vec<SystemAlert>,
    ) -> bool {
        let (tx, ty, target) = self.resolve_target_at(gx, gy, allow_snap, elements);

        if let RiskyDecision::NeedsConfirmation(label) =
            self.safety
                .check_risky_gate(now, target.as_ref(), self.config.safety.confirm_risky)
        {
            self.state.risky_pending = Some(label.clone());
            self.pending_risky_action = Some((tx, ty, mode));
            self.dwell.reset();
            alerts.push(SystemAlert {
                level: "warn".to_owned(),
                code: "RISKY_CONFIRM_REQUIRED".to_owned(),
                message: format!("Confirm risky target '{label}' with a second activation."),
            });
            return false;
        }
        self.state.risky_pending = None;
        self.pending_risky_action = None;

        if !self.safety.can_click(now) {
            alerts.push(SystemAlert {
                level: "info".to_owned(),
                code: "RATE_LIMITED".to_owned(),
                message: "Click rate limit (3/s) reached.".to_owned(),
            });
            return false;
        }

        let mode_actions = self.actions_for_click_mode(mode);
        if mode_actions.is_empty() {
            return false;
        }

        self.safety.record_click(now);
        raw_actions.push(Action::Move { x: tx, y: ty });
        raw_actions.extend(mode_actions);
        self.push_undo(UndoEntry::ReversibleAction);

        if let Some(ref tgt) = target {
            self.record_adaptation_for_target(now, tgt, bounds);
        }

        if mode != InteractionMode::Drag
            || self.state.drag_active
            || self.safety.is_button_held(MouseButton::Left)
        {
            self.modes.consume_one_shot();
            self.state.mode = self.modes.mode();
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn trigger_mouse_down_at(
        &mut self,
        now: f64,
        gx: f64,
        gy: f64,
        button: MouseButton,
        allow_snap: bool,
        bounds: RectI32,
        elements: &mut dyn ElementProvider,
        raw_actions: &mut Vec<Action>,
        alerts: &mut Vec<SystemAlert>,
    ) -> bool {
        let (tx, ty, target) = self.resolve_target_at(gx, gy, allow_snap, elements);

        let mode_for_btn = match button {
            MouseButton::Left => InteractionMode::Left,
            MouseButton::Right => InteractionMode::Right,
            MouseButton::Middle => InteractionMode::Middle,
        };
        if let RiskyDecision::NeedsConfirmation(label) =
            self.safety
                .check_risky_gate(now, target.as_ref(), self.config.safety.confirm_risky)
        {
            self.state.risky_pending = Some(label.clone());
            self.pending_risky_action = Some((tx, ty, mode_for_btn));
            self.dwell.reset();
            alerts.push(SystemAlert {
                level: "warn".to_owned(),
                code: "RISKY_CONFIRM_REQUIRED".to_owned(),
                message: format!("Confirm risky target '{label}' with a second activation."),
            });
            return false;
        }
        self.state.risky_pending = None;
        self.pending_risky_action = None;

        if !self.safety.can_click(now) {
            alerts.push(SystemAlert {
                level: "info".to_owned(),
                code: "RATE_LIMITED".to_owned(),
                message: "Click rate limit (3/s) reached.".to_owned(),
            });
            return false;
        }

        self.safety.record_click(now);
        raw_actions.push(Action::Move { x: tx, y: ty });
        raw_actions.push(Action::MouseDown { button });
        self.push_undo(UndoEntry::ReversibleAction);

        if let Some(ref tgt) = target {
            self.record_adaptation_for_target(now, tgt, bounds);
        }
        true
    }

    fn record_adaptation_for_target(&mut self, now: f64, tgt: &ClickTarget, bounds: RectI32) {
        let Some(features) = self.last_valid_features else {
            return;
        };
        let (cx, cy) = SnapScorer::target_center(tgt);
        let area = i64::from(tgt.rect.width.max(0)) * i64::from(tgt.rect.height.max(0));
        let had_fix = self.last_fixation.is_some();
        let recorded = self.adaptation.record_if_eligible(
            AdaptationSample {
                t: now,
                features,
                target_x: f64::from(cx),
                target_y: f64::from(cy),
            },
            self.state.gaze_confidence,
            area,
            had_fix,
        );
        if recorded {
            if let Some(refitted) = self
                .adaptation
                .maybe_refit(now, self.model.as_ref(), bounds)
            {
                self.model = refitted;
            }
        }
    }

    fn finish_actions(
        &mut self,
        raw_actions: Vec<Action>,
        injector: &mut dyn InputInjector,
        out: &mut EngineTickOutput,
    ) {
        let sanitized = self.safety.sanitize_actions(raw_actions);
        self.state.held_buttons = self.safety.held_buttons().to_vec();
        self.state.drag_active =
            self.safety.is_button_held(MouseButton::Left) || self.dwell.is_drag_active();
        if self.state.drag_active {
            self.snap.clear();
            self.state.snap_rect = None;
            self.state.snap_label = None;
            self.last_snap_target = None;
        }

        for act in &sanitized {
            if let Action::Move { x, y } = act {
                self.last_injected_cursor = Some((*x, *y));
            }
            if let Err(err) = injector.execute(act) {
                self.state.last_error = Some(err.to_string());
            }
        }
        out.actions = sanitized;
    }
}

fn active_monitor_for(gx: f64, gy: f64, screens: &dyn ScreenInfo) -> RectI32 {
    let x = gx.round() as i32;
    let y = gy.round() as i32;
    for mon in screens.monitors() {
        let r = mon.rect;
        if x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height {
            return r;
        }
    }
    screens.primary_monitor().rect
}
