#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowRoleStyle {
    NoActivateTool,
    ClickThroughOverlay,
}

pub fn apply_window_style(_hwnd_raw: isize, _style: WindowRoleStyle) -> bool {
    true
}
