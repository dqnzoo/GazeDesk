#[derive(Debug, Default)]
pub struct PanicHotkeyGuard;

impl PanicHotkeyGuard {
    #[must_use]
    pub fn start<F>(_hotkey: &str, _on_panic_hotkey: F) -> Self
    where
        F: Fn() + Send + 'static,
    {
        Self
    }
}
