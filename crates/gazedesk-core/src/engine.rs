use crate::adapt::AdaptationManager;
use crate::blink::BlinkDetector;
use crate::calibration::CalibrationManager;
use crate::config::Config;
use crate::dwell::DwellTracker;
use crate::features::{diagnose_quality, feature_vector_15, FeatureExtractor};
use crate::filters::{DeadzoneFilter, OneEuro};
use crate::fixation::FixationDetector;
use crate::keyboard_predict::WordPredictor;
use crate::model::{GazeModel, RidgeGazeModel};
use crate::modes::ModeController;
use crate::safety::SafetyController;
use crate::snap::SnapScorer;
use crate::switches::SwitchRecognizer;
use crate::traits::{ElementProvider, InputInjector, ScreenInfo, SwitchSource};
use crate::types::{
    Action, CalibrationPointEvent, CalibrationResult, CursorMode, EngineState, FreezeReason,
    InteractionMode, KeyboardKeyPayload, LandmarkFrame, RectI32, SelectorChoice, SystemAlert,
    TrackingQualityEvent,
};

#[derive(Debug, Clone, Default)]
pub struct EngineTickOutput {
    pub actions: Vec<Action>,
    pub state_changed: bool,
    pub calibration_point: Option<CalibrationPointEvent>,
    pub calibration_result: Option<CalibrationResult>,
    pub tracking_quality: Option<TrackingQualityEvent>,
    pub alerts: Vec<SystemAlert>,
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
        }
    }

    pub fn set_word_list(&mut self, contents: &str) {
        self.predictor = WordPredictor::from_word_list(contents);
    }

    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    #[must_use]
    pub fn state(&self) -> &EngineState {
        &self.state
    }

    pub fn update_config(&mut self, config: Config) {
        self.filter_x = OneEuro::new(config.filter.mincutoff, config.filter.beta, 1.0);
        self.filter_y = OneEuro::new(config.filter.mincutoff, config.filter.beta, 1.0);
        self.config = config;
    }

    pub fn set_model(&mut self, model: Box<dyn GazeModel>) {
        self.model = model;
    }

    pub fn pause(&mut self) -> Vec<Action> {
        self.state.paused = true;
        self.state.cursor_mode = CursorMode::Frozen;
        self.state.freeze_reason = Some(FreezeReason::Paused);
        self.state.held_buttons.clear();
        self.state.drag_active = false;
        self.switches.release_all();
        self.dwell.reset();
        vec![SafetyController::release_all_action()]
    }

    pub fn resume(&mut self) {
        self.state.paused = false;
        self.state.cursor_mode = CursorMode::Gaze;
        self.state.freeze_reason = None;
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
            SelectorChoice::ModeLeft => self.set_mode(InteractionMode::Left, false),
            SelectorChoice::ModeRight => self.set_mode(InteractionMode::Right, false),
            SelectorChoice::ModeDouble => self.set_mode(InteractionMode::Double, false),
            SelectorChoice::ModeMiddle => self.set_mode(InteractionMode::Middle, false),
            SelectorChoice::ModeDrag => self.set_mode(InteractionMode::Drag, false),
            SelectorChoice::ModeScroll => self.set_mode(InteractionMode::Scroll, false),
            SelectorChoice::ToggleKeyboard => {
                self.state.keyboard_open = !self.state.keyboard_open;
            }
            SelectorChoice::TogglePause => {
                if self.state.paused {
                    self.resume();
                } else {
                    return self.pause();
                }
            }
            SelectorChoice::OpenMagnifier => {
                self.state.magnifier_active = true;
            }
            SelectorChoice::ToggleSnap => {
                self.config.snap.enabled = !self.config.snap.enabled;
                if !self.config.snap.enabled {
                    self.state.snap_rect = None;
                    self.state.snap_label = None;
                }
            }
            SelectorChoice::QuickCorrection | SelectorChoice::Undo => {}
        }
        Vec::new()
    }

    pub fn handle_keyboard_key(&mut self, payload: &KeyboardKeyPayload) -> Vec<Action> {
        if payload.kind == "suggestion" {
            self.predictor.learn_word(&payload.value);
        }
        Vec::new()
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
        self.safety.set_risky_pending(None);
        self.state.risky_pending = None;
        if accepted {
            Vec::new()
        } else {
            vec![SafetyController::release_all_action()]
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

        let _switch_events = switches.poll_events();

        if let Some(frame) = latest_frame {
            self.last_frame_t = Some(frame.t_recv);
            let obs = self.features.extract(frame, self.blinks.ear_baseline());
            out.tracking_quality = Some(diagnose_quality(&obs));
            let _ = self.adaptation.check_drift(&obs);

            if let Some(vec15) = feature_vector_15(&obs) {
                let bounds = screens.virtual_desktop();
                let (raw_x, raw_y, conf) = self.model.predict(&vec15, bounds);
                let fx = self.filter_x.filter(raw_x, now);
                let fy = self.filter_y.filter(raw_y, now);
                let (dz_x, dz_y) =
                    self.deadzone
                        .filter(fx, fy, f64::from(self.config.filter.deadzone_px));
                let fix = self.fixation.update(now, dz_x, dz_y, &self.config.fixation);

                self.state.gaze_x = dz_x;
                self.state.gaze_y = dz_y;
                self.state.gaze_confidence = conf;
                self.state.gaze_valid = obs.face_found;

                if !self.state.paused && self.config.snap.enabled && fix.is_some() {
                    let query = elements.elements_near(
                        dz_x.round() as i32,
                        dz_y.round() as i32,
                        self.config.snap.radius_px as i32,
                    );
                    self.state.browser_a11y_empty = query.browser_a11y_empty;
                    if let Some(best) =
                        self.snap
                            .pick_best(dz_x, dz_y, &query.targets, &self.config.snap)
                    {
                        self.state.snap_rect = Some(best.rect);
                        self.state.snap_label = Some(best.name.clone());
                    } else {
                        self.state.snap_rect = None;
                        self.state.snap_label = None;
                    }
                }
            } else {
                self.state.gaze_valid = false;
                self.state.gaze_confidence = 0.0;
            }
        } else if let Some(last_t) = self.last_frame_t {
            let elapsed = now - last_t;
            if elapsed >= f64::from(self.config.safety.auto_pause_no_face_s.max(1))
                && !self.state.paused
            {
                let release = self.pause();
                for act in &release {
                    let _ = injector.execute(act);
                }
                out.actions.extend(release);
            } else if elapsed >= 0.5 && !self.state.paused {
                self.state.gaze_valid = false;
                self.state.cursor_mode = CursorMode::Frozen;
                self.state.freeze_reason = Some(FreezeReason::WatchdogTimeout);
            }
        }

        out.state_changed = self.state != prev_state;
        out
    }
}
