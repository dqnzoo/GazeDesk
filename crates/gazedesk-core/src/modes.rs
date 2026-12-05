use crate::types::{InteractionMode, SelectorChoice};

pub const EMPTY_AREA_RADIAL_DWELL_S: f64 = 1.500;
const EMPTY_AREA_ANCHOR_TOLERANCE_PX: f64 = 60.0;

pub const RADIAL_MENU_CHOICES: [SelectorChoice; 12] = [
    SelectorChoice::ModeLeft,
    SelectorChoice::ModeRight,
    SelectorChoice::ModeDouble,
    SelectorChoice::ModeMiddle,
    SelectorChoice::ModeDrag,
    SelectorChoice::ModeScroll,
    SelectorChoice::ToggleKeyboard,
    SelectorChoice::OpenMagnifier,
    SelectorChoice::TogglePause,
    SelectorChoice::ToggleSnap,
    SelectorChoice::QuickCorrection,
    SelectorChoice::Undo,
];

#[derive(Debug, Clone, Default)]
pub struct ModeController {
    mode: InteractionMode,
    locked: bool,
    menu_open: bool,
    menu_highlight: usize,
    empty_dwell_start: Option<f64>,
    empty_dwell_anchor: Option<(f64, f64)>,
    empty_dwell_triggered: bool,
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
        if !open {
            self.empty_dwell_start = None;
            self.empty_dwell_anchor = None;
        }
    }

    pub fn toggle_menu(&mut self) -> bool {
        let next = !self.menu_open;
        self.set_menu_open(next);
        if next {
            self.menu_highlight = 0;
        }
        next
    }

    #[must_use]
    pub fn menu_highlight(&self) -> usize {
        self.menu_highlight % RADIAL_MENU_CHOICES.len()
    }

    pub fn set_menu_highlight(&mut self, idx: usize) {
        self.menu_highlight = idx % RADIAL_MENU_CHOICES.len();
    }

    pub fn cycle_menu_highlight(&mut self) -> usize {
        self.menu_highlight = (self.menu_highlight + 1) % RADIAL_MENU_CHOICES.len();
        self.menu_highlight
    }

    pub fn cycle_menu_highlight_prev(&mut self) -> usize {
        let len = RADIAL_MENU_CHOICES.len();
        self.menu_highlight = (self.menu_highlight + len - 1) % len;
        self.menu_highlight
    }

    #[must_use]
    pub fn selected_menu_choice(&self) -> SelectorChoice {
        RADIAL_MENU_CHOICES[self.menu_highlight % RADIAL_MENU_CHOICES.len()]
    }

    /// Tracks 1500 ms fixation on an empty area (no snap targets) to open the radial menu.
    /// Returns `true` on the tick that the radial menu transitions to open.
    #[allow(clippy::too_many_arguments)]
    pub fn update_empty_area_menu(
        &mut self,
        now: f64,
        gaze_x: f64,
        gaze_y: f64,
        in_fixation: bool,
        has_snap_target: bool,
        suppressed: bool,
    ) -> bool {
        if self.menu_open || suppressed || !in_fixation || has_snap_target {
            self.empty_dwell_start = None;
            self.empty_dwell_anchor = None;
            if !in_fixation || has_snap_target {
                self.empty_dwell_triggered = false;
            }
            return false;
        }

        if self.empty_dwell_triggered {
            return false;
        }

        let reset_anchor = match self.empty_dwell_anchor {
            None => true,
            Some((ax, ay)) => (gaze_x - ax).hypot(gaze_y - ay) > EMPTY_AREA_ANCHOR_TOLERANCE_PX,
        };

        if reset_anchor || self.empty_dwell_start.is_none() {
            self.empty_dwell_start = Some(now);
            self.empty_dwell_anchor = Some((gaze_x, gaze_y));
            return false;
        }

        if let Some(start_t) = self.empty_dwell_start {
            if now - start_t >= EMPTY_AREA_RADIAL_DWELL_S {
                self.menu_open = true;
                self.menu_highlight = 0;
                self.empty_dwell_start = None;
                self.empty_dwell_anchor = None;
                self.empty_dwell_triggered = true;
                return true;
            }
        }

        false
    }

    pub fn reset_empty_area_timer(&mut self) {
        self.empty_dwell_start = None;
        self.empty_dwell_anchor = None;
        self.empty_dwell_triggered = false;
    }
}
