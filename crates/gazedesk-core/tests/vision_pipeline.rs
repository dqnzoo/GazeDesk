use gazedesk_core::adapt::{AdaptationManager, AdaptationSample};
use gazedesk_core::blink::{BlinkDetector, BlinkKind};
use gazedesk_core::calibration::{
    generate_calibration_pattern, generate_validation_points, reject_mad_outliers_and_median,
    CalibrationManager,
};
use gazedesk_core::config::{CalibrationConfig, CalibrationMethod, ClickConfig, FixationConfig};
use gazedesk_core::features::{
    diagnose_quality, feature_vector_15, FeatureExtractor, LEFT_EAR_INDICES, LEFT_EYE_INNER,
    LEFT_EYE_OUTER, LEFT_IRIS_CENTER, LEFT_IRIS_RING, POSE_INDICES, RIGHT_EAR_INDICES,
    RIGHT_EYE_INNER, RIGHT_EYE_OUTER, RIGHT_IRIS_CENTER, RIGHT_IRIS_RING,
};
use gazedesk_core::filters::{DeadzoneFilter, OneEuro};
use gazedesk_core::fixation::FixationDetector;
use gazedesk_core::model::{
    fit_best_model, model_from_json, CalibrationSample, GazeModel, InteractionRidgeModel,
    KernelRidgeModel, RidgeGazeModel,
};
use gazedesk_core::types::{
    CalibrationPhase, LandmarkFrame, Observation, QualityIssue, RectI32, LANDMARK_FLOATS,
};

fn set_lm(lm: &mut [f32], idx: usize, x: f32, y: f32, z: f32) {
    lm[idx * 3] = x;
    lm[idx * 3 + 1] = y;
    lm[idx * 3 + 2] = z;
}

#[allow(clippy::too_many_arguments)]
fn make_synthetic_frame(
    t: f64,
    iris_dx: f32,
    iris_dy: f32,
    yaw_deg: f32,
    pitch_deg: f32,
    roll_deg: f32,
    ear_l_ratio: f32,
    ear_r_ratio: f32,
    with_transform: bool,
) -> LandmarkFrame {
    let mut lm = vec![0.0f32; LANDMARK_FLOATS];

    let cx = 0.50f32 + yaw_deg * 0.001;
    let cy = 0.48f32 + pitch_deg * 0.001;
    let roll = roll_deg.to_radians();
    let (sr, cr) = roll.sin_cos();

    let rot2d = |x: f32, y: f32| -> (f32, f32) { (cx + x * cr - y * sr, cy + x * sr + y * cr) };

    // Left eye corners: width = 0.06, center = (-0.07, 0.0); EAR = 0.30 * ear_l_ratio
    let l_outer = (-0.10f32, 0.0f32);
    let l_inner = (-0.04f32, 0.0f32);
    let l_h = 0.009f32 * ear_l_ratio;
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

    let l_iris_local = (-0.07 + iris_dx * 0.06, iris_dy * 0.06);
    for idx in LEFT_IRIS_RING {
        let (rx, ry) = rot2d(l_iris_local.0, l_iris_local.1);
        set_lm(&mut lm, idx, rx, ry, 0.0);
    }
    let (lix, liy) = rot2d(l_iris_local.0, l_iris_local.1);
    set_lm(&mut lm, LEFT_IRIS_CENTER, lix, liy, 0.0);

    // Right eye corners: width = 0.06, center = (+0.07, 0.0); EAR = 0.30 * ear_r_ratio
    let r_inner = (0.04f32, 0.0f32);
    let r_outer = (0.10f32, 0.0f32);
    let r_h = 0.009f32 * ear_r_ratio;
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

    let r_iris_local = (0.07 + iris_dx * 0.06, iris_dy * 0.06);
    for idx in RIGHT_IRIS_RING {
        let (rx, ry) = rot2d(r_iris_local.0, r_iris_local.1);
        set_lm(&mut lm, idx, rx, ry, 0.0);
    }
    let (rix, riy) = rot2d(r_iris_local.0, r_iris_local.1);
    set_lm(&mut lm, RIGHT_IRIS_CENTER, rix, riy, 0.0);

    // 3D pose landmarks projected cleanly for PnP test.
    let (sy, cy_r) = yaw_deg.to_radians().sin_cos();
    let (sp, cp) = pitch_deg.to_radians().sin_cos();
    let generic = [
        [0.0f32, 0.0, 0.045],
        [0.0, -0.070, 0.010],
        [-0.048, 0.036, 0.0],
        [0.048, 0.036, 0.0],
        [-0.030, -0.036, 0.015],
        [0.030, -0.036, 0.015],
    ];
    let tz = 0.50f32;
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

        let u = 0.5 + x3 / (tz - z3);
        let v = 0.5 - y3 / (tz - z3);
        set_lm(&mut lm, idx, u, v, z3);
    }

    // Re-apply eye corners after POSE_INDICES so eye-axis iris offsets remain exact.
    if with_transform {
        let (lox, loy) = rot2d(l_outer.0, l_outer.1);
        let (lix0, liy0) = rot2d(l_inner.0, l_inner.1);
        let (rix0, riy0) = rot2d(r_inner.0, r_inner.1);
        let (rox, roy) = rot2d(r_outer.0, r_outer.1);
        set_lm(&mut lm, LEFT_EYE_OUTER, lox, loy, 0.0);
        set_lm(&mut lm, LEFT_EYE_INNER, lix0, liy0, 0.0);
        set_lm(&mut lm, RIGHT_EYE_INNER, rix0, riy0, 0.0);
        set_lm(&mut lm, RIGHT_EYE_OUTER, rox, roy, 0.0);
    }

    let transform = if with_transform {
        // Column-major R = R_y * R_x * R_z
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
            r00, r10, r20, 0.0, r01, r11, r21, 0.0, r02, r12, r22, 0.0, 0.0, 0.0, 0.0, 1.0,
        ])
    } else {
        None
    };

    LandmarkFrame {
        t_recv: t,
        capture_lag_ms: 8.0,
        face_found: true,
        landmarks: lm,
        transform,
    }
}

