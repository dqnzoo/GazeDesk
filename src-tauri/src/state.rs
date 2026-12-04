use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use arc_swap::ArcSwapOption;
use gazedesk_core::clock::{Clock, MonotonicClock};
use gazedesk_core::config::Config;
use gazedesk_core::engine::InteractionEngine;
use gazedesk_core::types::{EngineState, LandmarkFrame};
use parking_lot::Mutex;

pub struct AppState {
    pub clock: MonotonicClock,
    pub latest_frame: Arc<ArcSwapOption<LandmarkFrame>>,
    pub engine: Arc<Mutex<InteractionEngine>>,
    pub preview_active: Arc<AtomicBool>,
    pub switch_capture_active: Arc<AtomicBool>,
}

impl AppState {
    #[must_use]
    pub fn new() -> Self {
        Self {
            clock: MonotonicClock::new(),
            latest_frame: Arc::new(ArcSwapOption::empty()),
            engine: Arc::new(Mutex::new(InteractionEngine::new(Config::default()))),
            preview_active: Arc::new(AtomicBool::new(false)),
            switch_capture_active: Arc::new(AtomicBool::new(false)),
        }
    }

    #[must_use]
    pub fn now_s(&self) -> f64 {
        self.clock.now()
    }

    #[must_use]
    pub fn snapshot_state(&self) -> EngineState {
        self.engine.lock().state().clone()
    }

    pub fn set_preview_active(&self, active: bool) {
        self.preview_active.store(active, Ordering::SeqCst);
    }

    #[must_use]
    pub fn is_preview_active(&self) -> bool {
        self.preview_active.load(Ordering::SeqCst)
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}
