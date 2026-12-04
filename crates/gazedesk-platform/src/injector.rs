use gazedesk_core::traits::{InputInjector, PlatformError};
use gazedesk_core::types::Action;

#[derive(Debug, Default)]
pub struct WinInputInjector {
    last_injected_pos: Option<(i32, i32)>,
}

impl WinInputInjector {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Drop for WinInputInjector {
    fn drop(&mut self) {
        let _ = self.execute(&Action::ReleaseAll);
    }
}

impl InputInjector for WinInputInjector {
    fn execute(&mut self, action: &Action) -> Result<(), PlatformError> {
        if let Action::Move { x, y } = action {
            self.last_injected_pos = Some((*x, *y));
        }
        Ok(())
    }

    fn cursor_pos(&self) -> Result<(i32, i32), PlatformError> {
        Ok(self.last_injected_pos.unwrap_or((0, 0)))
    }

    fn physical_mouse_moved(&self, _tolerance_px: i32) -> Result<bool, PlatformError> {
        Ok(false)
    }

    fn double_click_time_ms(&self) -> u32 {
        500
    }
}
