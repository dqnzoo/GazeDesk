use crate::types::InteractionMode;

#[derive(Debug, Clone, Default)]
pub struct ModeController {
    mode: InteractionMode,
    locked: bool,
    menu_open: bool,
    menu_highlight: usize,
}

impl ModeController {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_mode(&mut self, mode: InteractionMode, locked: bool) {
        self.mode = mode;
        self.locked = locked;
    }

    pub fn cycle_next(&mut self) -> InteractionMode {
        self.mode = match self.mode {
            InteractionMode::Left => InteractionMode::Right,
            InteractionMode::Right => InteractionMode::Double,
            InteractionMode::Double => InteractionMode::Middle,
            InteractionMode::Middle => InteractionMode::Drag,
            InteractionMode::Drag => InteractionMode::Scroll,
            InteractionMode::Scroll => InteractionMode::Left,
        };
        self.mode
    }

    pub fn cycle_prev(&mut self) -> InteractionMode {
        self.mode = match self.mode {
            InteractionMode::Left => InteractionMode::Scroll,
            InteractionMode::Right => InteractionMode::Left,
            InteractionMode::Double => InteractionMode::Right,
            InteractionMode::Middle => InteractionMode::Double,
            InteractionMode::Drag => InteractionMode::Middle,
            InteractionMode::Scroll => InteractionMode::Drag,
        };
        self.mode
    }

    pub fn consume_one_shot(&mut self) {
        if !self.locked {
            self.mode = InteractionMode::Left;
        }
    }

    #[must_use]
    pub fn mode(&self) -> InteractionMode {
        self.mode
    }

    #[must_use]
    pub fn is_locked(&self) -> bool {
        self.locked
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu_open
    }

    pub fn set_menu_open(&mut self, open: bool) {
        self.menu_open = open;
    }

    #[must_use]
    pub fn menu_highlight(&self) -> usize {
        self.menu_highlight
    }

    pub fn set_menu_highlight(&mut self, idx: usize) {
        self.menu_highlight = idx;
    }
}
