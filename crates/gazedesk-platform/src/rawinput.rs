use gazedesk_core::traits::SwitchSource;
use gazedesk_core::types::{SwitchEvent, SwitchId};

#[derive(Debug, Default)]
pub struct WinRawInputSwitches;

impl WinRawInputSwitches {
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl SwitchSource for WinRawInputSwitches {
    fn poll_events(&mut self) -> Vec<SwitchEvent> {
        Vec::new()
    }

    fn is_connected(&self, _id: SwitchId) -> bool {
        true
    }
}
