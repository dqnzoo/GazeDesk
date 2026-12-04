use crate::types::{Action, ClickTarget};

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

#[derive(Debug, Clone, Default)]
pub struct SafetyController {
    click_timestamps: Vec<f64>,
    risky_pending: Option<String>,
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
        self.click_timestamps.retain(|&t| now - t < 1.0);
        self.click_timestamps.len() < 3
    }

    pub fn record_click(&mut self, now: f64) {
        self.click_timestamps.retain(|&t| now - t < 1.0);
        self.click_timestamps.push(now);
    }

    pub fn set_risky_pending(&mut self, label: Option<String>) {
        self.risky_pending = label;
    }

    #[must_use]
    pub fn risky_pending(&self) -> Option<&str> {
        self.risky_pending.as_deref()
    }

    #[must_use]
    pub fn release_all_action() -> Action {
        Action::ReleaseAll
    }
}
