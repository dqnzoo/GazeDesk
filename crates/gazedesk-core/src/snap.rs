use crate::config::SnapConfig;
use crate::types::{ClickTarget, TargetControlType};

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
    pub fn score_target(
        &self,
        gaze_x: f64,
        gaze_y: f64,
        target: &ClickTarget,
        previous_id: Option<&str>,
    ) -> f64 {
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
        let dist = (dx * dx + dy * dy).sqrt();
        let area = f64::from(target.rect.width.max(0)) * f64::from(target.rect.height.max(0));
        let type_bonus = match target.control_type {
            TargetControlType::Button | TargetControlType::Hyperlink => 15.0,
            TargetControlType::ListItem => 8.0,
            TargetControlType::Edit => 5.0,
            _ => 0.0,
        };
        let hysteresis = if previous_id == Some(target.id.as_str()) {
            20.0
        } else {
            0.0
        };

        dist + 0.002 * area - type_bonus - hysteresis
    }

    pub fn pick_best<'a>(
        &mut self,
        gaze_x: f64,
        gaze_y: f64,
        candidates: &'a [ClickTarget],
        cfg: &SnapConfig,
    ) -> Option<&'a ClickTarget> {
        if !cfg.enabled || candidates.is_empty() {
            self.last_snap_id = None;
            return None;
        }
        let prev = self.last_snap_id.as_deref();
        let best = candidates.iter().min_by(|a, b| {
            let sa = self.score_target(gaze_x, gaze_y, a, prev);
            let sb = self.score_target(gaze_x, gaze_y, b, prev);
            sa.total_cmp(&sb)
        });
        self.last_snap_id = best.map(|t| t.id.clone());
        best
    }

    pub fn clear(&mut self) {
        self.last_snap_id = None;
    }
}