fn make_obs_for_screen_target(
    t: f64,
    tx: f64,
    ty: f64,
    bounds: RectI32,
    noise: f32,
) -> Observation {
    let nx = ((tx - f64::from(bounds.x)) / f64::from(bounds.width) - 0.5) as f32;
    let ny = ((ty - f64::from(bounds.y)) / f64::from(bounds.height) - 0.5) as f32;
    let ix = nx * 0.28 + noise;
    let iy = ny * 0.22 - noise * 0.5;
    Observation {
        t,
        face_found: true,
        head_pose: Some([nx * 6.0, ny * 4.0, 0.0]),
        face_center: Some([0.5 + nx * 0.02, 0.5 + ny * 0.02]),
        face_scale: Some(0.18),
        ear: [Some(0.30), Some(0.30)],
        iris_offset: [Some([ix, iy]), Some([ix, iy])],
        quality: 0.95,
    }
}

#[test]
fn features_extract_pose_iris_rotation_and_invalid_eye_fallback() {
    let ext = FeatureExtractor::new();
    // 1. Matrix decomposition + rotated eye axis iris offset
    let frame = make_synthetic_frame(1.0, 0.12, -0.05, 12.0, -7.0, 15.0, 1.0, 1.0, true);
    let obs = ext.extract(&frame, Some([0.30, 0.30]));
    assert!(obs.face_found);
    let pose = obs.head_pose.expect("head pose");
    assert!((pose[0] - 12.0).abs() < 0.2, "yaw={}", pose[0]);
    assert!((pose[1] + 7.0).abs() < 0.2, "pitch={}", pose[1]);
    assert!((pose[2] - 15.0).abs() < 0.2, "roll={}", pose[2]);

    let l_iris = obs.iris_offset[0].expect("left iris");
    assert!((l_iris[0] - 0.12).abs() < 0.01, "l_iris_x={}", l_iris[0]);
    assert!((l_iris[1] + 0.05).abs() < 0.01, "l_iris_y={}", l_iris[1]);

    // 2. PnP fallback without transform matrix
    let pnp_frame = make_synthetic_frame(1.1, 0.0, 0.0, 14.0, -8.0, 5.0, 1.0, 1.0, false);
    let pnp_obs = ext.extract(&pnp_frame, None);
    let pnp_pose = pnp_obs.head_pose.expect("pnp pose");
    assert!((pnp_pose[0] - 14.0).abs() < 2.5, "pnp yaw={}", pnp_pose[0]);
    assert!((pnp_pose[1] + 8.0).abs() < 2.5, "pnp pitch={}", pnp_pose[1]);

    // 3. Invalid-eye fallback (left EAR < 0.7 * baseline)
    let wink_frame = make_synthetic_frame(1.2, 0.10, 0.04, 0.0, 0.0, 0.0, 0.45, 1.0, true);
    let wink_obs = ext.extract(&wink_frame, Some([0.30, 0.30]));
    assert!(wink_obs.iris_offset[0].is_none());
    assert!(wink_obs.iris_offset[1].is_some());
    let vec15 = feature_vector_15(&wink_obs).expect("feature vector 15");
    assert!((vec15[0] - vec15[2]).abs() < 1e-6);

    // 4. Quality diagnostics
    let bad_obs = Observation {
        t: 2.0,
        face_found: true,
        head_pose: Some([50.0, 0.0, 0.0]),
        face_center: Some([0.5, 0.5]),
        face_scale: Some(0.05),
        ear: [Some(0.02), Some(0.02)],
        iris_offset: [None, None],
        quality: 0.1,
    };
    let diag = diagnose_quality(&bad_obs);
    assert!(diag.issues.contains(&QualityIssue::Angle));
    assert!(diag.issues.contains(&QualityIssue::Distance));
    assert!(diag.issues.contains(&QualityIssue::EyesHidden));
}

