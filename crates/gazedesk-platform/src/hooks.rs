#[derive(Debug, Default)]
pub struct LowLevelHooksGuard;

impl LowLevelHooksGuard {
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}
