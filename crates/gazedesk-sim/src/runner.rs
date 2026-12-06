use gazedesk_core::adapt::{AdaptationManager, AdaptationSample};
use gazedesk_core::blink::BlinkDetector;
use gazedesk_core::calibration::generate_calibration_pattern;
use gazedesk_core::config::{CalibrationMethod, ClickConfig, Config};
use gazedesk_core::engine::InteractionEngine;
use gazedesk_core::features::{feature_vector_15, FeatureExtractor};
use gazedesk_core::model::{fit_best_model, CalibrationSample, GazeModel};
use gazedesk_core::snap::SnapScorer;
use gazedesk_core::testkit::{
    FakeClock, FakeElementProvider, FakeInjector, FakeScreenInfo, FakeSwitchSource,
};
use gazedesk_core::types::{
    Action, CalibrationPhase, CalibrationResult, ClickTarget, EngineState, KeyboardKeyPayload,
    LandmarkFrame, MonitorInfo, MouseButton, RectI32, SelectorChoice, SwitchEvent, SwitchId,
    SystemAlert, TargetControlType,
};

use crate::generator::{
    ear_ratios_at, BlinkEventSpec, DriftSpec, GazeSegment, NoiseConfig, SyntheticBlinkKind,
    SyntheticGenerator,
};
use crate::recorder::{RecordedSession, SessionMetadata};

#[derive(Debug, Clone)]
pub struct SessionRunReport {
    pub frames_processed: usize,
    pub switch_events_injected: usize,
    pub calibration_result: Option<CalibrationResult>,
    pub actions: Vec<Action>,
    pub alerts: Vec<SystemAlert>,
    pub final_state: EngineState,
    pub click_count: usize,
    pub snap_frames: usize,
    pub drift_hint_frames: usize,
}

#[derive(Debug, Clone)]
pub struct SnappingMetrics {
    pub total_targets: usize,
    pub correct_selections: usize,
    pub accuracy: f64,
    pub median_gaze_error_px: f64,
}

#[derive(Debug, Clone)]
pub struct BlinkMetrics {
    pub expected_long: usize,
    pub detected_long: usize,
    pub long_recall: f64,
    pub total_natural: usize,
    pub natural_false_positives: usize,
    pub natural_false_positive_rate: f64,
    pub resting_ignored_ok: bool,
    pub double_detected: usize,
    pub wink_detected: usize,
}