#[test]
fn blink_detector_baseline_hysteresis_long_double_wink_and_latch() {
    let mut detector = BlinkDetector::new();
    let mut cfg = ClickConfig {
        double_blink: true,
        wink: true,
        ..ClickConfig::default()
    };

    let open_obs = |t: f64, ear_l: f32, ear_r: f32| Observation {
        t,
        face_found: true,
        head_pose: Some([0.0, 0.0, 0.0]),
        face_center: Some([0.5, 0.5]),
        face_scale: Some(0.18),
        ear: [Some(ear_l), Some(ear_r)],
        iris_offset: [Some([0.0, 0.0]), Some([0.0, 0.0])],
        quality: 0.95,
    };

    // Seed 10s rolling median baseline around 0.30 (with slight variation).
    for i in 0..30 {
        let t = i as f64 * 0.033;
        let out = detector.update(
            &open_obs(t, 0.30, 0.30),
            Some((400.0 + i as f64, 300.0)),
            &cfg,
        );
        assert!(!out.blinking);
        assert!(out.event.is_none());
    }
    let base = detector.ear_baseline().expect("baseline");
    assert!((base[0] - 0.30).abs() < 0.01);

    // Hysteresis: 0.65 * 0.30 = 0.195 stays Open (does not close until < 0.60 * 0.30 = 0.18).
    let hyst_open = detector.update(&open_obs(1.00, 0.195, 0.195), Some((500.0, 500.0)), &cfg);
    assert!(!hyst_open.blinking);

    // Feed gaze history before long blink onset at t = 1.200; latch target is t = 1.050 (x = 777).
    detector.update(&open_obs(1.050, 0.30, 0.30), Some((777.0, 222.0)), &cfg);
    detector.update(&open_obs(1.180, 0.30, 0.30), Some((888.0, 222.0)), &cfg);

    // Long blink (700 ms): closes at 1.200, stays closed at 0.68*0.30=0.204 (hysteresis < 0.75), reopens at 1.900.
    let closed_start = detector.update(&open_obs(1.200, 0.12, 0.12), Some((999.0, 222.0)), &cfg);
    assert!(closed_start.blinking);
    assert_eq!(closed_start.latched_gaze, Some((777.0, 222.0)));

    let mid_hyst = detector.update(&open_obs(1.550, 0.204, 0.204), Some((999.0, 222.0)), &cfg);
    assert!(
        mid_hyst.blinking,
        "0.68*baseline must remain closed by hysteresis"
    );

    let reopen_long = detector.update(&open_obs(1.900, 0.28, 0.28), Some((800.0, 222.0)), &cfg);
    let ev = reopen_long.event.expect("long blink event");
    assert_eq!(ev.kind, BlinkKind::Long);
    let lg = ev.latched_gaze.expect("latched gaze");
    assert!((lg.x - 777.0).abs() < 1e-6);
    assert!(
        reopen_long.blinking,
        "must hold blinking for 120ms after reopen"
    );

    // Still held at +100ms, released at +130ms
    let hold_100 = detector.update(&open_obs(2.000, 0.30, 0.30), Some((810.0, 222.0)), &cfg);
    assert!(hold_100.blinking);
    let hold_130 = detector.update(&open_obs(2.030, 0.30, 0.30), Some((810.0, 222.0)), &cfg);
    assert!(!hold_130.blinking);

    // Ignored > 1500 ms closure
    detector.update(&open_obs(3.000, 0.10, 0.10), Some((300.0, 300.0)), &cfg);
    let too_long = detector.update(&open_obs(4.650, 0.30, 0.30), Some((300.0, 300.0)), &cfg);
    assert!(too_long.event.is_none());
    detector.update(&open_obs(4.900, 0.30, 0.30), Some((300.0, 300.0)), &cfg);

    // Natural blink (< 300ms) with double_blink disabled emits nothing
    cfg.double_blink = false;
    detector.update(&open_obs(5.000, 0.10, 0.10), Some((300.0, 300.0)), &cfg);
    let natural = detector.update(&open_obs(5.180, 0.30, 0.30), Some((300.0, 300.0)), &cfg);
    assert!(natural.event.is_none());

    // Double blink: two 200ms blinks separated by 350ms gap (second finishes >450ms after first reopen,
    // testing that gap is measured to second onset, not second reopen!)
    cfg.double_blink = true;
    detector.update(&open_obs(6.000, 0.10, 0.10), Some((610.0, 410.0)), &cfg);
    assert!(detector
        .update(&open_obs(6.200, 0.30, 0.30), Some((610.0, 410.0)), &cfg)
        .event
        .is_none());
    detector.update(&open_obs(6.550, 0.10, 0.10), Some((615.0, 415.0)), &cfg);
    let dbl = detector.update(&open_obs(6.750, 0.30, 0.30), Some((615.0, 415.0)), &cfg);
    assert_eq!(dbl.event.expect("double blink").kind, BlinkKind::Double);

    // Wink left >= 400ms while right > 0.85 * baseline
    detector.update(&open_obs(8.000, 0.10, 0.28), Some((500.0, 500.0)), &cfg);
    detector.update(&open_obs(8.250, 0.10, 0.28), Some((500.0, 500.0)), &cfg);
    let wink = detector.update(&open_obs(8.450, 0.29, 0.29), Some((500.0, 500.0)), &cfg);
    assert_eq!(wink.event.expect("wink left").kind, BlinkKind::WinkLeft);
}

