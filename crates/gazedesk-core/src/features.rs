use nalgebra::{Matrix3, SMatrix, SVector, Vector3};

use crate::types::{
    LandmarkFrame, Observation, QualityIssue, TrackingQualityEvent, LANDMARK_FLOATS,
};

pub const LEFT_EYE_OUTER: usize = 33;
pub const LEFT_EYE_INNER: usize = 133;
pub const LEFT_EAR_INDICES: [usize; 6] = [33, 160, 158, 133, 153, 144];
pub const LEFT_IRIS_CENTER: usize = 468;
pub const LEFT_IRIS_RING: std::ops::RangeInclusive<usize> = 468..=472;

pub const RIGHT_EYE_INNER: usize = 362;
pub const RIGHT_EYE_OUTER: usize = 263;
pub const RIGHT_EAR_INDICES: [usize; 6] = [362, 385, 387, 263, 373, 380];
pub const RIGHT_IRIS_CENTER: usize = 473;
pub const RIGHT_IRIS_RING: std::ops::RangeInclusive<usize> = 473..=477;

pub const POSE_INDICES: [usize; 6] = [1, 152, 33, 263, 61, 291];

/// Generic 3D face model (in meters, +X right, +Y up, +Z toward camera) aligned with `POSE_INDICES`.
const GENERIC_FACE_3D: [[f64; 3]; 6] = [
    [0.0, 0.0, 0.045],       // 1: nose tip
    [0.0, -0.070, 0.010],    // 152: chin
    [-0.048, 0.036, 0.0],    // 33: left eye outer corner
    [0.048, 0.036, 0.0],     // 263: right eye outer corner
    [-0.030, -0.036, 0.015], // 61: left mouth corner
    [0.030, -0.036, 0.015],  // 291: right mouth corner
];

#[derive(Debug, Clone, Default)]
pub struct FeatureExtractor;

impl FeatureExtractor {
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    #[must_use]
    pub fn extract(&self, frame: &LandmarkFrame, ear_baseline: Option<[f32; 2]>) -> Observation {
        if !frame.face_found || frame.landmarks.len() < LANDMARK_FLOATS {
            return Observation {
                t: frame.t_recv,
                face_found: false,
                head_pose: None,
                face_center: None,
                face_scale: None,
                ear: [None, None],
                iris_offset: [None, None],
                quality: 0.0,
            };
        }

        let lm = &frame.landmarks;

        let Some(left_outer) = landmark_xy(lm, LEFT_EYE_OUTER) else {
            return empty_obs(frame.t_recv);
        };
        let Some(left_inner) = landmark_xy(lm, LEFT_EYE_INNER) else {
            return empty_obs(frame.t_recv);
        };
        let Some(right_inner) = landmark_xy(lm, RIGHT_EYE_INNER) else {
            return empty_obs(frame.t_recv);
        };
        let Some(right_outer) = landmark_xy(lm, RIGHT_EYE_OUTER) else {
            return empty_obs(frame.t_recv);
        };

        let face_center = [
            0.25 * (left_outer[0] + left_inner[0] + right_inner[0] + right_outer[0]),
            0.25 * (left_outer[1] + left_inner[1] + right_inner[1] + right_outer[1]),
        ];
        let face_scale = dist_2d(left_outer, right_outer);

        let ear_l = compute_ear(lm, LEFT_EAR_INDICES);
        let ear_r = compute_ear(lm, RIGHT_EAR_INDICES);

        let head_pose = frame
            .transform
            .and_then(|m| decompose_transform_pose(&m))
            .or_else(|| solve_pnp_pose(lm));

        let left_valid = is_eye_valid(ear_l, ear_baseline.map(|b| b[0]));
        let right_valid = is_eye_valid(ear_r, ear_baseline.map(|b| b[1]));

        let iris_l = if left_valid {
            compute_iris_offset(
                lm,
                LEFT_EYE_OUTER,
                LEFT_EYE_INNER,
                LEFT_IRIS_CENTER,
                LEFT_IRIS_RING,
            )
        } else {
            None
        };
        let iris_r = if right_valid {
            compute_iris_offset(
                lm,
                RIGHT_EYE_INNER,
                RIGHT_EYE_OUTER,
                RIGHT_IRIS_CENTER,
                RIGHT_IRIS_RING,
            )
        } else {
            None
        };

        let quality = compute_quality(
            face_center,
            face_scale,
            head_pose,
            [ear_l, ear_r],
            [iris_l, iris_r],
            frame.capture_lag_ms,
        );

        Observation {
            t: frame.t_recv,
            face_found: true,
            head_pose,
            face_center: Some(face_center),
            face_scale: Some(face_scale),
            ear: [ear_l, ear_r],
            iris_offset: [iris_l, iris_r],
            quality,
        }
    }
}

