use thiserror::Error;

use crate::types::{Action, ClickTarget, MonitorInfo, RectI32, SwitchEvent, SwitchId};

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PlatformError {
    #[error("input injection failed: {0}")]
    InjectionFailed(String),
    #[error("platform unavailable: {0}")]
    Unavailable(String),
    #[error("invalid coordinate or action: {0}")]
    InvalidAction(String),
}

pub trait InputInjector: Send {
    fn execute(&mut self, action: &Action) -> Result<(), PlatformError>;
    fn cursor_pos(&self) -> Result<(i32, i32), PlatformError>;
    /// True if physical OS cursor moved beyond `tolerance_px` since last injected `Move`.
    fn physical_mouse_moved(&self, tolerance_px: i32) -> Result<bool, PlatformError>;
    fn double_click_time_ms(&self) -> u32;
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ElementQueryResult {
    pub targets: Vec<ClickTarget>,
    pub browser_a11y_empty: bool,
}

pub trait ElementProvider: Send {
    fn elements_near(&mut self, x: i32, y: i32, radius_px: i32) -> ElementQueryResult;
}

pub trait SwitchSource: Send {
    fn poll_events(&mut self) -> Vec<SwitchEvent>;
    fn is_connected(&self, id: SwitchId) -> bool;
}

pub trait ScreenInfo: Send + Sync {
    fn virtual_desktop(&self) -> RectI32;
    fn monitors(&self) -> Vec<MonitorInfo>;
    fn primary_monitor(&self) -> MonitorInfo;
}