#[test]
fn filters_and_fixation_idt_behavior() {
    let mut euro = OneEuro::new(0.8, 0.01, 1.0);
    // Jittery stationary input around 500.0
    let mut out = 0.0;
    for i in 0..20 {
        let jitter = if i % 2 == 0 { 6.0 } else { -6.0 };
        out = euro.filter(500.0 + jitter, i as f64 * 0.016);
    }
    assert!((out - 500.0).abs() < 4.5, "smoothed out={out}");

    // Deadzone holds inside 8 px and moves outside
    let mut dz = DeadzoneFilter::new();
    let (x0, y0) = dz.filter(500.0, 500.0, 8.0);
    assert_eq!((x0, y0), (500.0, 500.0));
    let (x1, y1) = dz.filter(505.0, 504.0, 8.0);
    assert_eq!((x1, y1), (500.0, 500.0));
    let (x2, y2) = dz.filter(530.0, 500.0, 8.0);
    assert!(x2 > 505.0 && (y2 - 500.0).abs() < 1e-6);

    // Fixation detector: 150 ms min, 60 px dispersion
    let mut fix_det = FixationDetector::new();
    let fcfg = FixationConfig::default();
    assert!(fix_det.update(0.0, 100.0, 100.0, &fcfg).is_none());
    assert!(fix_det.update(0.100, 110.0, 110.0, &fcfg).is_none());
    let fix = fix_det
        .update(0.160, 112.0, 108.0, &fcfg)
        .expect("fixation after 160ms");
    assert!(fix.duration_s >= 0.150);
    // Saccade > 60 px dispersion breaks fixation
    assert!(fix_det.update(0.180, 260.0, 100.0, &fcfg).is_none());
}