fn empty_obs(t: f64) -> Observation {
    Observation {
        t,
        face_found: false,
        head_pose: None,
        face_center: None,
        face_scale: None,
        ear: [None, None],
        iris_offset: [None, None],
        quality: 0.0,
    }
}

fn landmark_xy(landmarks: &[f32], idx: usize) -> Option<[f32; 2]> {
    let base = idx.checked_mul(3)?;
    let x = *landmarks.get(base)?;
    let y = *landmarks.get(base + 1)?;
    let z = *landmarks.get(base + 2)?;
    if x.is_finite() && y.is_finite() && z.is_finite() {
        Some([x, y])
    } else {
        None
    }
}

fn dist_2d(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn compute_ear(landmarks: &[f32], indices: [usize; 6]) -> Option<f32> {
    let p1 = landmark_xy(landmarks, indices[0])?;
    let p2 = landmark_xy(landmarks, indices[1])?;
    let p3 = landmark_xy(landmarks, indices[2])?;
    let p4 = landmark_xy(landmarks, indices[3])?;
    let p5 = landmark_xy(landmarks, indices[4])?;
    let p6 = landmark_xy(landmarks, indices[5])?;

    let horiz = dist_2d(p1, p4);
    if horiz < 1e-5 {
        return None;
    }
    let v1 = dist_2d(p2, p6);
    let v2 = dist_2d(p3, p5);
    Some((v1 + v2) / (2.0 * horiz))
}

fn is_eye_valid(ear: Option<f32>, baseline: Option<f32>) -> bool {
    let Some(e) = ear else {
        return false;
    };
    if !e.is_finite() || e < 0.05 {
        return false;
    }
    if let Some(base) = baseline {
        if base > 0.0 && e < 0.7 * base {
            return false;
        }
    }
    true
}

fn compute_iris_offset(
    landmarks: &[f32],
    corner_a_idx: usize,
    corner_b_idx: usize,
    iris_center_idx: usize,
    iris_ring: std::ops::RangeInclusive<usize>,
) -> Option<[f32; 2]> {
    let a = landmark_xy(landmarks, corner_a_idx)?;
    let b = landmark_xy(landmarks, corner_b_idx)?;
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let eye_width = dx.hypot(dy);
    if eye_width < 1e-5 {
        return None;
    }

    let center = landmark_xy(landmarks, iris_center_idx);
    let iris = if let Some(c) = center {
        let mut wx = c[0] * 2.0;
        let mut wy = c[1] * 2.0;
        let mut total_w = 2.0f32;
        for idx in iris_ring {
            if idx == iris_center_idx {
                continue;
            }
            if let Some(pt) = landmark_xy(landmarks, idx) {
                if dist_2d(pt, c) <= eye_width * 0.35 {
                    wx += pt[0];
                    wy += pt[1];
                    total_w += 1.0;
                }
            }
        }
        [wx / total_w, wy / total_w]
    } else {
        let mut sx = 0.0f32;
        let mut sy = 0.0f32;
        let mut count = 0usize;
        for idx in iris_ring {
            if let Some(pt) = landmark_xy(landmarks, idx) {
                sx += pt[0];
                sy += pt[1];
                count += 1;
            }
        }
        if count > 0 {
            [sx / count as f32, sy / count as f32]
        } else {
            return None;
        }
    };

    // Eye-axis unit basis: u along corner_a -> corner_b, v perpendicular (+90 deg in image space).
    let ux = dx / eye_width;
    let uy = dy / eye_width;
    let vx = -uy;
    let vy = ux;

    let cx = 0.5 * (a[0] + b[0]);
    let cy = 0.5 * (a[1] + b[1]);
    let rel_x = iris[0] - cx;
    let rel_y = iris[1] - cy;

    let ox = (rel_x * ux + rel_y * uy) / eye_width;
    let oy = (rel_x * vx + rel_y * vy) / eye_width;
    if ox.is_finite() && oy.is_finite() {
        Some([ox, oy])
    } else {
        None
    }
}

/// Decomposes a column-major 4x4 MediaPipe facial transformation matrix into `[yaw, pitch, roll]` degrees.
fn decompose_transform_pose(m: &[f32; 16]) -> Option<[f32; 3]> {
    if !m.iter().all(|v| v.is_finite()) {
        return None;
    }
    let mat = Matrix3::new(
        f64::from(m[0]),
        f64::from(m[4]),
        f64::from(m[8]),
        f64::from(m[1]),
        f64::from(m[5]),
        f64::from(m[9]),
        f64::from(m[2]),
        f64::from(m[6]),
        f64::from(m[10]),
    );

    let svd = mat.svd(true, true);
    if svd.singular_values.min() < 1e-4 {
        return None;
    }
    let u = svd.u?;
    let v_t = svd.v_t?;
    let mut r = u * v_t;
    if r.determinant() < 0.0 {
        let mut u_adj = u;
        for row in 0..3 {
            u_adj[(row, 2)] = -u_adj[(row, 2)];
        }
        r = u_adj * v_t;
    }
    if r.determinant() <= 0.0 {
        return None;
    }

    let [yaw, pitch, roll] = rotation_to_yxz_deg(&r);
    Some([yaw as f32, pitch as f32, roll as f32])
}

/// Decomposes `R = R_y(yaw) * R_x(pitch) * R_z(roll)` into `[yaw, pitch, roll]` in degrees.
fn rotation_to_yxz_deg(r: &Matrix3<f64>) -> [f64; 3] {
    let sp = (-r[(1, 2)]).clamp(-1.0, 1.0);
    let pitch = sp.asin();
    let cp = pitch.cos();
    let (yaw, roll) = if cp.abs() > 1e-4 {
        (r[(0, 2)].atan2(r[(2, 2)]), r[(1, 0)].atan2(r[(1, 1)]))
    } else {
        ((-r[(2, 0)]).atan2(r[(0, 0)]), 0.0)
    };
    [yaw.to_degrees(), pitch.to_degrees(), roll.to_degrees()]
}

fn rotation_from_yxz_rad(yaw: f64, pitch: f64, roll: f64) -> Matrix3<f64> {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let (sz, cz) = roll.sin_cos();

    let ry = Matrix3::new(cy, 0.0, sy, 0.0, 1.0, 0.0, -sy, 0.0, cy);
    let rx = Matrix3::new(1.0, 0.0, 0.0, 0.0, cp, -sp, 0.0, sp, cp);
    let rz = Matrix3::new(cz, -sz, 0.0, sz, cz, 0.0, 0.0, 0.0, 1.0);
    ry * rx * rz
}

/// Geometric PnP pose fallback using damped Gauss-Newton (Levenberg-Marquardt) on 6 face landmarks.
fn solve_pnp_pose(landmarks: &[f32]) -> Option<[f32; 3]> {
    let mut obs_2d = [[0.0f64; 2]; 6];
    for (i, &idx) in POSE_INDICES.iter().enumerate() {
        let p = landmark_xy(landmarks, idx)?;
        obs_2d[i] = [f64::from(p[0]), f64::from(p[1])];
    }

    let eye_dist = (obs_2d[3][0] - obs_2d[2][0]).hypot(obs_2d[3][1] - obs_2d[2][1]);
    if eye_dist < 1e-4 {
        return Some([0.0, 0.0, 0.0]);
    }

    let focal = 1.0;
    let cx = 0.5;
    let cy = 0.5;
    let tz_init = (0.096 * focal / eye_dist).clamp(0.15, 5.0);
    let tx_init = (obs_2d[0][0] - cx) * tz_init / focal;
    let ty_init = -(obs_2d[0][1] - cy) * tz_init / focal;

    // Initial roll estimate from outer eye corners.
    let dx_eye = obs_2d[3][0] - obs_2d[2][0];
    let dy_eye = obs_2d[3][1] - obs_2d[2][1];
    let roll_init = (-dy_eye).atan2(dx_eye);

    let mut params = SVector::<f64, 6>::new(0.0, 0.0, roll_init, tx_init, ty_init, tz_init);

    let eval_residuals = |p: &SVector<f64, 6>| -> SVector<f64, 12> {
        let r = rotation_from_yxz_rad(p[0], p[1], p[2]);
        let mut res = SVector::<f64, 12>::zeros();
        for i in 0..6 {
            let m = Vector3::new(
                GENERIC_FACE_3D[i][0],
                GENERIC_FACE_3D[i][1],
                GENERIC_FACE_3D[i][2],
            );
            let pc_rot = r * m;
            let z_dist = (p[5] - pc_rot[2]).max(0.05);
            let u_pred = cx + focal * (pc_rot[0] + p[3]) / z_dist;
            let v_pred = cy - focal * (pc_rot[1] + p[4]) / z_dist;
            res[2 * i] = u_pred - obs_2d[i][0];
            res[2 * i + 1] = v_pred - obs_2d[i][1];
        }
        res
    };

    let mut lambda = 1e-3;
    let mut r0 = eval_residuals(&params);
    let mut cost = r0.norm_squared();
    let eps = 1e-5;

    for _ in 0..15 {
        let mut j = SMatrix::<f64, 12, 6>::zeros();
        for col in 0..6 {
            let mut p_plus = params;
            p_plus[col] += eps;
            let r_plus = eval_residuals(&p_plus);
            let col_vec = (r_plus - r0) / eps;
            for row in 0..12 {
                j[(row, col)] = col_vec[row];
            }
        }
        let jtj = j.transpose() * j;
        let damped = jtj + SMatrix::<f64, 6, 6>::identity() * lambda;
        let grad = j.transpose() * r0;
        let Some(chol) = damped.cholesky() else {
            lambda *= 10.0;
            continue;
        };
        let mut delta = -chol.solve(&grad);
        for k in 0..3 {
            delta[k] = delta[k].clamp(-0.35, 0.35);
        }
        let mut candidate = params + delta;
        candidate[5] = candidate[5].clamp(0.10, 8.0);

        let r_cand = eval_residuals(&candidate);
        let cand_cost = r_cand.norm_squared();
        if cand_cost < cost {
            params = candidate;
            r0 = r_cand;
            let improvement = (cost - cand_cost).abs();
            cost = cand_cost;
            lambda = (lambda * 0.5).max(1e-6);
            if improvement < 1e-10 {
                break;
            }
        } else {
            lambda *= 4.0;
        }
    }

    let yaw = params[0].to_degrees().clamp(-89.0, 89.0) as f32;
    let pitch = params[1].to_degrees().clamp(-89.0, 89.0) as f32;
    let mut roll = params[2].to_degrees() % 360.0;
    if roll > 180.0 {
        roll -= 360.0;
    } else if roll < -180.0 {
        roll += 360.0;
    }
    Some([yaw, pitch, roll as f32])
}

fn compute_quality(
    face_center: [f32; 2],
    face_scale: f32,
    head_pose: Option<[f32; 3]>,
    ear: [Option<f32>; 2],
    iris_offset: [Option<[f32; 2]>; 2],
    capture_lag_ms: f32,
) -> f32 {
    if !face_scale.is_finite() || face_scale < 1e-4 {
        return 0.0;
    }

    let mut q = 1.0f32;

    if face_scale < 0.07 {
        q *= (face_scale / 0.07).clamp(0.1, 1.0);
    } else if face_scale > 0.40 {
        q *= (0.40 / face_scale).clamp(0.1, 1.0);
    }

    if face_center[0] < 0.08
        || face_center[0] > 0.92
        || face_center[1] < 0.08
        || face_center[1] > 0.92
    {
        q *= 0.65;
    }

    if let Some([yaw, pitch, _roll]) = head_pose {
        let yaw_a = yaw.abs();
        let pitch_a = pitch.abs();
        if yaw_a > 45.0 || pitch_a > 35.0 {
            q *= 0.35;
        } else if yaw_a > 25.0 || pitch_a > 20.0 {
            q *= 0.75;
        }
    }

    match iris_offset {
        [Some(l), Some(r)] => {
            if (l[0] - r[0]).abs() > 0.25 || (l[1] - r[1]).abs() > 0.25 {
                q *= 0.55;
            }
            if l[0].abs() > 0.6 || l[1].abs() > 0.6 || r[0].abs() > 0.6 || r[1].abs() > 0.6 {
                q *= 0.6;
            }
        }
        [Some(_), None] | [None, Some(_)] => {
            q *= 0.85;
        }
        [None, None] => {
            let eyes_closed = ear.iter().all(|e| e.is_none_or(|v| v < 0.12));
            if eyes_closed {
                q *= 0.25;
            } else {
                q *= 0.2;
            }
        }
    }

    if capture_lag_ms.is_finite() && capture_lag_ms > 100.0 {
        q *= 0.8;
    }

    q.clamp(0.0, 1.0)
}

#[must_use]
pub fn feature_vector_15(obs: &Observation) -> Option<[f64; 15]> {
    if !obs.face_found {
        return None;
    }
    let (left, right) = match obs.iris_offset {
        [Some(l), Some(r)] => (l, r),
        [Some(l), None] => (l, l),
        [None, Some(r)] => (r, r),
        [None, None] => ([0.0, 0.0], [0.0, 0.0]),
    };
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
        return TrackingQualityEvent {
            score: 0.0,
            issues,
            face_box: None,
        };
    }

    let both_hidden = obs.iris_offset[0].is_none() && obs.iris_offset[1].is_none();
    let both_closed = obs.ear.iter().all(|e| e.is_none_or(|v| v < 0.05));
    if both_hidden || both_closed {
        issues.push(QualityIssue::EyesHidden);
    }

    if let Some([yaw, pitch, _]) = obs.head_pose {
        if yaw.abs() > 45.0 || pitch.abs() > 35.0 {
            issues.push(QualityIssue::Angle);
        }
    }

    if let Some(scale) = obs.face_scale {
        if scale < 0.07 || scale > 0.40 {
            issues.push(QualityIssue::Distance);
        }
    }

    if let [Some(l), Some(r)] = obs.iris_offset {
        if (l[0] - r[0]).abs() > 0.25
            || (l[1] - r[1]).abs() > 0.25
            || l[0].abs() > 0.6
            || l[1].abs() > 0.6
            || r[0].abs() > 0.6
            || r[1].abs() > 0.6
        {
            issues.push(QualityIssue::Glare);
        }
    }

    let off_center = obs
        .face_center
        .is_some_and(|c| c[0] < 0.08 || c[0] > 0.92 || c[1] < 0.08 || c[1] > 0.92);
    if (obs.quality < 0.45 && issues.is_empty()) || off_center {
        issues.push(QualityIssue::Light);
    }

    let face_box = obs.face_center.map(|c| {
        let scale = obs.face_scale.unwrap_or(0.15).max(0.05);
        let w = (scale * 2.0).clamp(0.10, 0.85);
        let h = (scale * 2.4).clamp(0.12, 0.90);
        [c[0] - 0.5 * w, c[1] - 0.5 * h, w, h]
    });

    TrackingQualityEvent {
        score: obs.quality,
        issues,
        face_box,
    }
}
