use crate::config::SnapConfig;
use crate::types::{ClickTarget, TargetControlType};

pub const MIN_SNAP_RADIUS_PX: u32 = 60;
pub const MAX_SNAP_RADIUS_PX: u32 = 160;
const HYSTERESIS_BONUS: f64 = 20.0;

#[derive(Debug, Clone, Default)]
pub struct SnapScorer {
    last_snap_id: Option<String>,
}

impl SnapScorer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn dist_to_target(gaze_x: f64, gaze_y: f64, target: &ClickTarget) -> f64 {
        let left = f64::from(target.rect.x);
        let top = f64::from(target.rect.y);
        let right = f64::from(target.rect.x + target.rect.width.max(0));
        let bottom = f64::from(target.rect.y + target.rect.height.max(0));

        let dx = if gaze_x < left {
            left - gaze_x
        } else if gaze_x > right {
            gaze_x - right
        } else {
            0.0
        };
        let dy = if gaze_y < top {
            top - gaze_y
        } else if gaze_y > bottom {
            gaze_y - bottom
        } else {
            0.0
        };
        (dx * dx + dy * dy).sqrt()
    }

    #[must_use]
    pub fn target_center(target: &ClickTarget) -> (i32, i32) {
        (
            target.rect.x + target.rect.width.max(0) / 2,
            target.rect.y + target.rect.height.max(0) / 2,
        )
    }

    #[must_use]
    pub fn score_target(
        &self,
        gaze_x: f64,
        gaze_y: f64,
        target: &ClickTarget,
        previous_id: Option<&str>,
    ) -> f64 {
        let dist = Self::dist_to_target(gaze_x, gaze_y, target);
        let area = f64::from(target.rect.width.max(0)) * f64::from(target.rect.height.max(0));
        let type_bonus = match target.control_type {
            TargetControlType::Button
            | TargetControlType::Hyperlink
            | TargetControlType::SplitButton => 15.0,
            TargetControlType::CheckBox
            | TargetControlType::RadioButton
            | TargetControlType::MenuItem
            | TargetControlType::TabItem
            | TargetControlType::ComboBox => 12.0,
            TargetControlType::ListItem | TargetControlType::TreeItem => 8.0,
            TargetControlType::Edit => 5.0,
            TargetControlType::Other => 0.0,
        };
        let hysteresis = if previous_id == Some(target.id.as_str()) {
            HYSTERESIS_BONUS
        } else {
            0.0
        };

        dist + 0.002 * area - type_bonus - hysteresis
    }

    /// Picks the best target among `candidates` within `radius_px` (clamped to `60..=160 px`).
    /// Previously snapped target receives `1.5x` (`cfg.hysteresis`) sticky hold radius and `-20` score bonus.
    pub fn pick_best<'a>(
        &mut self,
        gaze_x: f64,
        gaze_y: f64,
        candidates: &'a [ClickTarget],
        cfg: &SnapConfig,
    ) -> Option<&'a ClickTarget> {
        if !cfg.enabled || candidates.is_empty() || !gaze_x.is_finite() || !gaze_y.is_finite() {
            self.last_snap_id = None;
            return None;
        }

        let base_radius = f64::from(cfg.radius_px.clamp(MIN_SNAP_RADIUS_PX, MAX_SNAP_RADIUS_PX));
        let sticky_radius = base_radius * cfg.hysteresis.max(1.0);
        let prev = self.last_snap_id.as_deref();

        let best = candidates
            .iter()
            .filter(|t| t.rect.width > 0 && t.rect.height > 0)
            .filter(|t| {
                let dist = Self::dist_to_target(gaze_x, gaze_y, t);
                let max_r = if prev == Some(t.id.as_str()) {
                    sticky_radius
                } else {
                    base_radius
                };
                dist <= max_r
            })
            .min_by(|a, b| {
                let sa = self.score_target(gaze_x, gaze_y, a, prev);
                let sb = self.score_target(gaze_x, gaze_y, b, prev);
                sa.total_cmp(&sb)
            });

        self.last_snap_id = best.map(|t| t.id.clone());
        best
    }

    /// Fixation-gated snapping: returns `None` and clears lock when not in a fixation.
    pub fn pick_best_if_fixated<'a>(
        &mut self,
        gaze_x: f64,
        gaze_y: f64,
        in_fixation: bool,
        candidates: &'a [ClickTarget],
        cfg: &SnapConfig,
    ) -> Option<&'a ClickTarget> {
        if !in_fixation {
            self.clear();
            return None;
        }
        self.pick_best(gaze_x, gaze_y, candidates, cfg)
    }

    #[must_use]
    pub fn last_snap_id(&self) -> Option<&str> {
        self.last_snap_id.as_deref()
    }

    pub fn clear(&mut self) {
        self.last_snap_id = None;
    }
}
