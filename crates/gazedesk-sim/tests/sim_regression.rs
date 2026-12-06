use std::path::PathBuf;

use gazedesk_core::config::{CalibrationMethod, Config};
use gazedesk_core::features::{feature_vector_15, FeatureExtractor};
use gazedesk_core::types::{Action, RectI32, FRAME_WIRE_LEN, LANDMARK_FLOATS};
use gazedesk_sim::generator::{
    empty_face_frame, synthesize_landmark_frame, FramePoseParams, SyntheticGenerator,
};
use gazedesk_sim::recorder::{
    decode_wire_sequence, encode_wire_sequence, RecordedSession, SessionMetadata,
};
use gazedesk_sim::runner::{
    build_blink_and_drift_session, build_calibration_and_snap_session, default_desktop_targets,
    evaluate_blink_benchmark, evaluate_drift_and_adaptation, evaluate_snapping_benchmark,
    run_recorded_session, run_scripted_2switch_and_typing,
};

const WORDS_TXT: &str = include_str!("../../../src/assets/words.txt");

fn replay_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("replay")
        .join("data")
}

#[test]
fn generator_features_and_recorder_round_trip() {
    let bounds = RectI32 {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let mut gen = SyntheticGenerator::new(1234, bounds);
    let f1 = gen.frame_for_gaze(0.0, 960.0, 540.0, 1.0, 1.0);
    let f2 = empty_face_frame(0.033);
    let f3 = synthesize_landmark_frame(FramePoseParams {
        t_recv: 0.066,
        iris_dx: 0.08,
        iris_dy: -0.04,
        yaw_deg: 10.0,
        pitch_deg: -6.0,
        roll_deg: 4.0,
        include_transform: false, // Exercise PnP pose fallback
        ..FramePoseParams::default()
    });

    assert_eq!(f1.landmarks.len(), LANDMARK_FLOATS);
    assert!(f2.landmarks.is_empty());

    let ext = FeatureExtractor::new();
    let obs1 = ext.extract(&f1, Some([0.30, 0.30]));
    assert!(obs1.face_found && obs1.quality > 0.7);
    let obs3 = ext.extract(&f3, Some([0.30, 0.30]));
    let pnp_pose = obs3.head_pose.expect("pnp pose fallback");
    assert!((pnp_pose[0] - 10.0).abs() < 3.0, "yaw={}", pnp_pose[0]);
    assert!((pnp_pose[1] + 6.0).abs() < 3.0, "pitch={}", pnp_pose[1]);

    // Validated JSON round-trip
    let session = RecordedSession::new(
        SessionMetadata {
            name: "roundtrip_check".to_owned(),
            fps: 30.0,
            ..SessionMetadata::default()
        },
        default_desktop_targets(),
        Vec::new(),
        vec![f1.clone(), f2.clone(), f3.clone()],
    );
    let json = session.to_json().expect("serialize session");
    let decoded = RecordedSession::from_json(&json).expect("deserialize and validate session");
    assert_eq!(decoded, session);

    // 5808-byte binary wire sequence round-trip
    let frames = vec![f1, f2, f3];
    let wire = encode_wire_sequence(&frames).expect("encode wire sequence");
    assert_eq!(wire.len(), frames.len() * FRAME_WIRE_LEN);
    let ts: Vec<f64> = frames.iter().map(|f| f.t_recv).collect();
    let wire_decoded = decode_wire_sequence(&wire, Some(&ts), 30.0).expect("decode wire sequence");
    assert_eq!(wire_decoded, frames);
}

#[test]
fn snapping_accuracy_meets_85_percent_gate() {
    let metrics = evaluate_snapping_benchmark(2026);
    println!(
        "snapping_benchmark: {}/{} ({:.1}%), median_gaze_error={:.1} px",
        metrics.correct_selections,
        metrics.total_targets,
        metrics.accuracy * 100.0,
        metrics.median_gaze_error_px
    );
    assert!(
        metrics.accuracy >= 0.85,
        "snapping accuracy {:.1}% ({}/{}) must be >= 85% (median gaze error {:.1} px)",
        metrics.accuracy * 100.0,
        metrics.correct_selections,
        metrics.total_targets,
        metrics.median_gaze_error_px
    );
}

#[test]
fn blink_precision_and_recall_meet_gate() {
    let metrics = evaluate_blink_benchmark(777);
    println!(
        "blink_benchmark: long_recall={}/{} ({:.1}%), natural_fp={}/{} ({:.2}%), double={}, wink={}",
        metrics.detected_long,
        metrics.expected_long,
        metrics.long_recall * 100.0,
        metrics.natural_false_positives,
        metrics.total_natural,
        metrics.natural_false_positive_rate * 100.0,
        metrics.double_detected,
        metrics.wink_detected
    );
    assert!(
        metrics.long_recall >= 0.95,
        "long blink recall {:.1}% ({}/{}) must be >= 95%",
        metrics.long_recall * 100.0,
        metrics.detected_long,
        metrics.expected_long
    );
    assert!(
        metrics.natural_false_positive_rate < 0.02,
        "natural blink false positive rate {:.2}% ({}/{}) must be < 2%",
        metrics.natural_false_positive_rate * 100.0,
        metrics.natural_false_positives,
        metrics.total_natural
    );
    assert!(
        metrics.resting_ignored_ok,
        "resting closures >1500ms must be ignored"
    );
    assert!(
        metrics.double_detected >= 1,
        "expected double blink detection"
    );
    assert!(
        metrics.wink_detected >= 2,
        "expected left & right wink detection"
    );
}

#[test]
fn drift_detection_online_adaptation_and_bad_refit_rejection() {
    let metrics = evaluate_drift_and_adaptation(999);
    println!(
        "drift_adapt_benchmark: drift_hint={}, samples={}, pre_err={:.1} px, post_err={:.1} px, bad_refit_rejected={} (base={:?}, cand={:?})",
        metrics.drift_hint_triggered,
        metrics.adaptation_samples_recorded,
        metrics.pre_adapt_error_px,
        metrics.post_adapt_error_px,
        metrics.bad_refit_rejected,
        metrics.bad_refit_baseline_err,
        metrics.bad_refit_candidate_err
    );
    assert!(
        metrics.drift_hint_triggered,
        "expected drift_hint to trigger under >8 deg pose / center / scale shift"
    );
    assert!(
        metrics.adaptation_samples_recorded >= 8,
        "expected >= 8 eligible adaptation samples recorded, got {}",
        metrics.adaptation_samples_recorded
    );
    assert!(
        metrics.post_adapt_error_px < metrics.pre_adapt_error_px,
        "expected online adaptation to reduce error (pre={:.1} px, post={:.1} px)",
        metrics.pre_adapt_error_px,
        metrics.post_adapt_error_px
    );
    assert!(
        metrics.bad_refit_attempted && metrics.bad_refit_rejected,
        "bad refit (>10% error degradation) must be attempted and rejected (baseline={:?}, candidate={:?})",
        metrics.bad_refit_baseline_err,
        metrics.bad_refit_candidate_err
    );
}

#[test]
fn scripted_2switch_and_typing_session() {
    let report = run_scripted_2switch_and_typing(WORDS_TXT, 555);
    assert!(
        report.latched_click_hit_target,
        "100 ms pre-press gaze latch must place click on pre-saccade target"
    );
    assert!(
        report.drag_started,
        "Switch A press must initiate drag/hold"
    );
    assert!(
        report.snap_cleared_during_drag,
        "snap must remain cleared mid-drag"
    );
    assert!(report.drag_ended, "Switch A release must emit MouseUp");
    assert!(
        report.chord_paused_and_released_all,
        "2 s AB chord must emit ReleaseAll and pause engine"
    );
    assert!(
        report.th_suggestions.iter().any(|w| w == "the"),
        "expected 'the' in suggestions for 'th': {:?}",
        report.th_suggestions
    );
    assert_eq!(
        report.after_thank_suggestions.first().map(String::as_str),
        Some("you"),
        "expected bigram suggestion 'you' after 'thank': {:?}",
        report.after_thank_suggestions
    );
    assert!(
        report.typed_actions.contains(&Action::Key {
            combo: "text:thank ".to_owned()
        }),
        "expected committed suggestion text action: {:?}",
        report.typed_actions
    );
}

#[test]
fn replay_sample_sessions_from_tests_replay_data() {
    let dir = replay_data_dir();
    let cal_path = dir.join("calibration_and_snap_session.json");
    let blink_path = dir.join("blink_and_drift_session.json");

    let cal_session = RecordedSession::load_json(&cal_path)
        .expect("load calibration_and_snap_session.json from tests/replay/data");
    assert!(cal_session.metadata.landmarks_only);
    let expected_cal = build_calibration_and_snap_session();
    assert_eq!(cal_session.metadata, expected_cal.metadata);
    assert_eq!(cal_session.targets, expected_cal.targets);
    assert_eq!(cal_session.switch_events, expected_cal.switch_events);
    assert_eq!(cal_session.frames.len(), expected_cal.frames.len());

    let mut cal_cfg = Config::default();
    cal_cfg.calibration.mode = CalibrationMethod::EyesOnly;
    cal_cfg.click.mode = "dwell+switch".to_owned();
    cal_cfg.click.dwell_ms = 500;
    cal_cfg.click.cooldown_ms = 250;
    let cal_report = run_recorded_session(&cal_session, cal_cfg, None);
    let cal_res = cal_report
        .calibration_result
        .expect("replayed calibration session must emit CalibrationResult");
    assert!(cal_res.passed, "replayed calibration failed: {cal_res:?}");
    assert!(
        cal_report.snap_frames > 0,
        "replayed session must snap onto desktop targets"
    );
    assert!(
        cal_report.click_count >= 2,
        "replayed session must produce dwell/switch clicks, got {}",
        cal_report.click_count
    );

    let blink_session = RecordedSession::load_json(&blink_path)
        .expect("load blink_and_drift_session.json from tests/replay/data");
    assert!(blink_session.metadata.landmarks_only);
    let expected_blink = build_blink_and_drift_session();
    assert_eq!(blink_session.metadata, expected_blink.metadata);
    assert_eq!(blink_session.targets, expected_blink.targets);
    assert_eq!(blink_session.switch_events, expected_blink.switch_events);
    assert_eq!(blink_session.frames.len(), expected_blink.frames.len());

    let mut blink_cfg = Config::default();
    blink_cfg.calibration.mode = CalibrationMethod::EyesOnly;
    blink_cfg.click.mode = "blink".to_owned();
    blink_cfg.click.long_blink_ms = 600;
    let blink_report = run_recorded_session(&blink_session, blink_cfg, None);
    assert!(
        blink_report
            .calibration_result
            .as_ref()
            .is_some_and(|r| r.passed),
        "blink/drift session calibration must pass"
    );
    assert_eq!(
        blink_report.click_count, 2,
        "expected exactly 2 clicks from 2 long blinks (2 natural + 1 resting ignored), got {}",
        blink_report.click_count
    );
    assert!(
        blink_report.drift_hint_frames > 0,
        "expected drift_hint to trigger during drifted portion of replay"
    );
}

#[test]
#[ignore = "run manually to regenerate tests/replay/data/*.json"]
fn generate_replay_data_files() {
    let dir = replay_data_dir();
    build_calibration_and_snap_session()
        .save_json(&dir.join("calibration_and_snap_session.json"))
        .expect("save calibration_and_snap_session.json");
    build_blink_and_drift_session()
        .save_json(&dir.join("blink_and_drift_session.json"))
        .expect("save blink_and_drift_session.json");
}

#[test]
fn two_pass_head_and_eye_fusion_tracks_eyes_head_and_combined_gaze() {
    use gazedesk_core::calibration::CalibrationManager;
    use gazedesk_core::config::CalibrationConfig;
    use gazedesk_core::types::{CalibrationPhase, Observation};

    let rect = RectI32 {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let cfg = CalibrationConfig::default();
    assert_eq!(cfg.mode, CalibrationMethod::HeadAndEye);

    // Physical additive ground truth: total gaze = center + k_eye * iris + k_head * (yaw, pitch).
    let synth_obs = |t: f64, eye_frac: (f32, f32), head_frac: (f32, f32)| -> Observation {
        let iris_x = eye_frac.0 * 0.24;
        let iris_y = eye_frac.1 * 0.18;
        let yaw = head_frac.0 * 14.0;
        let pitch = head_frac.1 * 10.0;
        Observation {
            t,
            face_found: true,
            head_pose: Some([yaw, pitch, 0.0]),
            face_center: Some([0.50 + head_frac.0 * 0.03, 0.50 + head_frac.1 * 0.03]),
            face_scale: Some(0.18),
            ear: [Some(0.30), Some(0.30)],
            iris_offset: [Some([iris_x, iris_y]), Some([iris_x, iris_y])],
            quality: 0.95,
        }
    };

    let mut cal = CalibrationManager::new();
    let mut ev = cal.start(&cfg, rect, 0.0);
    let mut t = 0.0;
    let mut saw_eyes_stage = false;
    let mut saw_head_stage = false;
    let mut result = None;

    while t < 45.0 && result.is_none() {
        t += 0.033;
        let nx = ((f64::from(ev.x) / f64::from(rect.width)) - 0.5) as f32;
        let ny = ((f64::from(ev.y) / f64::from(rect.height)) - 0.5) as f32;
        let stage = ev.stage.as_deref().unwrap_or("");
        let (eye_f, head_f) = match stage {
            "eyes_only" => {
                saw_eyes_stage = true;
                ((nx, ny), (0.0, 0.0))
            }
            "head_only" => {
                saw_head_stage = true;
                ((0.0, 0.0), (nx, ny))
            }
            _ => ((nx * 0.55, ny * 0.55), (nx * 0.45, ny * 0.45)),
        };
        let obs = synth_obs(t, eye_f, head_f);
        let out = cal.step(t, Some(&obs), &cfg);
        if let Some(next_ev) = out.point_event {
            if next_ev.phase != CalibrationPhase::Complete {
                ev = next_ev;
            }
        }
        if let Some(res) = out.completed {
            result = Some(res);
        }
    }

    assert!(saw_eyes_stage, "Pass 1 (eyes_only) must run");
    assert!(saw_head_stage, "Pass 2 (head_only) must run");
    let cal_res = result.expect("Two-Pass calibration must complete");
    assert!(cal_res.passed, "expected Two-Pass pass, got {cal_res:?}");

    let model = cal.take_fitted_model().expect("fitted model");
    // Verify generalization across eye-only, head-only, and combined corner targets
    let test_cases = [
        ((0.40f32, -0.35f32), (0.0f32, 0.0f32)), // Pure eyes
        ((0.0, 0.0), (-0.38, 0.36)),             // Pure head
        ((0.22, 0.20), (0.18, 0.16)),            // Combined head + eye
    ];
    for (eye_f, head_f) in test_cases {
        let expected_x = 960.0 + f64::from(eye_f.0 + head_f.0) * 1920.0;
        let expected_y = 540.0 + f64::from(eye_f.1 + head_f.1) * 1080.0;
        let vec15 = feature_vector_15(&synth_obs(100.0, eye_f, head_f)).unwrap();
        let (px, py, conf) = model.predict(&vec15, rect);
        let err = (px - expected_x).hypot(py - expected_y);
        assert!(
            conf > 0.5,
            "confidence too low ({conf}) for valid combined gaze"
        );
        assert!(
            err < 45.0,
            "expected < 45 px error on {eye_f:?}+{head_f:?}, got {err:.1} px"
        );
    }
}