#[test]
fn gaze_models_loocv_confidence_bounds_and_json_roundtrip() {
    let bounds = RectI32 {
        x: -1920,
        y: 0,
        width: 3840,
        height: 1080,
    };
    let pts = generate_calibration_pattern(13, bounds);
    let samples: Vec<CalibrationSample> = pts
        .iter()
        .map(|&(x, y)| {
            let obs = make_obs_for_screen_target(0.0, f64::from(x), f64::from(y), bounds, 0.0);
            CalibrationSample::unweighted(
                feature_vector_15(&obs).unwrap(),
                f64::from(x),
                f64::from(y),
            )
        })
        .collect();

    let ridge = RidgeGazeModel::fit(&samples, 0.1).expect("ridge fit");
    let inter = InteractionRidgeModel::fit(&samples, 0.1).expect("interaction fit");
    let kernel = KernelRidgeModel::fit(&samples, 0.08, 0.05).expect("kernel fit");
    let best = fit_best_model(&samples).expect("best model");

    // Verify all models predict accurately, serialize/deserialize, and respect bounds + confidence.
    for m in [
        Box::new(ridge) as Box<dyn GazeModel>,
        Box::new(inter),
        Box::new(kernel),
        best,
    ] {
        let test_obs = make_obs_for_screen_target(1.0, -400.0, 620.0, bounds, 0.0);
        let feat = feature_vector_15(&test_obs).unwrap();
        let (px, py, conf) = m.predict(&feat, bounds);
        assert!(
            (px + 400.0).abs() < 60.0 && (py - 620.0).abs() < 60.0,
            "{} pred=({px}, {py})",
            m.kind_name()
        );
        assert!(conf > 0.7, "{} conf={conf}", m.kind_name());

        // Far out-of-distribution features reduce Mahalanobis confidence & clamp to bounds
        let mut ood = feat;
        ood[4] = 3.5;
        ood[6] = 65.0;
        let (bx, by, ood_conf) = m.predict(&ood, bounds);
        assert!(bx >= f64::from(bounds.x) && bx <= f64::from(bounds.x + bounds.width));
        assert!(by >= f64::from(bounds.y) && by <= f64::from(bounds.y + bounds.height));
        assert!(ood_conf < 0.2, "{} ood_conf={ood_conf}", m.kind_name());

        // Quality multiplication
        let mut low_q = feat;
        low_q[14] = 0.25;
        let (_, _, q_conf) = m.predict(&low_q, bounds);
        assert!(q_conf <= 0.26);

        // JSON round-trip
        let json = m.to_json().expect("to_json");
        let restored = model_from_json(&json).expect("model_from_json");
        assert_eq!(restored.kind_name(), m.kind_name());
        let (rx, ry, rconf) = restored.predict(&feat, bounds);
        assert!((rx - px).abs() < 1e-6);
        assert!((ry - py).abs() < 1e-6);
        assert!((rconf - conf).abs() < 1e-6);
    }
}

