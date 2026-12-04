use gazedesk_core::traits::{ElementProvider, ElementQueryResult};

#[derive(Debug, Default)]
pub struct WinElementProvider;

impl WinElementProvider {
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl ElementProvider for WinElementProvider {
    fn elements_near(&mut self, _x: i32, _y: i32, _radius_px: i32) -> ElementQueryResult {
        ElementQueryResult::default()
    }
}
