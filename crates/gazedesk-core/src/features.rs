use crate::types::{LandmarkFrame, Observation, QualityIssue, TrackingQualityEvent};

#[derive(Debug, Clone, Default)]
pub struct FeatureExtractor;

impl FeatureExtractor {
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    #[must_use]
    pub fn extract(&self, frame: &LandmarkFrame, _ear_baseline: Option<[f32; 2]>) -> Observation {
        Observation {
            t: frame.t_recv,
            face_found: frame.face_found,
            head_pose: if frame.face_found {
                Some([0.0, 0.0, 0.0])
            } else {
                None
            },
            face_center: if frame.face_found {
                Some([0.5, 0.5])
            } else {
                None
            },
            face_scale: if frame.face_found { Some(0.15) } else { None },
            ear: if frame.face_found {
                [Some(0.30), Some(0.30)]
            } else {
                [None, None]
            },
            iris_offset: if frame.face_found {
                [Some([0.0, 0.0]), Some([0.0, 0.0])]
            } else {
                [None, None]
            },
            quality: if frame.face_found { 1.0 } else { 0.0 },
        }
    }
}

#[must_use]
pub fn feature_vector_15(obs: &Observation) -> Option<[f64; 15]> {
    if !obs.face_found {
        return None;
    }
    let left = obs.iris_offset[0].unwrap_or([0.0, 0.0]);
    let right = obs.iris_offset[1].unwrap_or([0.0, 0.0]);
    let pose = obs.head_pose.unwrap_or([0.0, 0.0, 0.0]);
    let center = obs.face_center.unwrap_or([0.5, 0.5]);
    let scale = f64::from(obs.face_scale.unwrap_or(0.15).max(1e-4));
    let avg_ear = match obs.ear {
        [Some(l), Some(r)] => f64::from((l + r) * 0.5),
        [Some(l), None] => f64::from(l),
        [None, Some(r)] => f64::from(r),
        [None, None] => 0.0,
    };

    Some([
        f64::from(left[0]),
        f64::from(left[1]),
        f64::from(right[0]),
        f64::from(right[1]),
        f64::from((left[0] + right[0]) * 0.5),
        f64::from((left[1] + right[1]) * 0.5),
        f64::from(pose[0]),
        f64::from(pose[1]),
        f64::from(pose[2]),
        f64::from(center[0]),
        f64::from(center[1]),
        scale,
        1.0 / scale,
        avg_ear,
        f64::from(obs.quality),
    ])
}

#[must_use]
pub fn diagnose_quality(obs: &Observation) -> TrackingQualityEvent {
    let mut issues = Vec::new();
    if !obs.face_found {
        issues.push(QualityIssue::EyesHidden);
    } else if obs.quality < 0.3 {
        issues.push(QualityIssue::Light);
    }
    TrackingQualityEvent {
        score: obs.quality,
        issues,
        face_box: obs
            .face_center
            .map(|c| [c[0] - 0.15, c[1] - 0.15, 0.30, 0.30]),
    }
}