#[derive(Debug, Clone)]
pub struct DriftAdaptMetrics {
    pub drift_hint_triggered: bool,
    pub pre_adapt_error_px: f64,
    pub post_adapt_error_px: f64,
    pub adaptation_samples_recorded: usize,
    pub bad_refit_attempted: bool,
    pub bad_refit_rejected: bool,
    pub bad_refit_baseline_err: Option<f64>,
    pub bad_refit_candidate_err: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct SwitchTypingReport {
    pub latched_click_hit_target: bool,
    pub drag_started: bool,
    pub snap_cleared_during_drag: bool,
    pub drag_ended: bool,
    pub chord_paused_and_released_all: bool,
    pub typed_actions: Vec<Action>,
    pub th_suggestions: Vec<String>,
    pub after_thank_suggestions: Vec<String>,
}

pub fn run_frames(frames: &[LandmarkFrame]) -> usize {
    let clock = FakeClock::new(0.0);
    let mut engine = InteractionEngine::new(Config::default());
    let mut switches = FakeSwitchSource::new();
    let mut elements = FakeElementProvider::default();
    let screens = FakeScreenInfo::default();
    let mut injector = FakeInjector::new();

    for frame in frames {
        clock.set(frame.t_recv);
        let _ = engine.tick(
            frame.t_recv,
            Some(frame),
            &mut switches,
            &mut elements,
            &screens,
            &mut injector,
        );
    }
    frames.len()
}

pub fn screen_info_for_rect(rect: RectI32) -> FakeScreenInfo {
    let primary = MonitorInfo {
        id: "SIM1".to_owned(),
        name: "Simulated Monitor".to_owned(),
        rect,
        scale_factor: 1.0,
        is_primary: true,
    };
    FakeScreenInfo {
        desktop: rect,
        monitor_list: vec![primary],
    }
}

pub fn calibrate_engine(
    engine: &mut InteractionEngine,
    gen: &mut SyntheticGenerator,
    screens: &FakeScreenInfo,
    start_t: f64,
) -> (CalibrationResult, f64) {
    let rect = screens.desktop;
    let mut switches = FakeSwitchSource::new();
    let mut elements = FakeElementProvider::default();
    let mut injector = FakeInjector::new();

    let start_ev = engine.start_calibration(rect, start_t);
    let mut active_target = (f64::from(start_ev.x), f64::from(start_ev.y));
    let mut t = start_t;
    let dt = 1.0 / 30.0;
    let mut result: Option<CalibrationResult> = None;

    while t < start_t + 60.0 && result.is_none() {
        t += dt;
        let frame = gen.frame_for_gaze(t, active_target.0, active_target.1, 1.0, 1.0);
        let out = engine.tick(
            t,
            Some(&frame),
            &mut switches,
            &mut elements,
            screens,
            &mut injector,
        );
        if let Some(ev) = out.calibration_point {
            if !matches!(
                ev.phase,
                CalibrationPhase::Complete | CalibrationPhase::Cancelled
            ) {
                active_target = (f64::from(ev.x), f64::from(ev.y));
            }
        }
        if let Some(res) = out.calibration_result {
            result = Some(res);
        }
    }

    let res = result.expect("calibration should complete within timeout");
    (res, t)
}

#[must_use]
pub fn default_desktop_targets() -> Vec<ClickTarget> {
    let mut targets = Vec::new();
    // Large background container panel that SnapScorer should lose to interactive buttons.
    targets.push(ClickTarget {
        id: "bg_panel".to_owned(),
        name: "Desktop Panel".to_owned(),
        control_type: TargetControlType::Other,
        rect: RectI32 {
            x: 80,
            y: 80,
            width: 1760,
            height: 920,
        },
        is_risky: false,
    });

    let specs = [
        (
            "btn_file",
            "File",
            TargetControlType::MenuItem,
            120,
            110,
            90,
            44,
        ),
        (
            "btn_edit",
            "Edit",
            TargetControlType::MenuItem,
            250,
            110,
            90,
            44,
        ),
        (
            "btn_view",
            "View",
            TargetControlType::MenuItem,
            380,
            110,
            90,
            44,
        ),
        (
            "btn_back",
            "Back",
            TargetControlType::Button,
            140,
            260,
            100,
            52,
        ),
        (
            "btn_forward",
            "Forward",
            TargetControlType::Button,
            360,
            260,
            100,
            52,
        ),
        (
            "btn_refresh",
            "Refresh",
            TargetControlType::Button,
            580,
            260,
            110,
            52,
        ),
        (
            "link_docs",
            "Documentation",
            TargetControlType::Hyperlink,
            920,
            260,
            160,
            48,
        ),
        (
            "chk_auto",
            "Auto Save",
            TargetControlType::CheckBox,
            1320,
            260,
            140,
            48,
        ),
        (
            "tab_home",
            "Home Tab",
            TargetControlType::TabItem,
            260,
            520,
            130,
            50,
        ),
        ("btn_ok", "OK", TargetControlType::Button, 620, 520, 110, 52),
        (
            "btn_apply",
            "Apply",
            TargetControlType::Button,
            980,
            520,
            120,
            52,
        ),
        (
            "btn_help",
            "Help",
            TargetControlType::Button,
            1380,
            520,
            110,
            52,
        ),
        (
            "btn_prev",
            "Previous",
            TargetControlType::Button,
            280,
            820,
            130,
            54,
        ),
        (
            "btn_play",
            "Play",
            TargetControlType::Button,
            760,
            820,
            120,
            54,
        ),
        (
            "btn_next",
            "Next",
            TargetControlType::Button,
            1240,
            820,
            120,
            54,
        ),
    ];

    for (id, name, ct, x, y, w, h) in specs {
        targets.push(ClickTarget {
            id: id.to_owned(),
            name: name.to_owned(),
            control_type: ct,
            rect: RectI32 {
                x,
                y,
                width: w,
                height: h,
            },
            is_risky: false,
        });
    }
    targets
}

pub fn evaluate_snapping_benchmark(seed: u64) -> SnappingMetrics {
    let bounds = RectI32 {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let screens = screen_info_for_rect(bounds);
    let mut cfg = Config::default();
    cfg.calibration.mode = CalibrationMethod::EyesOnly;
    cfg.click.mode = "dwell+switch".to_owned();
    cfg.click.dwell_ms = 450;
    cfg.click.cooldown_ms = 200;
    cfg.snap.enabled = true;
    cfg.snap.radius_px = 120;

    let mut engine = InteractionEngine::new(cfg);
    let mut gen = SyntheticGenerator::new(seed, bounds).with_noise(NoiseConfig {
        iris_std: 0.0030,
        pose_deg_std: 0.0,
        ear_ratio_std: 0.0,
        center_std: 0.0,
    });

    let (cal_res, mut t) = calibrate_engine(&mut engine, &mut gen, &screens, 0.0);
    assert!(cal_res.passed, "calibration failed: {cal_res:?}");

    let all_targets = default_desktop_targets();
    let clickable_targets: Vec<ClickTarget> = all_targets
        .iter()
        .filter(|tgt| tgt.control_type != TargetControlType::Other)
        .cloned()
        .collect();

    let mut switches = FakeSwitchSource::new();
    let mut elements = FakeElementProvider {
        targets: all_targets,
        browser_a11y_empty: false,
    };
    let mut injector = FakeInjector::new();

    let mut correct = 0usize;
    let mut gaze_errors = Vec::new();
    let offsets = [
        (18.0, -14.0),
        (-22.0, 16.0),
        (24.0, 12.0),
        (-16.0, -20.0),
        (10.0, 22.0),
    ];

    for (idx, tgt) in clickable_targets.iter().enumerate() {
        let (cx, cy) = SnapScorer::target_center(tgt);
        let (ox, oy) = offsets[idx % offsets.len()];
        let aim_x = (f64::from(cx) + ox).clamp(20.0, 1900.0);
        let aim_y = (f64::from(cy) + oy).clamp(20.0, 1060.0);

        let before_len = injector.actions.len();
        // Allow OneEuro settle (~250ms) + I-DT fixation (150ms) + dwell (450ms) + margin -> 84 ticks (1.40s) at 60 Hz.
        for step in 0..84 {
            t += 1.0 / 60.0;
            let frame_opt = if step % 2 == 0 {
                Some(gen.frame_for_gaze(t, aim_x, aim_y, 1.0, 1.0))
            } else {
                None
            };
            let _ = engine.tick(
                t,
                frame_opt.as_ref(),
                &mut switches,
                &mut elements,
                &screens,
                &mut injector,
            );
            if step == 65 {
                gaze_errors
                    .push((engine.state().gaze_x - aim_x).hypot(engine.state().gaze_y - aim_y));
            }
        }

        // Check whether a Click occurred on the intended target (within target rect)
        let mut last_move = (cx, cy);
        let mut hit = false;
        for act in &injector.actions[before_len..] {
            match act {
                Action::Move { x, y } => last_move = (*x, *y),
                Action::Click {
                    button: MouseButton::Left,
                } if last_move.0 >= tgt.rect.x
                    && last_move.0 <= tgt.rect.x + tgt.rect.width
                    && last_move.1 >= tgt.rect.y
                    && last_move.1 <= tgt.rect.y + tgt.rect.height =>
                {
                    hit = true;
                }
                _ => {}
            }
        }
        if hit {
            correct += 1;
        }

        // Saccade away briefly or wait past cooldown (200 ms) so dwell resets cleanly
        for step in 0..24 {
            t += 1.0 / 60.0;
            let frame_opt = if step % 2 == 0 {
                Some(gen.frame_for_gaze(t, aim_x, aim_y, 1.0, 1.0))
            } else {
                None
            };
            engine.tick(
                t,
                frame_opt.as_ref(),
                &mut switches,
                &mut elements,
                &screens,
                &mut injector,
            );
        }
    }

    gaze_errors.sort_by(f64::total_cmp);
    let median_err = if gaze_errors.is_empty() {
        0.0
    } else {
        gaze_errors[gaze_errors.len() / 2]
    };

    SnappingMetrics {
        total_targets: clickable_targets.len(),
        correct_selections: correct,
        accuracy: correct as f64 / clickable_targets.len().max(1) as f64,
        median_gaze_error_px: median_err,
    }
}

pub fn evaluate_blink_benchmark(seed: u64) -> BlinkMetrics {
    let bounds = RectI32 {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let mut gen = SyntheticGenerator::new(seed, bounds).with_noise(NoiseConfig {
        iris_std: 0.002,
        pose_deg_std: 0.1,
        ear_ratio_std: 0.01,
        center_std: 0.0005,
    });
    let extractor = FeatureExtractor::new();
    let mut detector = BlinkDetector::new();

    let mut cfg = ClickConfig {
        mode: "blink".to_owned(),
        long_blink_ms: 600,
        double_blink: false,
        wink: false,
        ..ClickConfig::default()
    };

    // Build deterministic blink schedule after 1.5 s baseline warmup:
    // - 55 natural blinks (< 300 ms, duration 0.15..0.22 s)
    // - 22 deliberate long blinks (0.72..0.95 s)
    // - 3 resting closures (1.75 s > 1500 ms -> ignored)
    let mut specs = Vec::new();
    let mut cursor_t = 2.0;
    let total_natural = 55usize;
    let expected_long = 22usize;

    for i in 0..total_natural {
        let dur = 0.15 + ((i % 4) as f64) * 0.02;
        specs.push(BlinkEventSpec {
            start_s: cursor_t,
            duration_s: dur,
            kind: SyntheticBlinkKind::Natural,
        });
        cursor_t += 0.90;
    }
    for i in 0..expected_long {
        let dur = 0.72 + ((i % 5) as f64) * 0.05;
        specs.push(BlinkEventSpec {
            start_s: cursor_t,
            duration_s: dur,
            kind: SyntheticBlinkKind::Long,
        });
        cursor_t += 1.60;
    }
    for _ in 0..3 {
        specs.push(BlinkEventSpec {
            start_s: cursor_t,
            duration_s: 1.75,
            kind: SyntheticBlinkKind::RestingLong,
        });
        cursor_t += 2.40;
    }

    let frames = gen.generate_stream(
        0.0,
        cursor_t + 0.5,
        30.0,
        &[GazeSegment {
            start_s: 0.0,
            end_s: cursor_t + 1.0,
            target_x: 960.0,
            target_y: 540.0,
        }],
        &specs,
    );

    let mut detected_long = 0usize;
    let mut natural_false_positives = 0usize;
    let mut resting_false_positives = 0usize;

    for frame in &frames {
        let obs = extractor.extract(frame, detector.ear_baseline());
        let out = detector.update(&obs, Some((960.0, 540.0)), &cfg);
        if let Some(ev) = out.event {
            if matches!(ev.kind, gazedesk_core::blink::BlinkKind::Long) {
                // Classify which spec window this event closed out
                let matching = specs
                    .iter()
                    .find(|s| ev.t >= s.start_s && ev.t <= s.start_s + s.duration_s + 0.15);
                match matching.map(|s| s.kind) {
                    Some(SyntheticBlinkKind::Long) => detected_long += 1,
                    Some(SyntheticBlinkKind::Natural) => natural_false_positives += 1,
                    Some(SyntheticBlinkKind::RestingLong) => resting_false_positives += 1,
                    _ => natural_false_positives += 1,
                }
            }
        }
    }

    // Separate test for DoubleBlink and WinkLeft/Right detection.
    cfg.double_blink = true;
    cfg.wink = true;
    let mut dw_detector = BlinkDetector::new();
    let dw_specs = [
        BlinkEventSpec {
            start_s: 2.0,
            duration_s: 0.55, // two ~198ms closures with ~154ms gap
            kind: SyntheticBlinkKind::Double,
        },
        BlinkEventSpec {
            start_s: 4.0,
            duration_s: 0.50,
            kind: SyntheticBlinkKind::WinkLeft,
        },
        BlinkEventSpec {
            start_s: 6.0,
            duration_s: 0.50,
            kind: SyntheticBlinkKind::WinkRight,
        },
    ];
    let dw_frames = gen.generate_stream(0.0, 7.2, 30.0, &[], &dw_specs);
    let mut double_detected = 0usize;
    let mut wink_detected = 0usize;
    for frame in &dw_frames {
        let obs = extractor.extract(frame, dw_detector.ear_baseline());
        let out = dw_detector.update(&obs, Some((960.0, 540.0)), &cfg);
        if let Some(ev) = out.event {
            match ev.kind {
                gazedesk_core::blink::BlinkKind::Double => double_detected += 1,
                gazedesk_core::blink::BlinkKind::WinkLeft
                | gazedesk_core::blink::BlinkKind::WinkRight => wink_detected += 1,
                gazedesk_core::blink::BlinkKind::Long => {}
            }
        }
    }

    BlinkMetrics {
        expected_long,
        detected_long,
        long_recall: detected_long as f64 / expected_long as f64,
        total_natural,
        natural_false_positives,
        natural_false_positive_rate: natural_false_positives as f64 / total_natural as f64,
        resting_ignored_ok: resting_false_positives == 0,
        double_detected,
        wink_detected,
    }
}

pub fn evaluate_drift_and_adaptation(seed: u64) -> DriftAdaptMetrics {
    let bounds = RectI32 {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let screens = screen_info_for_rect(bounds);
    let mut cfg = Config::default();
    cfg.calibration.mode = CalibrationMethod::EyesOnly;
    cfg.click.mode = "dwell+switch".to_owned();
    cfg.click.dwell_ms = 450;
    cfg.click.cooldown_ms = 200;
    cfg.safety.confirm_risky = false;

    let mut engine = InteractionEngine::new(cfg);
    let mut gen_cal = SyntheticGenerator::new(seed, bounds).with_noise(NoiseConfig {
        iris_std: 0.001,
        pose_deg_std: 0.0,
        ear_ratio_std: 0.0,
        center_std: 0.0,
    });
    // Calibrate with realistic orthogonal head-pose variation per calibration point so the
    // Mahalanobis envelope admits moderate head-pose drift (>8 deg) while remaining calibrated.
    let cal_end_t = {
        let mut switches = FakeSwitchSource::new();
        let mut elements = FakeElementProvider::default();
        let mut injector = FakeInjector::new();
        let start_ev = engine.start_calibration(bounds, 0.0);
        let mut active_target = (f64::from(start_ev.x), f64::from(start_ev.y));
        let mut active_idx = start_ev.index;
        let mut t_cal = 0.0;
        let mut cal_res = None;
        while t_cal < 60.0 && cal_res.is_none() {
            t_cal += 1.0 / 30.0;
            let nx =
                ((active_target.0 - f64::from(bounds.x)) / f64::from(bounds.width) - 0.5) as f32;
            let ny =
                ((active_target.1 - f64::from(bounds.y)) / f64::from(bounds.height) - 0.5) as f32;
            let yaw_var = match (active_idx / 3 + active_idx % 3) % 3 {
                0 => -5.5,
                1 => 5.5,
                _ => 0.0,
            };
            let frame =
                crate::generator::synthesize_landmark_frame(crate::generator::FramePoseParams {
                    t_recv: t_cal,
                    iris_dx: nx * 0.28,
                    iris_dy: ny * 0.22,
                    yaw_deg: nx * 6.0 + yaw_var,
                    pitch_deg: ny * 4.0,
                    roll_deg: 0.0,
                    face_center: [0.50 + nx * 0.02, 0.48 + ny * 0.02],
                    face_scale: 0.20,
                    ear_l_ratio: 1.0,
                    ear_r_ratio: 1.0,
                    include_transform: true,
                    ..crate::generator::FramePoseParams::default()
                });
            let out = engine.tick(
                t_cal,
                Some(&frame),
                &mut switches,
                &mut elements,
                &screens,
                &mut injector,
            );
            if let Some(ev) = out.calibration_point {
                if !matches!(
                    ev.phase,
                    CalibrationPhase::Complete | CalibrationPhase::Cancelled
                ) {
                    active_target = (f64::from(ev.x), f64::from(ev.y));
                    active_idx = ev.index;
                }
            }
            if let Some(res) = out.calibration_result {
                cal_res = Some(res);
            }
        }
        let res = cal_res.expect("initial calibration should complete");
        assert!(res.passed, "initial calibration failed: {res:?}");
        t_cal
    };

    // Now introduce gradual head drift (>8 deg yaw) causing ~80 px gaze bias within snap radius
    let drift = DriftSpec {
        start_s: cal_end_t + 1.0,
        end_s: cal_end_t + 6.0,
        delta_center: [0.002, 0.001],
        scale_multiplier: 1.0,
        delta_pose_deg: [8.5, 0.0, 0.0],
        iris_bias: [0.0, -0.005],
    };
    let mut gen_drift = SyntheticGenerator::new(seed + 1, bounds)
        .with_noise(NoiseConfig {
            iris_std: 0.001,
            pose_deg_std: 0.0,
            ear_ratio_std: 0.0,
            center_std: 0.0,
        })
        .with_drift(drift);

    // Construct a grid of small clickable targets (< 40_000 px^2) so snapped clicks record adaptation samples.
    let adapt_targets: Vec<ClickTarget> = [
        (360, 260),
        (960, 260),
        (1560, 260),
        (360, 540),
        (960, 540),
        (1560, 540),
        (360, 820),
        (960, 820),
        (1560, 820),
        (660, 400),
        (1260, 400),
        (660, 680),
        (1260, 680),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (cx, cy))| ClickTarget {
        id: format!("adapt_{i}"),
        name: format!("Item {i}"),
        control_type: TargetControlType::Button,
        rect: RectI32 {
            x: cx - 50,
            y: cy - 30,
            width: 100,
            height: 60,
        },
        is_risky: false,
    })
    .collect();

    let mut switches = FakeSwitchSource::new();
    let mut elements = FakeElementProvider {
        targets: adapt_targets.clone(),
        browser_a11y_empty: false,
    };
    let mut injector = FakeInjector::new();

    // Advance past drift ramp so drift_hint triggers and measure pre-adaptation error.
    let mut t = cal_end_t + 6.5;
    let mut drift_hint_triggered = false;
    let mut pre_errors = Vec::new();
    for &(tx, ty) in &[(400.0, 300.0), (1400.0, 750.0), (960.0, 540.0)] {
        for _ in 0..20 {
            t += 1.0 / 30.0;
            let frame = gen_drift.frame_for_gaze(t, tx, ty, 1.0, 1.0);
            engine.tick(
                t,
                Some(&frame),
                &mut switches,
                &mut elements,
                &screens,
                &mut injector,
            );
            drift_hint_triggered |= engine.state().drift_hint;
        }
        pre_errors.push((engine.state().gaze_x - tx).hypot(engine.state().gaze_y - ty));
    }
    let pre_adapt_error_px = pre_errors.iter().sum::<f64>() / pre_errors.len() as f64;

    // Jump clock past the 60 s refit interval and feed 13 snapped switch clicks while looking at targets.
    // Note: keep frame delta small or continuous so watchdog doesn't trigger; jump both t and last frame cleanly.
    t = cal_end_t + 65.0;
    // Prime one frame at new timestamp while paused/resumed to avoid 60s watchdog gap, then resume.
    engine.pause();
    engine.resume();
    for tgt in &adapt_targets {
        let (cx, cy) = SnapScorer::target_center(tgt);
        for step in 0..22 {
            t += 1.0 / 30.0;
            let frame = gen_drift.frame_for_gaze(t, f64::from(cx), f64::from(cy), 1.0, 1.0);
            engine.tick(
                t,
                Some(&frame),
                &mut switches,
                &mut elements,
                &screens,
                &mut injector,
            );
            if step == 18 {
                switches.queued.push(SwitchEvent {
                    t,
                    id: SwitchId::A,
                    down: true,
                });
            } else if step == 20 {
                switches.queued.push(SwitchEvent {
                    t,
                    id: SwitchId::A,
                    down: false,
                });
            }
        }
        // Space out clicks to respect <= 3 clicks/s rate limit
        t += 0.35;
        let frame = gen_drift.frame_for_gaze(t, f64::from(cx), f64::from(cy), 1.0, 1.0);
        engine.tick(
            t,
            Some(&frame),
            &mut switches,
            &mut elements,
            &screens,
            &mut injector,
        );
    }

    let mut post_errors = Vec::new();
    for &(tx, ty) in &[(400.0, 300.0), (1400.0, 750.0), (960.0, 540.0)] {
        for _ in 0..20 {
            t += 1.0 / 30.0;
            let frame = gen_drift.frame_for_gaze(t, tx, ty, 1.0, 1.0);
            engine.tick(
                t,
                Some(&frame),
                &mut switches,
                &mut elements,
                &screens,
                &mut injector,
            );
        }
        post_errors.push((engine.state().gaze_x - tx).hypot(engine.state().gaze_y - ty));
    }
    let post_adapt_error_px = post_errors.iter().sum::<f64>() / post_errors.len() as f64;

    // Verify AdaptationManager rejects > 10% bad refits.
    let extractor = FeatureExtractor::new();
    let cal_pts = generate_calibration_pattern(9, bounds);
    let mut cal_samples = Vec::new();
    for (i, &(x, y)) in cal_pts.iter().enumerate() {
        let frame = gen_cal.frame_for_gaze(i as f64 * 0.1, f64::from(x), f64::from(y), 1.0, 1.0);
        let obs = extractor.extract(&frame, Some([0.30, 0.30]));
        cal_samples.push(CalibrationSample::unweighted(
            feature_vector_15(&obs).unwrap(),
            f64::from(x),
            f64::from(y),
        ));
    }
    let clean_model = fit_best_model(&cal_samples).expect("fit clean model");

    let mut bad_adapt = AdaptationManager::new();
    for (i, tgt) in adapt_targets.iter().cycle().take(20).enumerate() {
        let (cx, cy) = SnapScorer::target_center(tgt);
        let frame = gen_cal.frame_for_gaze(70.0 + i as f64, f64::from(cx), f64::from(cy), 1.0, 1.0);
        let obs = extractor.extract(&frame, Some([0.30, 0.30]));
        let feat = feature_vector_15(&obs).unwrap();
        // Every 4th sample (held-out) has true coordinates; training samples have corrupted mirrored coordinates.
        let (tx, ty) = if i % 4 == 3 {
            (f64::from(cx), f64::from(cy))
        } else {
            (1920.0 - f64::from(cx), 1080.0 - f64::from(cy))
        };
        bad_adapt.record_confirmed_click(AdaptationSample {
            t: 70.0 + i as f64,
            features: feat,
            target_x: tx,
            target_y: ty,
        });
    }
    let outcome = bad_adapt.try_refit(140.0, clean_model.as_ref(), bounds);

    DriftAdaptMetrics {
        drift_hint_triggered,
        pre_adapt_error_px,
        post_adapt_error_px,
        adaptation_samples_recorded: engine.adaptation_sample_count(),
        bad_refit_attempted: outcome.attempted,
        bad_refit_rejected: outcome.attempted && !outcome.accepted,
        bad_refit_baseline_err: outcome.baseline_error_px,
        bad_refit_candidate_err: outcome.candidate_error_px,
    }
}

pub fn run_scripted_2switch_and_typing(words_txt: &str, seed: u64) -> SwitchTypingReport {
    let bounds = RectI32 {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let screens = screen_info_for_rect(bounds);
    let mut cfg = Config::default();
    cfg.click.mode = "switch".to_owned();
    cfg.safety.confirm_risky = false;
    cfg.snap.enabled = true;

    let mut engine = InteractionEngine::new(cfg);
    engine.set_word_list(words_txt);

    let mut gen = SyntheticGenerator::new(seed, bounds).with_noise(NoiseConfig {
        iris_std: 0.0,
        pose_deg_std: 0.0,
        ear_ratio_std: 0.0,
        center_std: 0.0,
    });
    let (cal_res, mut t) = calibrate_engine(&mut engine, &mut gen, &screens, 0.0);
    assert!(cal_res.passed, "calibration failed: {cal_res:?}");

    let target1 = ClickTarget {
        id: "t1".to_owned(),
        name: "Target 1".to_owned(),
        control_type: TargetControlType::Button,
        rect: RectI32 {
            x: 360,
            y: 360,
            width: 80,
            height: 60,
        },
        is_risky: false,
    };
    let mut switches = FakeSwitchSource::new();
    let mut elements = FakeElementProvider {
        targets: vec![target1.clone()],
        browser_a11y_empty: false,
    };
    let mut injector = FakeInjector::new();

    // 1. Test 100 ms pre-press gaze latch: look steadily at target1 (400, 390), then saccade to (1400, 800) right at press!
    for _ in 0..20 {
        t += 1.0 / 60.0;
        let frame = gen.frame_for_gaze(t, 400.0, 390.0, 1.0, 1.0);
        engine.tick(
            t,
            Some(&frame),
            &mut switches,
            &mut elements,
            &screens,
            &mut injector,
        );
    }
    // Wait until ~100 ms after steady target1 gaze while briefly shifting gaze away right before press.
    for step in 0..6 {
        t += 1.0 / 60.0;
        let gx = if step >= 5 { 1400.0 } else { 400.0 };
        let gy = if step >= 5 { 800.0 } else { 390.0 };
        let frame = gen.frame_for_gaze(t, gx, gy, 1.0, 1.0);
        if step == 5 {
            switches.queued.push(SwitchEvent {
                t,
                id: SwitchId::A,
                down: true,
            });
        }
        engine.tick(
            t,
            Some(&frame),
            &mut switches,
            &mut elements,
            &screens,
            &mut injector,
        );
    }

    let latched_click_hit_target = injector.actions.iter().rev().any(|a| match a {
        Action::Move { x, y } => {
            *x >= target1.rect.x
                && *x <= target1.rect.x + target1.rect.width
                && *y >= target1.rect.y
                && *y <= target1.rect.y + target1.rect.height
        }
        _ => false,
    });
    let drag_started = engine.state().drag_active;
    let snap_cleared_during_drag = engine.state().snap_rect.is_none();

    // Release Switch A -> MouseUp
    t += 0.15;
    switches.queued.push(SwitchEvent {
        t,
        id: SwitchId::A,
        down: false,
    });
    let rel_frame = gen.frame_for_gaze(t, 1400.0, 800.0, 1.0, 1.0);
    engine.tick(
        t,
        Some(&rel_frame),
        &mut switches,
        &mut elements,
        &screens,
        &mut injector,
    );
    let drag_ended = !engine.state().drag_active
        && injector.actions.iter().any(|a| {
            matches!(
                a,
                Action::MouseUp {
                    button: MouseButton::Left
                }
            )
        });

    // 2. Test AB 2s chord while A is held -> emits ReleaseAll and pauses engine.
    t += 0.40;
    switches.queued.push(SwitchEvent {
        t,
        id: SwitchId::A,
        down: true,
    });
    let f_a = gen.frame_for_gaze(t, 800.0, 500.0, 1.0, 1.0);
    engine.tick(
        t,
        Some(&f_a),
        &mut switches,
        &mut elements,
        &screens,
        &mut injector,
    );

    t += 0.05;
    switches.queued.push(SwitchEvent {
        t,
        id: SwitchId::B,
        down: true,
    });
    let f_b = gen.frame_for_gaze(t, 800.0, 500.0, 1.0, 1.0);
    engine.tick(
        t,
        Some(&f_b),
        &mut switches,
        &mut elements,
        &screens,
        &mut injector,
    );

    let mut chord_paused_and_released_all = false;
    for _ in 0..70 {
        t += 1.0 / 30.0;
        let f_hold = gen.frame_for_gaze(t, 800.0, 500.0, 1.0, 1.0);
        let out = engine.tick(
            t,
            Some(&f_hold),
            &mut switches,
            &mut elements,
            &screens,
            &mut injector,
        );
        if engine.state().paused && out.actions.contains(&Action::ReleaseAll) {
            chord_paused_and_released_all = true;
            break;
        }
    }

    // Release A and B and resume.
    t += 0.05;
    switches.queued.push(SwitchEvent {
        t,
        id: SwitchId::A,
        down: false,
    });
    switches.queued.push(SwitchEvent {
        t,
        id: SwitchId::B,
        down: false,
    });
    let f_rel = gen.frame_for_gaze(t, 800.0, 500.0, 1.0, 1.0);
    engine.tick(
        t,
        Some(&f_rel),
        &mut switches,
        &mut elements,
        &screens,
        &mut injector,
    );
    engine.resume();

    // 3. On-screen keyboard typing + prediction + bigram follow-up.
    engine.apply_selector_choice(SelectorChoice::ToggleKeyboard);
    let mut typed_actions = Vec::new();
    for ch in ["t", "h"] {
        typed_actions.extend(engine.handle_keyboard_key(&KeyboardKeyPayload {
            kind: "char".to_owned(),
            value: ch.to_owned(),
            modifiers: Vec::new(),
        }));
    }
    let th_suggestions = engine.state().keyboard_suggestions.clone();
    typed_actions.extend(engine.handle_keyboard_key(&KeyboardKeyPayload {
        kind: "suggestion".to_owned(),
        value: "thank".to_owned(),
        modifiers: Vec::new(),
    }));
    let after_thank_suggestions = engine.state().keyboard_suggestions.clone();

    SwitchTypingReport {
        latched_click_hit_target,
        drag_started,
        snap_cleared_during_drag,
        drag_ended,
        chord_paused_and_released_all,
        typed_actions,
        th_suggestions,
        after_thank_suggestions,
    }
}

pub fn run_recorded_session(
    session: &RecordedSession,
    config: Config,
    model: Option<Box<dyn GazeModel>>,
) -> SessionRunReport {
    let mut engine = InteractionEngine::new(config);
    if let Some(m) = model {
        engine.set_model(m);
    }

    let screens = screen_info_for_rect(session.metadata.screen_rect);
    let mut switches = FakeSwitchSource::new();
    let mut elements = FakeElementProvider {
        targets: session.targets.clone(),
        browser_a11y_empty: false,
    };
    let mut injector = FakeInjector::new();

    let mut sw_idx = 0usize;
    let mut alerts = Vec::new();
    let mut calibration_result = None;
    let mut calibration_started = false;
    let mut snap_frames = 0usize;
    let mut drift_hint_frames = 0usize;
    let mut switch_events_injected = 0usize;

    for frame in &session.frames {
        if !calibration_started {
            if let Some(cal_t) = session.metadata.start_calibration_at {
                if frame.t_recv >= cal_t {
                    engine.start_calibration(session.metadata.screen_rect, cal_t);
                    calibration_started = true;
                }
            }
        }

        while sw_idx < session.switch_events.len()
            && session.switch_events[sw_idx].t <= frame.t_recv
        {
            switches.queued.push(session.switch_events[sw_idx]);
            sw_idx += 1;
            switch_events_injected += 1;
        }

        let out = engine.tick(
            frame.t_recv,
            Some(frame),
            &mut switches,
            &mut elements,
            &screens,
            &mut injector,
        );
        if let Some(res) = out.calibration_result {
            calibration_result = Some(res);
        }
        if engine.state().snap_rect.is_some() {
            snap_frames += 1;
        }
        if engine.state().drift_hint {
            drift_hint_frames += 1;
        }
        alerts.extend(out.alerts);
    }

    // Flush any remaining switch events after the last frame.
    if sw_idx < session.switch_events.len() {
        let last_t = session.switch_events.last().map_or(0.0, |ev| ev.t);
        while sw_idx < session.switch_events.len() {
            switches.queued.push(session.switch_events[sw_idx]);
            sw_idx += 1;
            switch_events_injected += 1;
        }
        let out = engine.tick(
            last_t,
            None,
            &mut switches,
            &mut elements,
            &screens,
            &mut injector,
        );
        alerts.extend(out.alerts);
    }

    let click_count = injector
        .actions
        .iter()
        .filter(|a| {
            matches!(
                a,
                Action::Click { .. } | Action::DoubleClick | Action::MouseDown { .. }
            )
        })
        .count();

    SessionRunReport {
        frames_processed: session.frames.len(),
        switch_events_injected,
        calibration_result,
        actions: injector.actions,
        alerts,
        final_state: engine.state().clone(),
        click_count,
        snap_frames,
        drift_hint_frames,
    }
}

#[must_use]
pub fn build_calibration_and_snap_session() -> RecordedSession {
    let bounds = RectI32 {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let fps = 20.0;
    let dt = 1.0 / fps;
    let screens = screen_info_for_rect(bounds);
    let mut cfg = Config::default();
    cfg.calibration.mode = CalibrationMethod::EyesOnly;
    cfg.click.mode = "dwell+switch".to_owned();
    cfg.click.dwell_ms = 500;
    cfg.click.cooldown_ms = 250;

    let mut engine = InteractionEngine::new(cfg);
    let mut gen = SyntheticGenerator::new(0xC0DE_0001, bounds).with_noise(NoiseConfig {
        iris_std: 0.0015,
        pose_deg_std: 0.0,
        ear_ratio_std: 0.0,
        center_std: 0.0,
    });
    let mut switches = FakeSwitchSource::new();
    let targets = default_desktop_targets();
    let mut elements = FakeElementProvider {
        targets: targets.clone(),
        browser_a11y_empty: false,
    };
    let mut injector = FakeInjector::new();

    let mut frames = Vec::new();
    let mut switch_events = Vec::new();

    let start_ev = engine.start_calibration(bounds, 0.0);
    let mut active_target = (f64::from(start_ev.x), f64::from(start_ev.y));
    let mut t = 0.0;
    let mut cal_done = false;
    while t < 35.0 && !cal_done {
        let frame = gen.frame_for_gaze(t, active_target.0, active_target.1, 1.0, 1.0);
        let out = engine.tick(
            t,
            Some(&frame),
            &mut switches,
            &mut elements,
            &screens,
            &mut injector,
        );
        frames.push(frame);
        if let Some(ev) = out.calibration_point {
            if !matches!(
                ev.phase,
                CalibrationPhase::Complete | CalibrationPhase::Cancelled
            ) {
                active_target = (f64::from(ev.x), f64::from(ev.y));
            }
        }
        if out.calibration_result.is_some() {
            cal_done = true;
        }
        t += dt;
    }

    // Look near 3 targets and press Switch A on the last one; dwell fires on the earlier ones.
    let aim_targets = [
        (675.0, 546.0),  // btn_ok (620..730, 520..572)
        (1040.0, 546.0), // btn_apply (980..1100, 520..572)
        (820.0, 847.0),  // btn_play (760..880, 820..874)
    ];
    for (idx, &(gx, gy)) in aim_targets.iter().enumerate() {
        for step in 0..24 {
            let frame = gen.frame_for_gaze(t, gx, gy, 1.0, 1.0);
            frames.push(frame);
            if idx == 2 && step == 12 {
                switch_events.push(SwitchEvent {
                    t,
                    id: SwitchId::A,
                    down: true,
                });
            } else if idx == 2 && step == 15 {
                switch_events.push(SwitchEvent {
                    t,
                    id: SwitchId::A,
                    down: false,
                });
            }
            t += dt;
        }
    }

    RecordedSession::new(
        SessionMetadata {
            version: 1,
            name: "calibration_and_snap_session".to_owned(),
            description: "Deterministic 9-pt calibration, 5-pt validation, and desktop target snapping/clicking session (landmarks only, zero images)".to_owned(),
            fps,
            screen_rect: bounds,
            landmarks_only: true,
            start_calibration_at: Some(0.0),
        },
        targets,
        switch_events,
        frames,
    )
}

#[must_use]
pub fn build_blink_and_drift_session() -> RecordedSession {
    let bounds = RectI32 {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let fps = 20.0;
    let dt = 1.0 / fps;
    let screens = screen_info_for_rect(bounds);
    let mut cfg = Config::default();
    cfg.calibration.mode = CalibrationMethod::EyesOnly;
    cfg.click.mode = "blink".to_owned();
    cfg.click.long_blink_ms = 600;

    let mut engine = InteractionEngine::new(cfg);
    let mut gen = SyntheticGenerator::new(0xC0DE_0002, bounds).with_noise(NoiseConfig {
        iris_std: 0.0015,
        pose_deg_std: 0.0,
        ear_ratio_std: 0.0,
        center_std: 0.0,
    });
    let mut switches = FakeSwitchSource::new();
    let targets = default_desktop_targets();
    let mut elements = FakeElementProvider {
        targets: targets.clone(),
        browser_a11y_empty: false,
    };
    let mut injector = FakeInjector::new();

    let mut frames = Vec::new();
    let start_ev = engine.start_calibration(bounds, 0.0);
    let mut active_target = (f64::from(start_ev.x), f64::from(start_ev.y));
    let mut t = 0.0;
    let mut cal_done = false;
    while t < 35.0 && !cal_done {
        let frame = gen.frame_for_gaze(t, active_target.0, active_target.1, 1.0, 1.0);
        let out = engine.tick(
            t,
            Some(&frame),
            &mut switches,
            &mut elements,
            &screens,
            &mut injector,
        );
        frames.push(frame);
        if let Some(ev) = out.calibration_point {
            if !matches!(
                ev.phase,
                CalibrationPhase::Complete | CalibrationPhase::Cancelled
            ) {
                active_target = (f64::from(ev.x), f64::from(ev.y));
            }
        }
        if out.calibration_result.is_some() {
            cal_done = true;
        }
        t += dt;
    }

    // Post-calibration: 2 natural blinks (<300ms), 2 long blinks (800ms), 1 resting closure (>1500ms),
    // and gradual head drift exceeding pose/center/scale thresholds.
    let base_t = t + 0.5;
    let blinks = [
        BlinkEventSpec {
            start_s: base_t,
            duration_s: 0.18,
            kind: SyntheticBlinkKind::Natural,
        },
        BlinkEventSpec {
            start_s: base_t + 0.9,
            duration_s: 0.20,
            kind: SyntheticBlinkKind::Natural,
        },
        BlinkEventSpec {
            start_s: base_t + 1.8,
            duration_s: 0.80,
            kind: SyntheticBlinkKind::Long,
        },
        BlinkEventSpec {
            start_s: base_t + 3.4,
            duration_s: 0.85,
            kind: SyntheticBlinkKind::Long,
        },
        BlinkEventSpec {
            start_s: base_t + 5.0,
            duration_s: 1.75,
            kind: SyntheticBlinkKind::RestingLong,
        },
    ];

    let mut drift_gen = SyntheticGenerator::new(0xC0DE_0003, bounds)
        .with_noise(NoiseConfig {
            iris_std: 0.0015,
            pose_deg_std: 0.08,
            ear_ratio_std: 0.006,
            center_std: 0.0004,
        })
        .with_drift(DriftSpec {
            start_s: base_t + 7.0,
            end_s: base_t + 10.0,
            delta_center: [0.14, 0.02],
            scale_multiplier: 1.20,
            delta_pose_deg: [11.0, 2.0, 0.0],
            iris_bias: [0.02, -0.01],
        });

    let end_t = base_t + 11.0;
    while t <= end_t {
        let (ear_l, ear_r) = ear_ratios_at(t, &blinks);
        let frame = drift_gen.frame_for_gaze(t, 675.0, 546.0, ear_l, ear_r);
        frames.push(frame);
        t += dt;
    }

    RecordedSession::new(
        SessionMetadata {
            version: 1,
            name: "blink_and_drift_session".to_owned(),
            description: "Deterministic calibration + natural/long/resting blinks + gradual head drift session (landmarks only, zero images)".to_owned(),
            fps,
            screen_rect: bounds,
            landmarks_only: true,
            start_calibration_at: Some(0.0),
        },
        targets,
        Vec::new(),
        frames,
    )
}
