use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::Arc;

use arc_swap::ArcSwapOption;
use gazedesk_core::clock::{Clock, MonotonicClock};
use gazedesk_core::config::Config;
use gazedesk_core::engine::InteractionEngine;
use gazedesk_core::traits::InputInjector;
use gazedesk_core::types::{Action, EngineState, LandmarkFrame};
use gazedesk_platform::hooks::LowLevelHooksGuard;
use gazedesk_platform::hotkeys::PanicHotkeyGuard;
use gazedesk_platform::injector::WinInputInjector;
use gazedesk_platform::rawinput::WinSwitchSource;
use parking_lot::Mutex;

pub struct AppState {
    pub data_dir: PathBuf,
    pub clock: MonotonicClock,
    pub latest_frame: Arc<ArcSwapOption<LandmarkFrame>>,
    pub last_frame_arrival_bits: Arc<AtomicU64>,
    pub engine: Arc<Mutex<InteractionEngine>>,
    pub injector: Arc<Mutex<WinInputInjector>>,
    pub raw_switches: Arc<Mutex<WinSwitchSource>>,
    pub preview_active: Arc<AtomicBool>,
    pub switch_capture_active: Arc<AtomicBool>,
    pub panic_requested: Arc<AtomicBool>,
    pub shutdown: Arc<AtomicBool>,
    pub magnifier_hwnd: Arc<AtomicIsize>,
    pub hotkey_guard: Mutex<Option<PanicHotkeyGuard>>,
    pub hooks_guard: Mutex<Option<LowLevelHooksGuard>>,
}

impl AppState {
    #[must_use]
    pub fn new(data_dir: PathBuf) -> Self {
        let switches = WinSwitchSource::new();
        let capture_flag = switches.capture_flag();
        Self {
            data_dir,
            clock: MonotonicClock::new(),
            latest_frame: Arc::new(ArcSwapOption::empty()),
            last_frame_arrival_bits: Arc::new(AtomicU64::new((-1.0_f64).to_bits())),
            engine: Arc::new(Mutex::new(InteractionEngine::new(Config::default()))),
            injector: Arc::new(Mutex::new(WinInputInjector::new())),
            raw_switches: Arc::new(Mutex::new(switches)),
            preview_active: Arc::new(AtomicBool::new(false)),
            switch_capture_active: capture_flag,
            panic_requested: Arc::new(AtomicBool::new(false)),
            shutdown: Arc::new(AtomicBool::new(false)),
            magnifier_hwnd: Arc::new(AtomicIsize::new(0)),
            hotkey_guard: Mutex::new(None),
            hooks_guard: Mutex::new(None),
        }
    }

    #[must_use]
    pub fn now_s(&self) -> f64 {
        self.clock.now()
    }

    pub fn record_frame_arrival(&self, t_s: f64) {
        self.last_frame_arrival_bits
            .store(t_s.to_bits(), Ordering::Release);
    }

    #[must_use]
    pub fn last_frame_arrival_s(&self) -> Option<f64> {
        let t = f64::from_bits(self.last_frame_arrival_bits.load(Ordering::Acquire));
        if t >= 0.0 {
            Some(t)
        } else {
            None
        }
    }

    #[must_use]
    pub fn snapshot_state(&self) -> EngineState {
        self.engine.lock().state().clone()
    }

    pub fn execute_actions(&self, actions: &[Action]) {
        if actions.is_empty() {
            return;
        }
        let mut inj = self.injector.lock();
        for action in actions {
            if let Err(err) = inj.execute(action) {
                tracing::warn!(?err, "input injection failed");
            }
        }
    }

    pub fn release_all_now(&self) {
        let mut inj = self.injector.lock();
        let _ = inj.execute(&Action::ReleaseAll);
    }

    pub fn sync_switch_config(&self, cfg: &Config) {
        self.raw_switches
            .lock()
            .update_inputs(cfg.switches.inputs.clone());
        if let Some(hooks) = self.hooks_guard.lock().as_ref() {
            hooks.update_swallow_config(&cfg.switches);
        }
    }

    pub fn set_switch_capture(&self, active: bool) {
        self.raw_switches.lock().set_capture_active(active);
        if let Some(hooks) = self.hooks_guard.lock().as_ref() {
            hooks.set_capture_mode(active);
        }
    }

    pub fn set_hooks_paused(&self, paused: bool) {
        if let Some(hooks) = self.hooks_guard.lock().as_ref() {
            hooks.set_paused(paused);
        }
    }

    pub fn set_preview_active(&self, active: bool) {
        self.preview_active.store(active, Ordering::SeqCst);
    }

    #[must_use]
    pub fn is_preview_active(&self) -> bool {
        self.preview_active.load(Ordering::SeqCst)
    }
}
