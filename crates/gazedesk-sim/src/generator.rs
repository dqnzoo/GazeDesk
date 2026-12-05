use gazedesk_core::features::{
    LEFT_EAR_INDICES, LEFT_EYE_INNER, LEFT_EYE_OUTER, LEFT_IRIS_CENTER, LEFT_IRIS_RING,
    POSE_INDICES, RIGHT_EAR_INDICES, RIGHT_EYE_INNER, RIGHT_EYE_OUTER, RIGHT_IRIS_CENTER,
    RIGHT_IRIS_RING,
};
use gazedesk_core::types::{LandmarkFrame, RectI32, LANDMARK_FLOATS};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};

const DEFAULT_EAR: f32 = 0.30;
const BASE_HALF_FACE_W: f32 = 0.10; // default inter-outer-corner distance = 0.20

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SyntheticBlinkKind {
    Natural,
    Long,
    RestingLong,
    Double,
    WinkLeft,
    WinkRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlinkEventSpec {
    pub start_s: f64,
    pub duration_s: f64,
    pub kind: SyntheticBlinkKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftSpec {
    pub start_s: f64,
    pub end_s: f64,
    pub delta_center: [f32; 2],
    pub scale_multiplier: f32,
    pub delta_pose_deg: [f32; 3],
    pub iris_bias: [f32; 2],
}

impl Default for DriftSpec {
    fn default() -> Self {
        Self {
            start_s: 0.0,
            end_s: 1.0,
            delta_center: [0.0, 0.0],
            scale_multiplier: 1.0,
            delta_pose_deg: [0.0, 0.0, 0.0],
            iris_bias: [0.0, 0.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoiseConfig {
    pub iris_std: f32,
    pub pose_deg_std: f32,
    pub ear_ratio_std: f32,
    pub center_std: f32,
}

impl Default for NoiseConfig {
    fn default() -> Self {
        Self {
            iris_std: 0.0025,
            pose_deg_std: 0.15,
            ear_ratio_std: 0.008,
            center_std: 0.0008,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FramePoseParams {
    pub t_recv: f64,
    pub capture_lag_ms: f32,
    pub iris_dx: f32,
    pub iris_dy: f32,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub face_center: [f32; 2],
    pub face_scale: f32,
    pub ear_l_ratio: f32,
    pub ear_r_ratio: f32,
    pub include_transform: bool,
}

impl Default for FramePoseParams {
    fn default() -> Self {
        Self {
            t_recv: 0.0,
            capture_lag_ms: 8.0,
            iris_dx: 0.0,
            iris_dy: 0.0,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            face_center: [0.50, 0.48],
            face_scale: 0.20,
            ear_l_ratio: 1.0,
            ear_r_ratio: 1.0,
            include_transform: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GazeSegment {
    pub start_s: f64,
    pub end_s: f64,
    pub target_x: f64,
    pub target_y: f64,
}

#[derive(Debug, Clone)]
pub struct SyntheticGenerator {
    rng: StdRng,
    bounds: RectI32,
    noise: NoiseConfig,
    drift: Option<DriftSpec>,
    include_transform: bool,
}

impl SyntheticGenerator {
    #[must_use]
    pub fn new(seed: u64, bounds: RectI32) -> Self {
        Self {
            rng: StdRng::seed_from_u64(seed),
            bounds,
            noise: NoiseConfig::default(),
            drift: None,
            include_transform: true,
        }
    }

    #[must_use]
    pub fn with_noise(mut self, noise: NoiseConfig) -> Self {
        self.noise = noise;
        self
    }

    #[must_use]
    pub fn with_drift(mut self, drift: DriftSpec) -> Self {
        self.drift = Some(drift);
        self
    }

    #[must_use]
    pub fn with_transform(mut self, include_transform: bool) -> Self {
        self.include_transform = include_transform;
        self
    }

    fn sample_gaussian(&mut self, std_dev: f32) -> f32 {
        if std_dev <= 0.0 {
            return 0.0;
        }
        let u1: f32 = self.rng.gen_range(1e-6f32..1.0f32);
        let u2: f32 = self.rng.gen_range(0.0f32..std::f32::consts::TAU);
        let z0 = (-2.0 * u1.ln()).sqrt() * u2.cos();
        z0 * std_dev
    }

    #[must_use]
    pub fn bounds(&self) -> RectI32 {
        self.bounds
    }

    pub fn frame_for_gaze(
        &mut self,
        t: f64,
        gaze_x: f64,
        gaze_y: f64,
        ear_l_ratio: f32,
        ear_r_ratio: f32,
    ) -> LandmarkFrame {
        let w = f64::from(self.bounds.width.max(1));
        let h = f64::from(self.bounds.height.max(1));
        let nx = ((gaze_x - f64::from(self.bounds.x)) / w - 0.5) as f32;
        let ny = ((gaze_y - f64::from(self.bounds.y)) / h - 0.5) as f32;

        let mut iris_dx = nx * 0.28 + self.sample_gaussian(self.noise.iris_std);
        let mut iris_dy = ny * 0.22 + self.sample_gaussian(self.noise.iris_std);
        let mut yaw = nx * 6.0 + self.sample_gaussian(self.noise.pose_deg_std);
        let mut pitch = ny * 4.0 + self.sample_gaussian(self.noise.pose_deg_std);
        let mut roll = self.sample_gaussian(self.noise.pose_deg_std * 0.5);
        let mut center = [
            0.50 + nx * 0.02 + self.sample_gaussian(self.noise.center_std),
            0.48 + ny * 0.02 + self.sample_gaussian(self.noise.center_std),
        ];
        let mut scale = 0.20f32;

        if let Some(d) = self.drift {
            let alpha = if d.end_s > d.start_s {
                ((t - d.start_s) / (d.end_s - d.start_s)).clamp(0.0, 1.0) as f32
            } else if t >= d.start_s {
                1.0
            } else {
                0.0
            };
            if alpha > 0.0 {
                center[0] += d.delta_center[0] * alpha;
                center[1] += d.delta_center[1] * alpha;
                scale *= 1.0 + (d.scale_multiplier - 1.0) * alpha;
                yaw += d.delta_pose_deg[0] * alpha;
                pitch += d.delta_pose_deg[1] * alpha;
                roll += d.delta_pose_deg[2] * alpha;
                iris_dx += d.iris_bias[0] * alpha;
                iris_dy += d.iris_bias[1] * alpha;
            }
        }

        let ear_l = (ear_l_ratio + self.sample_gaussian(self.noise.ear_ratio_std)).clamp(0.08, 1.4);
        let ear_r = (ear_r_ratio + self.sample_gaussian(self.noise.ear_ratio_std)).clamp(0.08, 1.4);

        synthesize_landmark_frame(FramePoseParams {
            t_recv: t,
            capture_lag_ms: 8.0,
            iris_dx,
            iris_dy,
            yaw_deg: yaw,
            pitch_deg: pitch,
            roll_deg: roll,
            face_center: center,
            face_scale: scale,
            ear_l_ratio: ear_l,
            ear_r_ratio: ear_r,
            include_transform: self.include_transform,
        })
    }

    pub fn generate_stream(
        &mut self,
        start_s: f64,
        end_s: f64,
        fps: f64,
        segments: &[GazeSegment],
        blinks: &[BlinkEventSpec],
    ) -> Vec<LandmarkFrame> {
        let dt = 1.0 / fps.max(1.0);
        let count = (((end_s - start_s) / dt).floor() as usize).saturating_add(1);
        let mut frames = Vec::with_capacity(count);

        let default_x = f64::from(self.bounds.x + self.bounds.width / 2);
        let default_y = f64::from(self.bounds.y + self.bounds.height / 2);

        for i in 0..count {
            let t = start_s + (i as f64) * dt;
            let (gx, gy) = segments
                .iter()
                .find(|s| t >= s.start_s - 1e-9 && t <= s.end_s + 1e-9)
                .map_or((default_x, default_y), |s| (s.target_x, s.target_y));
            let (ear_l, ear_r) = ear_ratios_at(t, blinks);
            frames.push(self.frame_for_gaze(t, gx, gy, ear_l, ear_r));
        }
        frames
    }
}

#[must_use]
pub fn ear_ratios_at(t: f64, blinks: &[BlinkEventSpec]) -> (f32, f32) {
    let mut l_ratio = 1.0f32;
    let mut r_ratio = 1.0f32;

    for b in blinks {
        if t < b.start_s || t > b.start_s + b.duration_s {
            continue;
        }
        match b.kind {
            SyntheticBlinkKind::Natural
            | SyntheticBlinkKind::Long
            | SyntheticBlinkKind::RestingLong => {
                l_ratio = l_ratio.min(0.32);
                r_ratio = r_ratio.min(0.32);
            }
            SyntheticBlinkKind::Double => {
                // Two closures of 0.40 * duration_s separated by 0.20 * duration_s gap
                let rel = (t - b.start_s) / b.duration_s.max(1e-3);
                if rel <= 0.36 || rel >= 0.64 {
                    l_ratio = l_ratio.min(0.32);
                    r_ratio = r_ratio.min(0.32);
                }
            }
            SyntheticBlinkKind::WinkLeft => {
                l_ratio = l_ratio.min(0.32);
                r_ratio = r_ratio.max(0.98);
            }
            SyntheticBlinkKind::WinkRight => {
                l_ratio = l_ratio.max(0.98);
                r_ratio = r_ratio.min(0.32);
            }
        }
    }

    (l_ratio, r_ratio)
}

#[must_use]
pub fn empty_face_frame(t_recv: f64) -> LandmarkFrame {
    LandmarkFrame {
        t_recv,
        capture_lag_ms: 6.0,
        face_found: false,
        landmarks: Vec::new(),
        transform: None,
    }
}

#[must_use]
pub fn synthetic_neutral_frame(t_recv: f64) -> LandmarkFrame {
    synthesize_landmark_frame(FramePoseParams {
        t_recv,
        ..FramePoseParams::default()
    })
}

#[must_use]
pub fn synthesize_landmark_frame(params: FramePoseParams) -> LandmarkFrame {
    let mut lm = vec![0.0f32; LANDMARK_FLOATS];

    let scale_factor = (params.face_scale / (2.0 * BASE_HALF_FACE_W)).max(0.2);
    let cx = params.face_center[0];
    let cy = params.face_center[1];
    let roll = params.roll_deg.to_radians();
    let (sr, cr) = roll.sin_cos();

    let rot2d = |x: f32, y: f32| -> (f32, f32) {
        let sx = x * scale_factor;
        let sy = y * scale_factor;
        (cx + sx * cr - sy * sr, cy + sx * sr + sy * cr)
    };

    // Populate a plausible face oval / nose / chin silhouette before writing exact eye/pose landmarks
    // so non-key indices are finite and centered near the face.
    for idx in 0..478usize {
        let angle = (idx as f32) * 0.05;
        let r = 0.08 * scale_factor;
        set_lm(
            &mut lm,
            idx,
            (cx + r * angle.cos()).clamp(0.0, 1.0),
            (cy + r * angle.sin()).clamp(0.0, 1.0),
            0.0,
        );
    }

    // Left eye: width = 0.06 * scale_factor, EAR = 0.30 * ear_l_ratio
    let eye_w = 0.06f32;
    let l_outer = (-0.10f32, 0.0f32);
    let l_inner = (-0.04f32, 0.0f32);
    let l_h = 0.5 * DEFAULT_EAR * eye_w * params.ear_l_ratio;
    let l_pts = [
        l_outer,
        (-0.08, -l_h),
        (-0.06, -l_h),
        l_inner,
        (-0.06, l_h),
        (-0.08, l_h),
    ];
    for (idx, (lx, ly)) in LEFT_EAR_INDICES.into_iter().zip(l_pts) {
        let (rx, ry) = rot2d(lx, ly);
        set_lm(&mut lm, idx, rx, ry, 0.0);
    }

    let l_iris_local = (-0.07 + params.iris_dx * eye_w, params.iris_dy * eye_w);
    let iris_ring_r = 0.012f32;
    for (ring_i, idx) in LEFT_IRIS_RING.enumerate() {
        let (dx, dy) = match ring_i {
            0 => (0.0, 0.0),
            1 => (iris_ring_r, 0.0),
            2 => (0.0, -iris_ring_r),
            3 => (-iris_ring_r, 0.0),
            _ => (0.0, iris_ring_r),
        };
        let (rx, ry) = rot2d(l_iris_local.0 + dx, l_iris_local.1 + dy);
        set_lm(&mut lm, idx, rx, ry, 0.0);
    }
    let (lix, liy) = rot2d(l_iris_local.0, l_iris_local.1);
    set_lm(&mut lm, LEFT_IRIS_CENTER, lix, liy, 0.0);

    // Right eye: width = 0.06 * scale_factor, EAR = 0.30 * ear_r_ratio
    let r_inner = (0.04f32, 0.0f32);
    let r_outer = (0.10f32, 0.0f32);
    let r_h = 0.5 * DEFAULT_EAR * eye_w * params.ear_r_ratio;
    let r_pts = [
        r_inner,
        (0.06, -r_h),
        (0.08, -r_h),
        r_outer,
        (0.08, r_h),
        (0.06, r_h),
    ];
    for (idx, (rx0, ry0)) in RIGHT_EAR_INDICES.into_iter().zip(r_pts) {
        let (rx, ry) = rot2d(rx0, ry0);
        set_lm(&mut lm, idx, rx, ry, 0.0);
    }

    let r_iris_local = (0.07 + params.iris_dx * eye_w, params.iris_dy * eye_w);
    for (ring_i, idx) in RIGHT_IRIS_RING.enumerate() {
        let (dx, dy) = match ring_i {
            0 => (0.0, 0.0),
            1 => (iris_ring_r, 0.0),
            2 => (0.0, -iris_ring_r),
            3 => (-iris_ring_r, 0.0),
            _ => (0.0, iris_ring_r),
        };
        let (rx, ry) = rot2d(r_iris_local.0 + dx, r_iris_local.1 + dy);
        set_lm(&mut lm, idx, rx, ry, 0.0);
    }
    let (rix, riy) = rot2d(r_iris_local.0, r_iris_local.1);
    set_lm(&mut lm, RIGHT_IRIS_CENTER, rix, riy, 0.0);

    // 3D pose landmarks projected consistently for PnP fallback.
    let (sy, cy_r) = params.yaw_deg.to_radians().sin_cos();
    let (sp, cp) = params.pitch_deg.to_radians().sin_cos();
    let generic = [
        [0.0f32, 0.0, 0.045],
        [0.0, -0.070, 0.010],
        [-0.048, 0.036, 0.0],
        [0.048, 0.036, 0.0],
        [-0.030, -0.036, 0.015],
        [0.030, -0.036, 0.015],
    ];
    let tz = (0.48f32 / scale_factor).clamp(0.18, 2.5);
    for (&idx, g) in POSE_INDICES.iter().zip(generic.iter()) {
        // R_y(yaw) * R_x(pitch) * R_z(roll) * g
        let x1 = g[0] * cr - g[1] * sr;
        let y1 = g[0] * sr + g[1] * cr;
        let z1 = g[2];

        let x2 = x1;
        let y2 = y1 * cp - z1 * sp;
        let z2 = y1 * sp + z1 * cp;

        let x3 = x2 * cy_r + z2 * sy;
        let y3 = y2;
        let z3 = -x2 * sy + z2 * cy_r;

        let u = cx + x3 / (tz - z3);
        let v = cy - y3 / (tz - z3);
        set_lm(&mut lm, idx, u, v, z3);
    }

    // Re-apply eye corners when transform matrix is provided so iris/scale/center are exact.
    if params.include_transform {
        let (lox, loy) = rot2d(l_outer.0, l_outer.1);
        let (lix0, liy0) = rot2d(l_inner.0, l_inner.1);
        let (rix0, riy0) = rot2d(r_inner.0, r_inner.1);
        let (rox, roy) = rot2d(r_outer.0, r_outer.1);
        set_lm(&mut lm, LEFT_EYE_OUTER, lox, loy, 0.0);
        set_lm(&mut lm, LEFT_EYE_INNER, lix0, liy0, 0.0);
        set_lm(&mut lm, RIGHT_EYE_INNER, rix0, riy0, 0.0);
        set_lm(&mut lm, RIGHT_EYE_OUTER, rox, roy, 0.0);
    }

    let transform = if params.include_transform {
        let r00 = cy_r * cr + sy * sp * sr;
        let r10 = cp * sr;
        let r20 = -sy * cr + cy_r * sp * sr;

        let r01 = -cy_r * sr + sy * sp * cr;
        let r11 = cp * cr;
        let r21 = sy * sr + cy_r * sp * cr;

        let r02 = sy * cp;
        let r12 = -sp;
        let r22 = cy_r * cp;

        Some([
            r00, r10, r20, 0.0, //
            r01, r11, r21, 0.0, //
            r02, r12, r22, 0.0, //
            0.0, 0.0, 0.0, 1.0, //
        ])
    } else {
        None
    };

    LandmarkFrame {
        t_recv: params.t_recv,
        capture_lag_ms: params.capture_lag_ms.max(0.0),
        face_found: true,
        landmarks: lm,
        transform,
    }
}

fn set_lm(lm: &mut [f32], idx: usize, x: f32, y: f32, z: f32) {
    lm[idx * 3] = x;
    lm[idx * 3 + 1] = y;
    lm[idx * 3 + 2] = z;
}
