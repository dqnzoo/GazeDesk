use crate::types::{Action, ClickTarget, MouseButton};

pub const MAX_CLICKS_PER_SECOND: usize = 3;
const RISKY_PENDING_TIMEOUT_S: f64 = 8.0;

const RISKY_KEYWORDS: &[&str] = &[
    "close",
    "delete",
    "remove",
    "send",
    "submit",
    "uninstall",
    "format",
    "empty",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RiskyDecision {
    Proceed,
    NeedsConfirmation(String),
}

#[derive(Debug, Clone, PartialEq)]
struct PendingRisky {
    target_key: String,
    label: String,
    created_t: f64,
}

#[derive(Debug, Clone, Default)]
pub struct SafetyController {
    click_timestamps: Vec<f64>,
    risky_pending: Option<String>,
    pending_detail: Option<PendingRisky>,
    held_buttons: Vec<MouseButton>,
}

impl SafetyController {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn is_risky_name(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        RISKY_KEYWORDS.iter().any(|kw| lower.contains(kw))
    }

    #[must_use]
    pub fn is_risky_target(target: &ClickTarget) -> bool {
        target.is_risky || Self::is_risky_name(&target.name)
    }

    #[must_use]
    pub fn can_click(&mut self, now: f64) -> bool {
        if !now.is_finite() {
            return false;
        }
        self.click_timestamps
            .retain(|&t| now >= t && now - t < 1.0 - 1e-9);
        self.click_timestamps.len() < MAX_CLICKS_PER_SECOND
    }

    pub fn record_click(&mut self, now: f64) {
        if !now.is_finite() {
            return;
        }
        self.click_timestamps
            .retain(|&t| now >= t && now - t < 1.0 - 1e-9);
        self.click_timestamps.push(now);
    }

    pub fn set_risky_pending(&mut self, label: Option<String>) {
        self.risky_pending = label.clone();
        self.pending_detail = label.map(|lbl| PendingRisky {
            target_key: lbl.clone(),
            label: lbl,
            created_t: 0.0,
        });
    }

    #[must_use]
    pub fn risky_pending(&self) -> Option<&str> {
        self.risky_pending.as_deref()
    }

    /// Evaluates whether an action targeting `target` requires risky confirmation.
    /// First activation on a risky target sets `risky_pending` and returns `NeedsConfirmation`;
    /// second activation on the same target (or when `confirm_risky == false`) returns `Proceed`.
    pub fn check_risky_gate(
        &mut self,
        now: f64,
        target: Option<&ClickTarget>,
        confirm_risky: bool,
    ) -> RiskyDecision {
        if !confirm_risky {
            self.clear_risky();
            return RiskyDecision::Proceed;
        }
        let Some(tgt) = target else {
            return RiskyDecision::Proceed;
        };
        if !Self::is_risky_target(tgt) {
            return RiskyDecision::Proceed;
        }

        let key = if tgt.id.is_empty() {
            tgt.name.clone()
        } else {
            tgt.id.clone()
        };
        let label = if tgt.name.is_empty() {
            key.clone()
        } else {
            tgt.name.clone()
        };

        if let Some(ref pending) = self.pending_detail {
            if pending.target_key == key && (now - pending.created_t) <= RISKY_PENDING_TIMEOUT_S {
                self.clear_risky();
                return RiskyDecision::Proceed;
            }
        }

        self.risky_pending = Some(label.clone());
        self.pending_detail = Some(PendingRisky {
            target_key: key,
            label: label.clone(),
            created_t: now,
        });
        RiskyDecision::NeedsConfirmation(label)
    }

    pub fn expire_risky_if_stale(&mut self, now: f64, current_target_id: Option<&str>) {
        let Some(ref pending) = self.pending_detail else {
            return;
        };
        let timed_out = now.is_finite() && (now - pending.created_t) > RISKY_PENDING_TIMEOUT_S;
        let target_changed =
            current_target_id.is_some_and(|tid| !tid.is_empty() && tid != pending.target_key);
        if timed_out || target_changed {
            self.clear_risky();
        }
    }

    pub fn clear_risky(&mut self) {
        self.risky_pending = None;
        self.pending_detail = None;
    }

    #[must_use]
    pub fn release_all_action() -> Action {
        Action::ReleaseAll
    }

    #[must_use]
    pub fn held_buttons(&self) -> &[MouseButton] {
        &self.held_buttons
    }

    #[must_use]
    pub fn is_button_held(&self, button: MouseButton) -> bool {
        self.held_buttons.contains(&button)
    }

    #[must_use]
    pub fn has_held_buttons(&self) -> bool {
        !self.held_buttons.is_empty()
    }

    pub fn clear_held_buttons(&mut self) {
        self.held_buttons.clear();
    }

    /// Enforces non-contradictory action invariants and updates tracked `held_buttons`:
    /// - Never emits duplicate `MouseDown` for an already held button
    /// - Never emits `MouseUp` for a button that is not held
    /// - Never emits `Click`/`DoubleClick` for a button currently held
    /// - `ReleaseAll` clears all tracked held buttons
    pub fn sanitize_actions(&mut self, raw: Vec<Action>) -> Vec<Action> {
        let mut out = Vec::with_capacity(raw.len());
        for act in raw {
            match act {
                Action::MouseDown { button } => {
                    if !self.held_buttons.contains(&button) {
                        self.held_buttons.push(button);
                        out.push(Action::MouseDown { button });
                    }
                }
                Action::MouseUp { button } => {
                    if let Some(pos) = self.held_buttons.iter().position(|&b| b == button) {
                        self.held_buttons.remove(pos);
                        out.push(Action::MouseUp { button });
                    }
                }
                Action::Click { button } => {
                    if !self.held_buttons.contains(&button) {
                        out.push(Action::Click { button });
                    }
                }
                Action::DoubleClick => {
                    if !self.held_buttons.contains(&MouseButton::Left) {
                        out.push(Action::DoubleClick);
                    }
                }
                Action::ReleaseAll => {
                    self.held_buttons.clear();
                    out.push(Action::ReleaseAll);
                }
                other => out.push(other),
            }
        }
        out
    }
}
