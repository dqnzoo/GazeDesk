use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

use crate::clock::Clock;
use crate::traits::{
    ElementProvider, ElementQueryResult, InputInjector, PlatformError, ScreenInfo, SwitchSource,
};
use crate::types::{Action, ClickTarget, MonitorInfo, RectI32, SwitchEvent, SwitchId};

#[derive(Debug, Clone)]
pub struct FakeClock {
    bits: Arc<AtomicU64>,
}

impl FakeClock {
    #[must_use]
    pub fn new(initial_s: f64) -> Self {
        Self {
            bits: Arc::new(AtomicU64::new(initial_s.to_bits())),
        }
    }

    pub fn set(&self, t_s: f64) {
        self.bits.store(t_s.to_bits(), Ordering::SeqCst);
    }

    pub fn advance(&self, dt_s: f64) {
        let next = self.now() + dt_s;
        self.set(next);
    }
}

impl Default for FakeClock {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl Clock for FakeClock {
    fn now(&self) -> f64 {
        f64::from_bits(self.bits.load(Ordering::SeqCst))
    }
}

#[derive(Debug, Default)]
pub struct FakeInjector {
    pub actions: Vec<Action>,
    pub cursor: (i32, i32),
    pub physical_moved: bool,
    pub double_click_ms: u32,
}

impl FakeInjector {
    #[must_use]
    pub fn new() -> Self {
        Self {
            actions: Vec::new(),
            cursor: (0, 0),
            physical_moved: false,
            double_click_ms: 500,
        }
    }
}

impl InputInjector for FakeInjector {
    fn execute(&mut self, action: &Action) -> Result<(), PlatformError> {
        if let Action::Move { x, y } = action {
            self.cursor = (*x, *y);
        }
        self.actions.push(action.clone());
        Ok(())
    }

    fn cursor_pos(&self) -> Result<(i32, i32), PlatformError> {
        Ok(self.cursor)
    }

    fn physical_mouse_moved(&self, _tolerance_px: i32) -> Result<bool, PlatformError> {
        Ok(self.physical_moved)
    }

    fn double_click_time_ms(&self) -> u32 {
        self.double_click_ms
    }
}

#[derive(Debug, Default)]
pub struct FakeElementProvider {
    pub targets: Vec<ClickTarget>,
    pub browser_a11y_empty: bool,
}

impl ElementProvider for FakeElementProvider {
    fn elements_near(&mut self, x: i32, y: i32, radius_px: i32) -> ElementQueryResult {
        let r2 = i64::from(radius_px) * i64::from(radius_px);
        let filtered = self
            .targets
            .iter()
            .filter(|target| {
                let cx = target.rect.x + target.rect.width / 2;
                let cy = target.rect.y + target.rect.height / 2;
                let dx = i64::from(cx - x);
                let dy = i64::from(cy - y);
                dx * dx + dy * dy <= r2
            })
            .cloned()
            .collect();
        ElementQueryResult {
            targets: filtered,
            browser_a11y_empty: self.browser_a11y_empty,
        }
    }
}

#[derive(Debug, Default)]
pub struct FakeSwitchSource {
    pub queued: Vec<SwitchEvent>,
    pub a_connected: bool,
    pub b_connected: bool,
}

impl FakeSwitchSource {
    #[must_use]
    pub fn new() -> Self {
        Self {
            queued: Vec::new(),
            a_connected: true,
            b_connected: true,
        }
    }
}

impl SwitchSource for FakeSwitchSource {
    fn poll_events(&mut self) -> Vec<SwitchEvent> {
        std::mem::take(&mut self.queued)
    }

    fn is_connected(&self, id: SwitchId) -> bool {
        match id {
            SwitchId::A => self.a_connected,
            SwitchId::B => self.b_connected,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FakeScreenInfo {
    pub desktop: RectI32,
    pub monitor_list: Vec<MonitorInfo>,
}

impl Default for FakeScreenInfo {
    fn default() -> Self {
        let primary = MonitorInfo {
            id: "DISPLAY1".to_owned(),
            name: "Primary 1080p".to_owned(),
            rect: RectI32 {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            scale_factor: 1.0,
            is_primary: true,
        };
        Self {
            desktop: primary.rect,
            monitor_list: vec![primary],
        }
    }
}

impl ScreenInfo for FakeScreenInfo {
    fn virtual_desktop(&self) -> RectI32 {
        self.desktop
    }

    fn monitors(&self) -> Vec<MonitorInfo> {
        self.monitor_list.clone()
    }

    fn primary_monitor(&self) -> MonitorInfo {
        self.monitor_list
            .iter()
            .find(|m| m.is_primary)
            .cloned()
            .unwrap_or_else(|| MonitorInfo {
                id: "DISPLAY1".to_owned(),
                name: "Primary".to_owned(),
                rect: self.desktop,
                scale_factor: 1.0,
                is_primary: true,
            })
    }
}