#[test]
fn calibration_patterns_mad_rejection_validation_and_quick_correction() {
    let rect = RectI32 {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    assert_eq!(generate_calibration_pattern(4, rect).len(), 4);
    let p9 = generate_calibration_pattern(9, rect);
    assert_eq!(p9.len(), 9);
    assert_eq!(p9[0], (154, 86)); // 8% inset of 1920x1080
    assert_eq!(generate_calibration_pattern(13, rect).len(), 13);

    // 2.5 MAD outlier rejection
    let mut frames = vec![[0.10; 15]; 18];
    frames[3][0] = 0.90;
    frames[3][4] = 0.90;
    let med = reject_mad_outliers_and_median(&frames);
    assert!((med[0] - 0.10).abs() < 1e-6);

    // Deterministic 5-pt seeded validation
    let v1 = generate_validation_points(rect);
    let v2 = generate_validation_points(rect);
    assert_eq!(v1, v2);
    assert_eq!(v1.len(), 5);

    // Full calibration run (Single-pass EyesOnly mode fits comfortably under 25s)
    let cfg = CalibrationConfig {
        mode: CalibrationMethod::EyesOnly,
        ..Default::default()
    };
    let mut cal = CalibrationManager::new();
    let start_ev = cal.start(&cfg, rect, 0.0);
    assert_eq!(start_ev.phase, CalibrationPhase::Reminder);
    assert!(cal.is_active());

    let mut t = 0.0;
    let mut completed = None;
    let mut active_target = (start_ev.x, start_ev.y);
    while t < 40.0 && completed.is_none() {
        t += 0.033;
        let obs = make_obs_for_screen_target(
            t,
            f64::from(active_target.0),
            f64::from(active_target.1),
            rect,
            0.0,
        );
        let out = cal.step(t, Some(&obs), &cfg);
        if let Some(ev) = out.point_event {
            if ev.phase != CalibrationPhase::Complete {
                active_target = (ev.x, ev.y);
            }
        }
        if let Some(res) = out.completed {
            completed = Some(res);
        }
    }

    let res = completed.expect("calibration should complete");
    assert!(res.passed, "expected pass, got: {res:?}");
    assert_eq!(res.rating, "good");
    assert!(res.median_error_px < 60.0);
    assert_eq!(res.regions.len(), 5);
    assert!(!cal.is_active());
    assert!(cal.fitted_model().is_some());
    assert!(cal.fitted_model_json().is_some());

    // Quick 1-pt bias correction on shifted model
    let mut shifted = cal.take_fitted_model().unwrap();
    shifted.apply_bias_offset(120.0, -80.0);
    let qc_ev = cal.start_quick_correction(rect, t + 1.0);
    assert_eq!(qc_ev.total, 1);
    let mut qc_res = None;
    let mut t_qc = t + 1.0;
    while t_qc < t + 10.0 && qc_res.is_none() {
        t_qc += 0.033;
        let obs =
            make_obs_for_screen_target(t_qc, f64::from(qc_ev.x), f64::from(qc_ev.y), rect, 0.0);
        let out = cal.step_with_model(t_qc, Some(&obs), &cfg, Some(shifted.as_ref()));
        qc_res = out.completed;
    }
    let qc = qc_res.expect("quick correction result");
    assert!(qc.passed);
    assert!(qc.median_error_px < 5.0);

    // Repeat & fail when < 15 valid frames arrive per point
    let mut cal_fail = CalibrationManager::new();
    cal_fail.start(&cfg, rect, 0.0);
    let mut fail_res = None;
    let mut tf = 0.0;
    while tf < 20.0 && fail_res.is_none() {
        tf += 0.15; // Too sparse for >= 15 frames in 900ms!
        let obs = make_obs_for_screen_target(tf, 960.0, 540.0, rect, 0.0);
        fail_res = cal_fail.step(tf, Some(&obs), &cfg).completed;
    }
    assert!(!fail_res.expect("must finish failing").passed);
}

#[test]
fn adaptation_buffer_refit_guard_and_drift_detection() {
    let bounds = RectI32 {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let pts = generate_calibration_pattern(9, bounds);
    let cal_samples: Vec<CalibrationSample> = pts
        .iter()
        .map(|&(x, y)| {
            let obs = make_obs_for_screen_target(0.0, f64::from(x), f64::from(y), bounds, 0.0);
            CalibrationSample::unweighted(
                feature_vector_15(&obs).unwrap(),
                f64::from(x),
                f64::from(y),
            )
        })
        .collect();

    let mut base_model = fit_best_model(&cal_samples).expect("fit base model");
    let mut adapt = AdaptationManager::new();
    adapt.set_calibration_samples(cal_samples, 0.0);

    // Eligibility checks
    let ok_feat =
        feature_vector_15(&make_obs_for_screen_target(1.0, 500.0, 400.0, bounds, 0.0)).unwrap();
    assert!(!adapt.record_if_eligible(
        AdaptationSample {
            t: 1.0,
            features: ok_feat,
            target_x: 500.0,
            target_y: 400.0
        },
        0.55,
        10_000,
        true
    ));
    assert!(!adapt.record_if_eligible(
        AdaptationSample {
            t: 1.0,
            features: ok_feat,
            target_x: 500.0,
            target_y: 400.0
        },
        0.85,
        50_000,
        true
    ));
    assert!(!adapt.record_if_eligible(
        AdaptationSample {
            t: 1.0,
            features: ok_feat,
            target_x: 500.0,
            target_y: 400.0
        },
        0.85,
        10_000,
        false
    ));

    // Bounded 200-sample FIFO cap
    for i in 0..220 {
        let tx = 200.0 + ((i % 7) as f64) * 240.0;
        let ty = 150.0 + (((i / 7) % 5) as f64) * 180.0;
        let obs = make_obs_for_screen_target(10.0 + i as f64 * 0.1, tx, ty, bounds, 0.0);
        let feat = feature_vector_15(&obs).unwrap();
        assert!(adapt.record_if_eligible(
            AdaptationSample {
                t: 10.0 + i as f64 * 0.1,
                features: feat,
                target_x: tx,
                target_y: ty,
            },
            0.9,
            8_000,
            true
        ));
    }
    assert_eq!(adapt.sample_count(), 200);

    // Guarded interval: < 60 s must not attempt refit
    let too_soon = adapt.try_refit(45.0, base_model.as_ref(), bounds);
    assert!(!too_soon.attempted);

    // Degraded current model + clean adaptation samples -> refit accepted at t = 70s
    base_model.apply_bias_offset(95.0, -75.0);
    let outcome = adapt.try_refit(70.0, base_model.as_ref(), bounds);
    assert!(outcome.attempted);
    assert!(outcome.accepted);
    let new_model = outcome.model.expect("accepted model");

    // Now test >10% error degradation rejection with corrupted samples
    let mut adapt_bad = AdaptationManager::new();
    let clean_model = fit_best_model(
        &pts.iter()
            .map(|&(x, y)| {
                let obs = make_obs_for_screen_target(0.0, f64::from(x), f64::from(y), bounds, 0.0);
                CalibrationSample::unweighted(
                    feature_vector_15(&obs).unwrap(),
                    f64::from(x),
                    f64::from(y),
                )
            })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    for i in 0..20 {
        let tx = 300.0 + (i % 5) as f64 * 300.0;
        let ty = 250.0 + (i / 5) as f64 * 200.0;
        let obs = make_obs_for_screen_target(70.0 + i as f64, tx, ty, bounds, 0.0);
        let feat = feature_vector_15(&obs).unwrap();
        // Corrupt every 4th sample (held-out) vs training targets differently?
        // Actually corrupt training targets relative to held-out OR make training targets wild so candidate degrades on held-out:
        let bad_target_x = if i % 4 == 3 { tx } else { 1920.0 - tx };
        let bad_target_y = if i % 4 == 3 { ty } else { 1080.0 - ty };
        adapt_bad.record_confirmed_click(AdaptationSample {
            t: 70.0 + i as f64,
            features: feat,
            target_x: bad_target_x,
            target_y: bad_target_y,
        });
    }
    let rejected = adapt_bad.try_refit(140.0, clean_model.as_ref(), bounds);
    assert!(rejected.attempted);
    assert!(
        !rejected.accepted,
        "bad refit must be rejected: {:?}",
        (rejected.baseline_error_px, rejected.candidate_error_px)
    );

    // Drift detection checks (12% center, 15% scale, 8 deg pose)
    let _ = new_model;
    let normal_obs = Observation {
        t: 150.0,
        face_found: true,
        head_pose: Some([0.0, 0.0, 0.0]),
        face_center: Some([0.50, 0.50]),
        face_scale: Some(0.18),
        ear: [Some(0.30), Some(0.30)],
        iris_offset: [Some([0.0, 0.0]), Some([0.0, 0.0])],
        quality: 0.9,
    };
    assert!(!adapt.check_drift(&normal_obs));

    let mut center_drift = normal_obs.clone();
    center_drift.face_center = Some([0.65, 0.50]);
    assert!(adapt.check_drift(&center_drift));

    let mut scale_drift = normal_obs.clone();
    scale_drift.face_scale = Some(0.22); // +22% > 15%
    assert!(adapt.check_drift(&scale_drift));

    let mut pose_drift = normal_obs.clone();
    pose_drift.head_pose = Some([10.5, 0.0, 0.0]); // > 8 deg
    assert!(adapt.check_drift(&pose_drift));

    assert!(!adapt.check_drift(&normal_obs));
}
