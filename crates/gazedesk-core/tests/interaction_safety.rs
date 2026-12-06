use std::collections::HashSet;

use gazedesk_core::config::{ClickConfig, Config, SnapConfig, SwitchPreset};
use gazedesk_core::dwell::DwellTracker;
use gazedesk_core::engine::InteractionEngine;
use gazedesk_core::features::{
    feature_vector_15, FeatureExtractor, LEFT_EAR_INDICES, LEFT_IRIS_CENTER, LEFT_IRIS_RING,
    POSE_INDICES, RIGHT_EAR_INDICES, RIGHT_IRIS_CENTER, RIGHT_IRIS_RING,
};
use gazedesk_core::keyboard_predict::WordPredictor;
use gazedesk_core::model::{
    CalibrationSample, GazeModel, InteractionRidgeModel, ModelError, RidgeGazeModel,
};
use gazedesk_core::modes::{ModeController, RADIAL_MENU_CHOICES};
use gazedesk_core::safety::SafetyController;
use gazedesk_core::snap::SnapScorer;
use gazedesk_core::switches::{
    bindings_for_preset, dwell_modifier_bindings, SwitchCommand, SwitchRecognizer,
};
use gazedesk_core::testkit::{FakeElementProvider, FakeInjector, FakeScreenInfo, FakeSwitchSource};
use gazedesk_core::traits::ScreenInfo;
use gazedesk_core::types::{
    Action, CalibrationPhase, ClickTarget, CursorMode, DwellPhase, FreezeReason, InteractionMode,
    KeyboardKeyPayload, LandmarkFrame, MouseButton, RectI32, SelectorChoice, SwitchEvent, SwitchId,
    TargetControlType, LANDMARK_FLOATS,
};
use proptest::prelude::*;

const WORDS_TXT: &str = include_str!("../../../src/assets/words.txt");

#[derive(Debug, Clone)]
struct FixedGazeModel {
    x: f64,
    y: f64,
    conf: f32,
}

impl GazeModel for FixedGazeModel {
    fn kind_name(&self) -> &'static str {
        "fixed_test"
    }

    fn predict(&self, _features: &[f64; 15], _bounds: RectI32) -> (f64, f64, f32) {
        (self.x, self.y, self.conf)
    }

    fn to_json(&self) -> Result<String, ModelError> {
        Ok("{}".to_owned())
    }

    fn apply_bias_offset(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
    }

    fn clone_box(&self) -> Box<dyn GazeModel> {
        Box::new(self.clone())
    }
}

fn set_lm(lm: &mut [f32], idx: usize, x: f32, y: f32, z: f32) {
    lm[idx * 3] = x;
    lm[idx * 3 + 1] = y;
    lm[idx * 3 + 2] = z;
}

fn make_frame(t: f64, iris_dx: f32, iris_dy: f32, ear_ratio: f32) -> LandmarkFrame {
    let mut lm = vec![0.0f32; LANDMARK_FLOATS];
    let cx = 0.50f32;
    let cy = 0.48f32;

    let l_h = 0.009f32 * ear_ratio;
    let l_pts = [
        (cx - 0.10, cy),
        (cx - 0.08, cy - l_h),
        (cx - 0.06, cy - l_h),
        (cx - 0.04, cy),
        (cx - 0.06, cy + l_h),
        (cx - 0.08, cy + l_h),
    ];
    for (idx, (x, y)) in LEFT_EAR_INDICES.into_iter().zip(l_pts) {
        set_lm(&mut lm, idx, x, y, 0.0);
    }
    for idx in LEFT_IRIS_RING {
        set_lm(
            &mut lm,
            idx,
            cx - 0.07 + iris_dx * 0.06,
            cy + iris_dy * 0.06,
            0.0,
        );
    }
    set_lm(
        &mut lm,
        LEFT_IRIS_CENTER,
        cx - 0.07 + iris_dx * 0.06,
        cy + iris_dy * 0.06,
        0.0,
    );

    let r_h = 0.009f32 * ear_ratio;
    let r_pts = [
        (cx + 0.04, cy),
        (cx + 0.06, cy - r_h),
        (cx + 0.08, cy - r_h),
        (cx + 0.10, cy),
        (cx + 0.08, cy + r_h),
        (cx + 0.06, cy + r_h),
    ];
    for (idx, (x, y)) in RIGHT_EAR_INDICES.into_iter().zip(r_pts) {
        set_lm(&mut lm, idx, x, y, 0.0);
    }
    for idx in RIGHT_IRIS_RING {
        set_lm(
            &mut lm,
            idx,
            cx + 0.07 + iris_dx * 0.06,
            cy + iris_dy * 0.06,
            0.0,
        );
    }
    set_lm(
        &mut lm,
        RIGHT_IRIS_CENTER,
        cx + 0.07 + iris_dx * 0.06,
        cy + iris_dy * 0.06,
        0.0,
    );

    let pose_pts = [
        (cx, cy + 0.04),
        (cx, cy + 0.14),
        (cx - 0.10, cy),
        (cx + 0.10, cy),
        (cx - 0.05, cy + 0.09),
        (cx + 0.05, cy + 0.09),
    ];
    for (idx, (x, y)) in POSE_INDICES.into_iter().zip(pose_pts) {
        if idx != 33 && idx != 263 {
            set_lm(&mut lm, idx, x, y, 0.0);
        }
    }

    let transform = [
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 1.0, //
    ];

    LandmarkFrame {
        t_recv: t,
        capture_lag_ms: 4.0,
        face_found: true,
        landmarks: lm,
        transform: Some(transform),
    }
}

fn empty_face_frame(t: f64) -> LandmarkFrame {
    LandmarkFrame {
        t_recv: t,
        capture_lag_ms: 4.0,
        face_found: false,
        landmarks: Vec::new(),
        transform: None,
    }
}

fn make_target(id: &str, name: &str, rect: RectI32, ct: TargetControlType) -> ClickTarget {
    ClickTarget {
        id: id.to_owned(),
        name: name.to_owned(),
        control_type: ct,
        rect,
        is_risky: SafetyController::is_risky_name(name),
    }
}

#[test]
fn dwell_phases_drag_scroll_and_600ms_blink_suppression() {
    let mut dwell = DwellTracker::new();
    let cfg = ClickConfig {
        mode: "dwell+switch".to_owned(),
        dwell_ms: 900,
        cooldown_ms: 500,
        long_blink_ms: 600,
        double_blink: false,
        wink: false,
    };

    assert_eq!(dwell.phase(), DwellPhase::Idle);

    // First fixation tick enters Armed.
    assert!(dwell.update(1.00, 500.0, 400.0, true, &cfg).is_none());
    assert_eq!(dwell.phase(), DwellPhase::Armed);

    // Subsequent fixation ticks progress through Dwelling.
    assert!(dwell.update(1.45, 500.0, 400.0, true, &cfg).is_none());
    assert_eq!(dwell.phase(), DwellPhase::Dwelling);
    assert!((dwell.progress() - 0.5).abs() < 0.05);

    // Blink onset at 1.50 s triggers 600 ms suppression (until 2.10 s).
    dwell.suppress_blink(1.50);
    assert_eq!(dwell.phase(), DwellPhase::Idle);
    assert!(dwell.update(1.90, 500.0, 400.0, true, &cfg).is_none());
    assert_eq!(dwell.phase(), DwellPhase::Idle);
    assert!(dwell.update(2.09, 500.0, 400.0, true, &cfg).is_none());
    assert_eq!(dwell.phase(), DwellPhase::Idle);

    // After 600 ms suppression expires, dwell can arm -> dwell -> fire -> cooldown -> idle.
    assert!(dwell.update(2.11, 500.0, 400.0, true, &cfg).is_none());
    assert_eq!(dwell.phase(), DwellPhase::Armed);
    assert!(dwell.update(2.56, 500.0, 400.0, true, &cfg).is_none());
    assert_eq!(dwell.phase(), DwellPhase::Dwelling);

    let fired = dwell.update(3.01, 500.0, 400.0, true, &cfg);
    assert!(fired.is_some());
    assert_eq!(dwell.phase(), DwellPhase::Fire);

    // Cooldown lasts 500 ms.
    assert!(dwell.update(3.20, 500.0, 400.0, true, &cfg).is_none());
    assert_eq!(dwell.phase(), DwellPhase::Cooldown);
    assert!(dwell.update(3.52, 500.0, 400.0, true, &cfg).is_none());
    assert_eq!(dwell.phase(), DwellPhase::Idle);

    // Dwell drag 30 s safety timeout.
    dwell.start_drag(10.0);
    assert!(dwell.is_drag_active());
    assert!(!dwell.check_drag_timeout(39.9));
    assert!(dwell.check_drag_timeout(40.0));
    assert!(!dwell.is_drag_active());

    // Gaze scroll zones (top third up, middle deadzone, bottom third down).
    let mon = RectI32 {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let mut scroll_dwell = DwellTracker::new();
    let up = scroll_dwell.update_scroll(1.0, 100.0, mon, true, false);
    assert!(up.is_some_and(|n| n > 0));
    assert!(scroll_dwell
        .update_scroll(1.3, 540.0, mon, true, false)
        .is_none());
    let down = scroll_dwell.update_scroll(1.6, 980.0, mon, true, false);
    assert!(down.is_some_and(|n| n < 0));

    // Engine dwell drag end-to-end: first dwell MouseDown, second dwell MouseUp.
    let mut cfg_full = Config::default();
    cfg_full.click.dwell_ms = 400;
    cfg_full.click.cooldown_ms = 100;
    cfg_full.safety.confirm_risky = false;
    let mut engine = InteractionEngine::new(cfg_full);
    engine.set_model(Box::new(FixedGazeModel {
        x: 500.0,
        y: 500.0,
        conf: 0.95,
    }));
    engine.set_mode(InteractionMode::Drag, false);

    let mut sw = FakeSwitchSource::new();
    let mut el = FakeElementProvider::default();
    let sc = FakeScreenInfo::default();
    let mut inj = FakeInjector::new();

    // Establish fixation (>150ms) and trigger first dwell at ~0.60s.
    let mut t = 0.0;
    for _ in 0..45 {
        t += 0.016;
        let f = make_frame(t, 0.0, 0.0, 1.0);
        engine.tick(t, Some(&f), &mut sw, &mut el, &sc, &mut inj);
    }
    assert!(
        inj.actions.iter().any(|a| matches!(
            a,
            Action::MouseDown {
                button: MouseButton::Left
            }
        )),
        "first dwell in Drag mode must press MouseDown(Left): {:?}",
        inj.actions
    );
    assert!(engine.state().drag_active);

    // Move gaze to drop target and dwell again.
    engine.set_model(Box::new(FixedGazeModel {
        x: 800.0,
        y: 500.0,
        conf: 0.95,
    }));
    for _ in 0..50 {
        t += 0.016;
        let f = make_frame(t, 0.0, 0.0, 1.0);
        engine.tick(t, Some(&f), &mut sw, &mut el, &sc, &mut inj);
    }
    assert!(
        inj.actions.iter().any(|a| matches!(
            a,
            Action::MouseUp {
                button: MouseButton::Left
            }
        )),
        "second dwell in Drag mode must release MouseUp(Left)"
    );
    assert!(!engine.state().drag_active);
    assert_eq!(engine.state().mode, InteractionMode::Left);
}

#[test]
fn modes_oneshot_locked_and_1500ms_radial_menu_with_switch_nav() {
    let mut modes = ModeController::new();
    modes.set_mode(InteractionMode::Right, false);
    assert_eq!(modes.mode(), InteractionMode::Right);
    modes.consume_one_shot();
    assert_eq!(modes.mode(), InteractionMode::Left);

    modes.set_mode(InteractionMode::Double, true);
    modes.consume_one_shot();
    assert_eq!(modes.mode(), InteractionMode::Double);

    // 1500 ms empty-area dwell opens radial menu.
    assert!(!modes.update_empty_area_menu(0.0, 400.0, 400.0, true, false, false));
    assert!(!modes.update_empty_area_menu(1.40, 400.0, 400.0, true, false, false));
    assert!(modes.update_empty_area_menu(1.51, 400.0, 400.0, true, false, false));
    assert!(modes.menu_open());

    // Engine switch navigation inside radial menu: B cycles highlight, A selects.
    let mut cfg = Config::default();
    cfg.click.mode = "switch".to_owned();
    let mut engine = InteractionEngine::new(cfg);
    engine.set_model(Box::new(FixedGazeModel {
        x: 600.0,
        y: 400.0,
        conf: 0.95,
    }));
    let mut sw = FakeSwitchSource::new();
    let mut el = FakeElementProvider::default();
    let sc = FakeScreenInfo::default();
    let mut inj = FakeInjector::new();

    // Fixate on empty area for > 1.7 s (150ms I-DT + 1500ms empty dwell).
    let mut t = 0.0;
    for _ in 0..120 {
        t += 0.016;
        let f = make_frame(t, 0.0, 0.0, 1.0);
        engine.tick(t, Some(&f), &mut sw, &mut el, &sc, &mut inj);
    }
    assert!(engine.state().menu_open);
    assert_eq!(engine.state().freeze_reason, Some(FreezeReason::MenuOpen));
    assert_eq!(engine.state().menu_highlight, 0);

    // Tap B once -> menu_highlight = 1 (SelectorChoice::ModeRight), wait > double_tap_ms (350ms).
    t += 0.05;
    sw.queued.push(SwitchEvent {
        t,
        id: SwitchId::B,
        down: true,
    });
    engine.tick(t, None, &mut sw, &mut el, &sc, &mut inj);
    t += 0.08;
    sw.queued.push(SwitchEvent {
        t,
        id: SwitchId::B,
        down: false,
    });
    engine.tick(t, None, &mut sw, &mut el, &sc, &mut inj);
    t += 0.40;
    engine.tick(t, None, &mut sw, &mut el, &sc, &mut inj);
    assert_eq!(engine.state().menu_highlight, 1);
    assert_eq!(RADIAL_MENU_CHOICES[1], SelectorChoice::ModeRight);

    // Press A -> selects highlighted item (ModeRight) and closes menu.
    t += 0.05;
    sw.queued.push(SwitchEvent {
        t,
        id: SwitchId::A,
        down: true,
    });
    engine.tick(t, None, &mut sw, &mut el, &sc, &mut inj);
    t += 0.05;
    sw.queued.push(SwitchEvent {
        t,
        id: SwitchId::A,
        down: false,
    });
    engine.tick(t, None, &mut sw, &mut el, &sc, &mut inj);

    assert!(!engine.state().menu_open);
    assert_eq!(engine.state().mode, InteractionMode::Right);
}

#[test]
fn switches_presets_gestures_autorepeat_latch_maxhold_and_ab_chord() {
    // 1. All 4 presets / bindings helpers + auto-repeat ignore + debounce + min_press_ms.
    let one_btn = bindings_for_preset(SwitchPreset::OneButton, false);
    assert_eq!(one_btn.len(), 3);
    let mirrored = bindings_for_preset(SwitchPreset::MouseButtons, true);
    assert_eq!(mirrored.len(), 3);
    let action_cmd = bindings_for_preset(SwitchPreset::ActionCommand, true);
    assert_eq!(action_cmd.len(), 5);
    let dwell_mod = dwell_modifier_bindings(true);
    assert_eq!(dwell_mod.len(), 3);

    let mut cfg = Config::default();
    cfg.switches.bindings = mirrored;
    let mut rec = SwitchRecognizer::new();

    // Record 500 ms gaze buffer: (300, 200) at 1.00s, (900, 700) at 1.10s -> press at 1.10s latches ~100ms prior!
    rec.record_gaze(0.70, 100.0, 100.0, true);
    rec.record_gaze(1.00, 300.0, 200.0, true);
    rec.record_gaze(1.08, 700.0, 500.0, true);
    rec.record_gaze(1.10, 900.0, 700.0, true);

    // Press A + OS auto-repeat duplicate down: true -> only ONE MouseDown(Left)!
    let c1 = rec.process_events(
        1.10,
        &[
            SwitchEvent {
                t: 1.10,
                id: SwitchId::A,
                down: true,
            },
            SwitchEvent {
                t: 1.14,
                id: SwitchId::A,
                down: true,
            },
        ],
        &cfg.switches,
        500,
    );
    assert_eq!(
        c1,
        vec![SwitchCommand::Action(Action::MouseDown {
            button: MouseButton::Left
        })]
    );
    assert_eq!(rec.last_latched_gaze(), Some((300.0, 200.0)));

    // Debounce: bounce up within 10 ms (< 30 ms debounce) is ignored.
    let c_bounce = rec.process_events(
        1.11,
        &[SwitchEvent {
            t: 1.11,
            id: SwitchId::A,
            down: false,
        }],
        &cfg.switches,
        500,
    );
    assert!(c_bounce.is_empty());
    assert!(rec.is_switch_down(SwitchId::A));

    // Max-hold auto-release at max_hold_s = 60 s, then ignore until physical release.
    let c_max = rec.process_events(61.15, &[], &cfg.switches, 500);
    assert_eq!(c_max, vec![SwitchCommand::Action(Action::ReleaseAll)]);
    assert!(rec.take_max_hold_alert());
    assert!(rec.is_ignored_until_release(SwitchId::A));
    assert!(!rec.is_any_held());

    // Physical release clears ignored_until_release without extra MouseUp.
    let c_rel = rec.process_events(
        61.50,
        &[SwitchEvent {
            t: 61.50,
            id: SwitchId::A,
            down: false,
        }],
        &cfg.switches,
        500,
    );
    assert!(c_rel.is_empty());
    assert!(!rec.is_ignored_until_release(SwitchId::A));

    // min_press_ms check on OneButton tap.
    let mut one_cfg = Config::default();
    one_cfg.switches.preset = SwitchPreset::OneButton;
    one_cfg.switches.bindings = bindings_for_preset(SwitchPreset::OneButton, false);
    one_cfg.switches.min_press_ms = 60;
    one_cfg.switches.debounce_ms = 10;
    let mut rec_one = SwitchRecognizer::new();
    // Short 20 ms noise tap ignored.
    rec_one.process_events(
        1.00,
        &[SwitchEvent {
            t: 1.00,
            id: SwitchId::A,
            down: true,
        }],
        &one_cfg.switches,
        500,
    );
    rec_one.process_events(
        1.02,
        &[SwitchEvent {
            t: 1.02,
            id: SwitchId::A,
            down: false,
        }],
        &one_cfg.switches,
        500,
    );
    let after_short = rec_one.process_events(1.50, &[], &one_cfg.switches, 500);
    assert!(after_short.is_empty());

    // Valid 100 ms tap fires MouseCurrentClick after double_tap window.
    rec_one.process_events(
        2.00,
        &[SwitchEvent {
            t: 2.00,
            id: SwitchId::A,
            down: true,
        }],
        &one_cfg.switches,
        500,
    );
    rec_one.process_events(
        2.10,
        &[SwitchEvent {
            t: 2.10,
            id: SwitchId::A,
            down: false,
        }],
        &one_cfg.switches,
        500,
    );
    let after_tap = rec_one.process_events(2.50, &[], &one_cfg.switches, 500);
    assert_eq!(after_tap, vec![SwitchCommand::MouseCurrentClick]);

    // DoubleTap & LongPress on ActionCommand Switch B.
    let mut rec_ac = SwitchRecognizer::new();
    let ac_cfg = Config::default();
    rec_ac.process_events(
        1.00,
        &[SwitchEvent {
            t: 1.00,
            id: SwitchId::B,
            down: true,
        }],
        &ac_cfg.switches,
        500,
    );
    rec_ac.process_events(
        1.08,
        &[SwitchEvent {
            t: 1.08,
            id: SwitchId::B,
            down: false,
        }],
        &ac_cfg.switches,
        500,
    );
    rec_ac.process_events(
        1.20,
        &[SwitchEvent {
            t: 1.20,
            id: SwitchId::B,
            down: true,
        }],
        &ac_cfg.switches,
        500,
    );
    let dbl = rec_ac.process_events(
        1.28,
        &[SwitchEvent {
            t: 1.28,
            id: SwitchId::B,
            down: false,
        }],
        &ac_cfg.switches,
        500,
    );
    assert_eq!(dbl, vec![SwitchCommand::ToggleSnap]);

    // LongPress on B (>= 600 ms).
    rec_ac.process_events(
        3.00,
        &[SwitchEvent {
            t: 3.00,
            id: SwitchId::B,
            down: true,
        }],
        &ac_cfg.switches,
        500,
    );
    let lp = rec_ac.process_events(3.65, &[], &ac_cfg.switches, 500);
    assert_eq!(lp, vec![SwitchCommand::ToggleMenu]);

    // 2 s AB chord emits ReleaseAll + TogglePause and pauses engine, plus no-snap-mid-drag!
    let mut eng_cfg = Config::default();
    eng_cfg.safety.confirm_risky = false;
    let mut engine = InteractionEngine::new(eng_cfg);
    engine.set_model(Box::new(FixedGazeModel {
        x: 500.0,
        y: 500.0,
        conf: 0.95,
    }));
    let mut sw = FakeSwitchSource::new();
    let mut el = FakeElementProvider::default();
    el.targets.push(make_target(
        "btn1",
        "Item",
        RectI32 {
            x: 470,
            y: 470,
            width: 80,
            height: 60,
        },
        TargetControlType::Button,
    ));
    let sc = FakeScreenInfo::default();
    let mut inj = FakeInjector::new();

    // Establish fixation -> snaps to btn1.
    let mut t = 0.0;
    for _ in 0..15 {
        t += 0.016;
        let f = make_frame(t, 0.0, 0.0, 1.0);
        engine.tick(t, Some(&f), &mut sw, &mut el, &sc, &mut inj);
    }
    assert!(engine.state().snap_rect.is_some());

    // Hold Switch A down -> starts drag/hold, snap MUST clear mid-drag!
    t += 0.05;
    sw.queued.push(SwitchEvent {
        t,
        id: SwitchId::A,
        down: true,
    });
    let f = make_frame(t, 0.0, 0.0, 1.0);
    engine.tick(t, Some(&f), &mut sw, &mut el, &sc, &mut inj);
    assert!(engine.state().drag_active);
    assert!(
        engine.state().snap_rect.is_none(),
        "no snap allowed mid-drag"
    );

    // Press B as well and hold AB for 2 s -> ReleaseAll + Pause!
    t += 0.05;
    sw.queued.push(SwitchEvent {
        t,
        id: SwitchId::B,
        down: true,
    });
    let f2 = make_frame(t, 0.0, 0.0, 1.0);
    engine.tick(t, Some(&f2), &mut sw, &mut el, &sc, &mut inj);
    t += 2.05;
    let f3 = make_frame(t, 0.0, 0.0, 1.0);
    let out = engine.tick(t, Some(&f3), &mut sw, &mut el, &sc, &mut inj);
    assert!(engine.state().paused);
    assert!(!engine.state().drag_active);
    assert!(engine.state().held_buttons.is_empty());
    assert!(out.actions.contains(&Action::ReleaseAll));
}

#[test]
fn snap_fixation_only_scorer_and_sticky_hysteresis() {
    let mut scorer = SnapScorer::new();
    let cfg = SnapConfig {
        enabled: true,
        radius_px: 100,
        hysteresis: 1.5,
    };

    let t_other = make_target(
        "panel",
        "Container",
        RectI32 {
            x: 400,
            y: 400,
            width: 300,
            height: 200,
        },
        TargetControlType::Other,
    );
    let t_btn = make_target(
        "ok",
        "OK",
        RectI32 {
            x: 520,
            y: 480,
            width: 80,
            height: 40,
        },
        TargetControlType::Button,
    );
    let t_btn2 = make_target(
        "cancel",
        "Other",
        RectI32 {
            x: 640,
            y: 480,
            width: 80,
            height: 40,
        },
        TargetControlType::Button,
    );

    // Fixation gating rejects when not fixated.
    assert!(scorer
        .pick_best_if_fixated(550.0, 500.0, false, std::slice::from_ref(&t_btn), &cfg)
        .is_none());

    // Picks interactive Button over huge Other container.
    let candidates_a = [t_other, t_btn.clone()];
    let picked = scorer
        .pick_best_if_fixated(550.0, 500.0, true, &candidates_a, &cfg)
        .unwrap()
        .clone();
    assert_eq!(picked.id, "ok");

    // Sticky 1.5x hold: gaze moves 130 px from ok (between 100 and 150 px) while ok is still present.
    let candidates_b = [t_btn];
    let sticky = scorer
        .pick_best_if_fixated(600.0 + 130.0, 500.0, true, &candidates_b, &cfg)
        .unwrap()
        .clone();
    assert_eq!(sticky.id, "ok");

    // Hysteresis -20 bonus helps ok win against equally distant non-locked button.
    let s_ok = scorer.score_target(620.0, 500.0, &sticky, Some("ok"));
    let s_btn2 = scorer.score_target(620.0, 500.0, &t_btn2, Some("ok"));
    assert!(s_ok < s_btn2);
}

#[test]
fn keyboard_prediction_words_txt_bigrams_and_user_learning() {
    let mut predictor = WordPredictor::from_word_list(WORDS_TXT);

    let th = predictor.suggest("th", None);
    assert!(!th.is_empty() && th.len() <= 5);
    assert!(th.iter().all(|w| w.starts_with("th")));
    assert!(th.contains(&"the".to_owned()));

    // Bigram hint: after "thank", "" should prioritize "you".
    let after_thank = predictor.suggest("", Some("thank"));
    assert_eq!(after_thank.first().map(String::as_str), Some("you"));

    // Learning custom word boosts it into top-5.
    predictor.learn_word("gazedesk");
    predictor.learn_word("gazedesk");
    let custom = predictor.suggest("gaze", None);
    assert_eq!(custom.first().map(String::as_str), Some("gazedesk"));

    // Engine keyboard integration updates EngineState.keyboard_suggestions & emits Key actions.
    let mut engine = InteractionEngine::new(Config::default());
    engine.set_word_list(WORDS_TXT);
    engine.apply_selector_choice(SelectorChoice::ToggleKeyboard);
    assert!(engine.state().keyboard_open);

    let act1 = engine.handle_keyboard_key(&KeyboardKeyPayload {
        kind: "char".to_owned(),
        value: "t".to_owned(),
        modifiers: Vec::new(),
    });
    assert_eq!(
        act1,
        vec![Action::Key {
            combo: "text:t".to_owned()
        }]
    );
    let act2 = engine.handle_keyboard_key(&KeyboardKeyPayload {
        kind: "char".to_owned(),
        value: "h".to_owned(),
        modifiers: Vec::new(),
    });
    assert_eq!(
        act2,
        vec![Action::Key {
            combo: "text:h".to_owned()
        }]
    );
    assert!(!engine.state().keyboard_suggestions.is_empty());
    assert!(engine
        .state()
        .keyboard_suggestions
        .iter()
        .all(|w| w.starts_with("th")));

    let sug_actions = engine.handle_keyboard_key(&KeyboardKeyPayload {
        kind: "suggestion".to_owned(),
        value: "thanks".to_owned(),
        modifiers: Vec::new(),
    });
    assert_eq!(
        sug_actions,
        vec![
            Action::Key {
                combo: "Back".to_owned()
            },
            Action::Key {
                combo: "Back".to_owned()
            },
            Action::Key {
                combo: "text:thanks ".to_owned()
            }
        ]
    );
}

#[test]
fn safety_rate_limit_and_risky_target_confirmation() {
    let mut safety = SafetyController::new();
    for kw in [
        "Close Tab",
        "Delete File",
        "Remove Item",
        "Send Email",
        "Submit Form",
        "Uninstall App",
        "Format Disk",
        "Empty Trash",
    ] {
        assert!(SafetyController::is_risky_name(kw), "{kw} must be risky");
    }
    assert!(!SafetyController::is_risky_name("Save Draft"));

    assert!(safety.can_click(1.0));
    safety.record_click(1.0);
    assert!(safety.can_click(1.2));
    safety.record_click(1.2);
    assert!(safety.can_click(1.4));
    safety.record_click(1.4);
    // 4th click within 1 second blocked.
    assert!(!safety.can_click(1.6));
    // Allowed after 1 s window slides past 1.0.
    assert!(safety.can_click(2.05));

    // Engine risky confirmation via two-step dwell / switch press / confirm_risky.
    let mut cfg = Config::default();
    cfg.click.dwell_ms = 400;
    cfg.click.cooldown_ms = 100;
    cfg.safety.confirm_risky = true;
    let mut engine = InteractionEngine::new(cfg);
    engine.set_model(Box::new(FixedGazeModel {
        x: 500.0,
        y: 500.0,
        conf: 0.95,
    }));

    let mut sw = FakeSwitchSource::new();
    let mut el = FakeElementProvider::default();
    el.targets.push(make_target(
        "del_btn",
        "Delete File",
        RectI32 {
            x: 460,
            y: 470,
            width: 80,
            height: 60,
        },
        TargetControlType::Button,
    ));
    let sc = FakeScreenInfo::default();
    let mut inj = FakeInjector::new();

    // First dwell sets risky_pending without clicking!
    let mut t = 0.0;
    for _ in 0..45 {
        t += 0.016;
        let f = make_frame(t, 0.0, 0.0, 1.0);
        engine.tick(t, Some(&f), &mut sw, &mut el, &sc, &mut inj);
    }
    assert_eq!(engine.state().risky_pending.as_deref(), Some("Delete File"));
    assert!(!inj
        .actions
        .iter()
        .any(|a| matches!(a, Action::Click { .. })));

    // Confirming via confirm_risky(true) executes the pending click.
    let conf_acts = engine.confirm_risky(true);
    assert!(conf_acts.iter().any(|a| matches!(
        a,
        Action::Click {
            button: MouseButton::Left
        }
    )));
    assert!(engine.state().risky_pending.is_none());

    // Also verify second switch press confirms risky target!
    t += 1.5;
    sw.queued.push(SwitchEvent {
        t,
        id: SwitchId::A,
        down: true,
    });
    let f = make_frame(t, 0.0, 0.0, 1.0);
    engine.tick(t, Some(&f), &mut sw, &mut el, &sc, &mut inj);
    assert_eq!(engine.state().risky_pending.as_deref(), Some("Delete File"));

    t += 0.05;
    sw.queued.push(SwitchEvent {
        t,
        id: SwitchId::A,
        down: false,
    });
    let f = make_frame(t, 0.0, 0.0, 1.0);
    engine.tick(t, Some(&f), &mut sw, &mut el, &sc, &mut inj);

    t += 0.10;
    sw.queued.push(SwitchEvent {
        t,
        id: SwitchId::A,
        down: true,
    });
    let f = make_frame(t, 0.0, 0.0, 1.0);
    let second_out = engine.tick(t, Some(&f), &mut sw, &mut el, &sc, &mut inj);
    assert!(second_out.actions.iter().any(|a| matches!(
        a,
        Action::MouseDown {
            button: MouseButton::Left
        }
    )));
    assert!(engine.state().risky_pending.is_none());
}

#[test]
fn engine_cursor_modes_watchdog_offscreen_calibration_magnifier_and_undo() {
    let mut cfg = Config::default();
    cfg.safety.auto_pause_no_face_s = 3;
    let mut engine = InteractionEngine::new(cfg);
    engine.set_model(Box::new(FixedGazeModel {
        x: 600.0,
        y: 400.0,
        conf: 0.95,
    }));

    let mut sw = FakeSwitchSource::new();
    let mut el = FakeElementProvider::default();
    let sc = FakeScreenInfo::default();
    let mut inj = FakeInjector::new();

    // Physical mouse override freezes cursor for 2 s.
    inj.physical_moved = true;
    let f = make_frame(1.0, 0.0, 0.0, 1.0);
    engine.tick(1.0, Some(&f), &mut sw, &mut el, &sc, &mut inj);
    assert_eq!(engine.state().cursor_mode, CursorMode::Frozen);
    assert_eq!(
        engine.state().freeze_reason,
        Some(FreezeReason::PhysicalMouseOverride)
    );
    inj.physical_moved = false;
    let f2 = make_frame(3.1, 0.0, 0.0, 1.0);
    engine.tick(3.1, Some(&f2), &mut sw, &mut el, &sc, &mut inj);
    assert_eq!(engine.state().cursor_mode, CursorMode::Gaze);

    // Low confidence (< 0.2 for 300 ms) -> FreezeReason::LowConfidence.
    engine.set_model(Box::new(FixedGazeModel {
        x: 600.0,
        y: 400.0,
        conf: 0.1,
    }));
    let f3 = make_frame(3.2, 0.0, 0.0, 1.0);
    engine.tick(3.2, Some(&f3), &mut sw, &mut el, &sc, &mut inj);
    let f4 = make_frame(3.6, 0.0, 0.0, 1.0);
    engine.tick(3.6, Some(&f4), &mut sw, &mut el, &sc, &mut inj);
    assert_eq!(
        engine.state().freeze_reason,
        Some(FreezeReason::LowConfidence)
    );

    // Restore valid confidence, then frame watchdog: 500 ms -> WatchdogTimeout, 3 s -> auto-pause + ReleaseAll.
    engine.set_model(Box::new(FixedGazeModel {
        x: 600.0,
        y: 400.0,
        conf: 0.95,
    }));
    let f5 = make_frame(4.0, 0.0, 0.0, 1.0);
    engine.tick(4.0, Some(&f5), &mut sw, &mut el, &sc, &mut inj);
    assert!(engine.state().gaze_valid);

    engine.tick(4.6, None, &mut sw, &mut el, &sc, &mut inj);
    assert!(!engine.state().gaze_valid);
    assert_eq!(
        engine.state().freeze_reason,
        Some(FreezeReason::WatchdogTimeout)
    );

    let wd_out = engine.tick(7.1, None, &mut sw, &mut el, &sc, &mut inj);
    assert!(engine.state().paused);
    assert!(wd_out.actions.contains(&Action::ReleaseAll));

    // Resume and test far off-screen 2 s auto-pause.
    engine.resume();
    engine.set_model(Box::new(FixedGazeModel {
        x: 2500.0,
        y: 400.0,
        conf: 0.95,
    }));
    let f6 = make_frame(8.0, 0.0, 0.0, 1.0);
    engine.tick(8.0, Some(&f6), &mut sw, &mut el, &sc, &mut inj);
    assert!(!engine.state().paused);
    let f7 = make_frame(10.1, 0.0, 0.0, 1.0);
    let off_out = engine.tick(10.1, Some(&f7), &mut sw, &mut el, &sc, &mut inj);
    assert!(engine.state().paused);
    assert!(off_out.actions.contains(&Action::ReleaseAll));

    // Magnifier: 700 ms fixation with > 6 snap targets activates magnifier & unprojects clicks.
    engine.resume();
    engine.set_model(Box::new(FixedGazeModel {
        x: 500.0,
        y: 500.0,
        conf: 0.95,
    }));
    for i in 0..8 {
        el.targets.push(make_target(
            &format!("t{i}"),
            "Item",
            RectI32 {
                x: 470 + i * 5,
                y: 480,
                width: 24,
                height: 24,
            },
            TargetControlType::Button,
        ));
    }
    let mut t = 11.0;
    for _ in 0..60 {
        t += 0.016;
        let fr = make_frame(t, 0.0, 0.0, 1.0);
        engine.tick(t, Some(&fr), &mut sw, &mut el, &sc, &mut inj);
    }
    assert!(engine.state().magnifier_active);
    let bounds = engine.state().magnifier_bounds.unwrap();
    let unproj = engine
        .unproject_magnifier(f64::from(bounds.x + 40), f64::from(bounds.y + 60))
        .unwrap();
    assert_eq!(unproj, (bounds.x + 20, bounds.y + 30));
    let mag_acts = engine.magnifier_click(unproj.0, unproj.1);
    assert!(!engine.state().magnifier_active);
    assert!(mag_acts.iter().any(|a| matches!(
        a,
        Action::Click {
            button: MouseButton::Left
        }
    )));

    // undo_last: reversible click emits Ctrl+Z; empty history emits SystemAlert; drag emits ReleaseAll.
    assert_eq!(
        engine.undo_last(),
        vec![Action::Key {
            combo: "Ctrl+Z".to_owned()
        }]
    );
    while !engine.undo_last().is_empty() {}
    let alerts = engine.take_alerts();
    assert!(alerts.iter().any(|a| a.code == "UNDO_UNAVAILABLE"));

    // Calibration stepping through engine installs model & emits result.
    let mut cal_cfg = Config::default();
    cal_cfg.calibration.points = 4;
    cal_cfg.calibration.settle_ms = 50;
    cal_cfg.calibration.display_latency_ms = 0;
    cal_cfg.calibration.collect_ms = 100;
    let mut cal_eng = InteractionEngine::new(cal_cfg);
    let mon_rect = sc.primary_monitor().rect;
    let start_ev = cal_eng.start_calibration(mon_rect, 20.0);
    assert_eq!(start_ev.phase, CalibrationPhase::Reminder);
    let mut ct = 20.0;
    let mut saw_result = false;
    for step_idx in 0..600 {
        ct += 0.02;
        let dx = ((step_idx % 5) as f32 - 2.0) * 0.05;
        let dy = (((step_idx / 5) % 3) as f32 - 1.0) * 0.05;
        let fr = make_frame(ct, dx, dy, 1.0);
        let out = cal_eng.tick(ct, Some(&fr), &mut sw, &mut el, &sc, &mut inj);
        assert_eq!(
            cal_eng.state().freeze_reason,
            Some(FreezeReason::Calibration)
        );
        if out.calibration_result.is_some() {
            saw_result = true;
            break;
        }
    }
    assert!(saw_result);

    // Ensure no-face frames also auto-pause after auto_pause_no_face_s.
    let mut nf_eng = InteractionEngine::new(Config::default());
    nf_eng.tick(
        0.0,
        Some(&make_frame(0.0, 0.0, 0.0, 1.0)),
        &mut sw,
        &mut el,
        &sc,
        &mut inj,
    );
    nf_eng.tick(
        3.5,
        Some(&empty_face_frame(3.5)),
        &mut sw,
        &mut el,
        &sc,
        &mut inj,
    );
    assert!(nf_eng.state().paused);
}

#[test]
fn regression_offscreen_autopause_with_real_ridge_model_and_json_kind_check() {
    let fx = FeatureExtractor::new();
    let targets = [
        (-0.20f32, -0.15f32, 200.0, 150.0),
        (0.20f32, -0.15f32, 1720.0, 150.0),
        (-0.20f32, 0.15f32, 200.0, 930.0),
        (0.20f32, 0.15f32, 1720.0, 930.0),
        (0.00f32, 0.00f32, 960.0, 540.0),
    ];
    let samples: Vec<CalibrationSample> = targets
        .iter()
        .enumerate()
        .map(|(i, &(dx, dy, tx, ty))| {
            let fr = make_frame(i as f64 * 0.1, dx, dy, 1.0);
            let obs = fx.extract(&fr, None);
            CalibrationSample::unweighted(feature_vector_15(&obs).unwrap(), tx, ty)
        })
        .collect();

    let ridge = RidgeGazeModel::fit(&samples, 0.1).expect("fit ridge");
    let inter = InteractionRidgeModel::fit(&samples, 0.1).expect("fit interaction");
    let inter_json = inter.to_json().unwrap();
    assert!(
        RidgeGazeModel::from_json(&inter_json).is_err(),
        "RidgeGazeModel::from_json must reject non-ridge_poly2 kind tag"
    );

    let mut engine = InteractionEngine::new(Config::default());
    engine.set_model(Box::new(ridge));
    let exported = engine.export_model_json().expect("export model json");
    assert!(exported.contains("\"ridge_poly2\""));
    assert!(RidgeGazeModel::from_json(&exported).is_ok());

    let mut sw = FakeSwitchSource::new();
    let mut el = FakeElementProvider::default();
    let sc = FakeScreenInfo::default();
    let mut inj = FakeInjector::new();

    // Extreme iris offset pushes real RidgeGazeModel::predict_unclamped well beyond 120 px off-screen.
    let extreme_a = make_frame(1.0, 0.85, 0.0, 1.0);
    engine.tick(1.0, Some(&extreme_a), &mut sw, &mut el, &sc, &mut inj);
    assert!(!engine.state().paused);

    let extreme_b = make_frame(3.1, 0.85, 0.0, 1.0);
    let out = engine.tick(3.1, Some(&extreme_b), &mut sw, &mut el, &sc, &mut inj);
    assert!(
        engine.state().paused,
        "real RidgeGazeModel looking far off-screen for 2 s must auto-pause"
    );
    assert!(out.actions.contains(&Action::ReleaseAll));
}

#[test]
fn regression_dwell_drag_30s_timeout_survives_blink_and_physical_mouse_override() {
    let mut cfg = Config::default();
    cfg.click.dwell_ms = 400;
    cfg.click.cooldown_ms = 100;
    cfg.safety.confirm_risky = false;

    let mut engine = InteractionEngine::new(cfg);
    engine.set_model(Box::new(FixedGazeModel {
        x: 500.0,
        y: 500.0,
        conf: 0.95,
    }));
    engine.set_mode(InteractionMode::Drag, false);

    let mut sw = FakeSwitchSource::new();
    let mut el = FakeElementProvider::default();
    let sc = FakeScreenInfo::default();
    let mut inj = FakeInjector::new();

    // Seed blink baseline & trigger first dwell drag MouseDown around t ~ 0.6s.
    let mut t = 0.0;
    for _ in 0..45 {
        t += 0.016;
        let f = make_frame(t, 0.0, 0.0, 1.0);
        engine.tick(t, Some(&f), &mut sw, &mut el, &sc, &mut inj);
    }
    assert!(engine.state().drag_active);

    // Trigger PhysicalMouseOverride freeze (calls DwellTracker::reset()) and a Blink freeze (calls DwellTracker::suppress_blink()).
    t += 0.5;
    inj.physical_moved = true;
    let f_pm = make_frame(t, 0.0, 0.0, 1.0);
    engine.tick(t, Some(&f_pm), &mut sw, &mut el, &sc, &mut inj);
    assert_eq!(
        engine.state().freeze_reason,
        Some(FreezeReason::PhysicalMouseOverride)
    );
    inj.physical_moved = false;
    assert!(engine.state().drag_active);

    t += 2.2;
    let f_blink = make_frame(t, 0.0, 0.0, 0.25);
    engine.tick(t, Some(&f_blink), &mut sw, &mut el, &sc, &mut inj);
    assert_eq!(engine.state().freeze_reason, Some(FreezeReason::Blink));
    assert!(engine.state().drag_active);

    // Advance past 30 s from drag start while moving gaze (avoiding drop-dwell completion) -> 30 s timeout MUST fire!
    for step in 0..140 {
        t += 0.25;
        let gx = 400.0 + f64::from((step % 5) * 180);
        let gy = 400.0 + f64::from(((step / 5) % 3) * 150);
        engine.set_model(Box::new(FixedGazeModel {
            x: gx,
            y: gy,
            conf: 0.95,
        }));
        let f_ok = make_frame(t, 0.0, 0.0, 1.0);
        let out = engine.tick(t, Some(&f_ok), &mut sw, &mut el, &sc, &mut inj);
        if out.alerts.iter().any(|a| a.code == "DWELL_DRAG_TIMEOUT") {
            assert!(out.actions.contains(&Action::ReleaseAll));
            assert!(!engine.state().drag_active);
            return;
        }
    }
    panic!("30 s dwell drag timeout failed to fire after blink / physical mouse override");
}

#[test]
fn regression_mouse_current_up_releases_pressed_button_even_if_mode_changed() {
    let mut cfg = Config::default();
    cfg.safety.confirm_risky = false;
    let mut engine = InteractionEngine::new(cfg);
    engine.set_model(Box::new(FixedGazeModel {
        x: 500.0,
        y: 500.0,
        conf: 0.95,
    }));

    let mut sw = FakeSwitchSource::new();
    let mut el = FakeElementProvider::default();
    let sc = FakeScreenInfo::default();
    let mut inj = FakeInjector::new();

    // Press Switch A in Left mode -> MouseDown(Left).
    sw.queued.push(SwitchEvent {
        t: 1.0,
        id: SwitchId::A,
        down: true,
    });
    let f1 = make_frame(1.0, 0.0, 0.0, 1.0);
    let out1 = engine.tick(1.0, Some(&f1), &mut sw, &mut el, &sc, &mut inj);
    assert!(out1.actions.contains(&Action::MouseDown {
        button: MouseButton::Left
    }));
    assert_eq!(engine.state().held_buttons, vec![MouseButton::Left]);

    // Switch mode to Right while A is still physically held.
    engine.set_mode(InteractionMode::Right, false);

    // Release Switch A -> MUST release Left (not get stuck looking for Right)!
    sw.queued.push(SwitchEvent {
        t: 1.2,
        id: SwitchId::A,
        down: false,
    });
    let f2 = make_frame(1.2, 0.0, 0.0, 1.0);
    let out2 = engine.tick(1.2, Some(&f2), &mut sw, &mut el, &sc, &mut inj);
    assert!(out2.actions.contains(&Action::MouseUp {
        button: MouseButton::Left
    }));
    assert!(engine.state().held_buttons.is_empty());
    assert!(!engine.state().drag_active);
}

#[test]
fn regression_failed_calibration_serializes_finite_json_and_quick_correction_clears_drift() {
    let mut cal_cfg = Config::default();
    cal_cfg.calibration.points = 4;
    cal_cfg.calibration.settle_ms = 50;
    cal_cfg.calibration.display_latency_ms = 0;
    cal_cfg.calibration.collect_ms = 100;
    let mut engine = InteractionEngine::new(cal_cfg);

    let mut sw = FakeSwitchSource::new();
    let mut el = FakeElementProvider::default();
    let sc = FakeScreenInfo::default();
    let mut inj = FakeInjector::new();

    // Seed an open-eye EAR baseline first so closed-eye frames fail collection.
    engine.set_ear_baseline(Some([0.30, 0.30]));
    assert_eq!(engine.ear_baseline(), Some([0.30, 0.30]));

    let mon_rect = sc.primary_monitor().rect;
    engine.start_calibration(mon_rect, 1.0);

    let mut t = 1.0;
    let mut failed_res = None;
    for _ in 0..100 {
        t += 0.05;
        // All-blinks (ear_ratio = 0.2 -> eyes closed -> 0 valid frames collected).
        let fr = make_frame(t, 0.0, 0.0, 0.2);
        let out = engine.tick(t, Some(&fr), &mut sw, &mut el, &sc, &mut inj);
        if let Some(res) = out.calibration_result {
            failed_res = Some(res);
            break;
        }
    }
    let res = failed_res.expect("failed calibration must emit CalibrationResult");
    assert!(!res.passed);
    assert!(res.median_error_px.is_finite());
    let json = serde_json::to_string(&res).expect("serialize CalibrationResult");
    assert!(
        !json.contains("\"medianErrorPx\":null"),
        "failed calibration JSON must not contain null medianErrorPx: {json}"
    );

    // Quick correction resets drift_hint when completed.
    let mut qc_cfg = engine.config().clone();
    qc_cfg.calibration.collect_ms = 400;
    engine.update_config(qc_cfg);
    engine.start_quick_correction(mon_rect, t + 1.0);
    let mut qt = t + 1.0;
    let mut qc_passed = false;
    for _ in 0..80 {
        qt += 0.02;
        let fr = make_frame(qt, 0.0, 0.0, 1.0);
        let out = engine.tick(qt, Some(&fr), &mut sw, &mut el, &sc, &mut inj);
        if let Some(qres) = out.calibration_result {
            qc_passed = qres.passed;
            break;
        }
    }
    assert!(qc_passed);
    assert!(!engine.state().drift_hint);

    // MouseButtons preset triggers double-click freeze on repeated MouseDown within GetDoubleClickTime.
    let mut mb_cfg = Config::default();
    mb_cfg.switches.preset = SwitchPreset::MouseButtons;
    mb_cfg.switches.bindings = bindings_for_preset(SwitchPreset::MouseButtons, true);
    let mut rec = SwitchRecognizer::new();
    rec.process_events(
        10.0,
        &[SwitchEvent {
            t: 10.0,
            id: SwitchId::A,
            down: true,
        }],
        &mb_cfg.switches,
        500,
    );
    rec.process_events(
        10.08,
        &[SwitchEvent {
            t: 10.08,
            id: SwitchId::A,
            down: false,
        }],
        &mb_cfg.switches,
        500,
    );
    rec.process_events(
        10.20,
        &[SwitchEvent {
            t: 10.20,
            id: SwitchId::A,
            down: true,
        }],
        &mb_cfg.switches,
        500,
    );
    assert!(rec.double_click_freeze_until() > 10.20);
}

#[derive(Debug, Clone)]
enum PropStep {
    TickValidFrame {
        dt_ms: u16,
        x: i16,
        y: i16,
        conf_pct: u8,
        risky_target: bool,
    },
    TickNoFace {
        dt_ms: u16,
    },
    TickMissingFrame {
        dt_ms: u16,
    },
    SwitchEv {
        is_b: bool,
        down: bool,
    },
    DisconnectSwitch {
        is_b: bool,
    },
    ReconnectSwitch {
        is_b: bool,
    },
    Pause,
    Resume,
    PanicStop,
    PhysicalMouseMove,
    SetMode {
        mode_idx: u8,
        locked: bool,
    },
    Undo,
}

fn prop_step_strategy() -> impl Strategy<Value = PropStep> {
    prop_oneof![
        4 => (10u16..80u16, 100i16..1800i16, 100i16..980i16, 10u8..=100u8, any::<bool>()).prop_map(
            |(dt_ms, x, y, conf_pct, risky_target)| PropStep::TickValidFrame {
                dt_ms,
                x,
                y,
                conf_pct,
                risky_target,
            }
        ),
        1 => (20u16..1200u16).prop_map(|dt_ms| PropStep::TickNoFace { dt_ms }),
        1 => (20u16..1200u16).prop_map(|dt_ms| PropStep::TickMissingFrame { dt_ms }),
        3 => (any::<bool>(), any::<bool>()).prop_map(|(is_b, down)| PropStep::SwitchEv { is_b, down }),
        1 => any::<bool>().prop_map(|is_b| PropStep::DisconnectSwitch { is_b }),
        1 => any::<bool>().prop_map(|is_b| PropStep::ReconnectSwitch { is_b }),
        1 => Just(PropStep::Pause),
        1 => Just(PropStep::Resume),
        1 => Just(PropStep::PanicStop),
        1 => Just(PropStep::PhysicalMouseMove),
        1 => (0u8..6u8, any::<bool>()).prop_map(|(mode_idx, locked)| PropStep::SetMode { mode_idx, locked }),
        1 => Just(PropStep::Undo),
    ]
}

fn verify_and_apply_actions(
    actions: &[Action],
    os_held: &mut HashSet<MouseButton>,
    expect_released: bool,
) -> Result<(), TestCaseError> {
    for act in actions {
        match act {
            Action::MouseDown { button } => {
                prop_assert!(
                    !os_held.contains(button),
                    "contradictory duplicate MouseDown for {:?}: {:?}",
                    button,
                    actions
                );
                os_held.insert(*button);
            }
            Action::MouseUp { button } => {
                prop_assert!(
                    os_held.contains(button),
                    "orphaned MouseUp for {:?} when not held: {:?}",
                    button,
                    actions
                );
                os_held.remove(button);
            }
            Action::Click { button } => {
                prop_assert!(
                    !os_held.contains(button),
                    "contradictory Click({:?}) while button is held: {:?}",
                    button,
                    actions
                );
            }
            Action::DoubleClick => {
                prop_assert!(
                    !os_held.contains(&MouseButton::Left),
                    "contradictory DoubleClick while Left button is held: {:?}",
                    actions
                );
            }
            Action::ReleaseAll => {
                os_held.clear();
            }
            Action::Move { .. } | Action::Scroll { .. } | Action::Key { .. } => {}
        }
    }
    if expect_released {
        prop_assert!(
            os_held.is_empty(),
            "expected all buttons released, still held: {:?}",
            os_held
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn prop_release_all_and_no_contradictory_actions(
        preset_idx in 0u8..3u8,
        confirm_risky in any::<bool>(),
        steps in prop::collection::vec(prop_step_strategy(), 10..90),
    ) {
        let mut cfg = Config::default();
        cfg.switches.preset = match preset_idx {
            0 => SwitchPreset::OneButton,
            1 => SwitchPreset::MouseButtons,
            _ => SwitchPreset::ActionCommand,
        };
        cfg.switches.bindings = bindings_for_preset(cfg.switches.preset, true);
        cfg.switches.max_hold_s = 2;
        cfg.click.dwell_ms = 400;
        cfg.safety.confirm_risky = confirm_risky;

        let mut engine = InteractionEngine::new(cfg);
        let mut sw = FakeSwitchSource::new();
        let mut el = FakeElementProvider::default();
        let sc = FakeScreenInfo::default();
        let mut inj = FakeInjector::new();

        let mut os_held: HashSet<MouseButton> = HashSet::new();
        let mut t = 0.0f64;

        for step in steps {
            let mut must_be_released = false;
            let mut explicit_actions: Vec<Action> = Vec::new();
            let mut frame: Option<LandmarkFrame> = None;

            match step {
                PropStep::TickValidFrame { dt_ms, x, y, conf_pct, risky_target } => {
                    t += f64::from(dt_ms) / 1000.0;
                    engine.set_model(Box::new(FixedGazeModel {
                        x: f64::from(x),
                        y: f64::from(y),
                        conf: f32::from(conf_pct) / 100.0,
                    }));
                    el.targets.clear();
                    if risky_target {
                        el.targets.push(make_target(
                            "risky",
                            "Delete",
                            RectI32 { x: i32::from(x) - 30, y: i32::from(y) - 20, width: 60, height: 40 },
                            TargetControlType::Button,
                        ));
                    } else {
                        el.targets.push(make_target(
                            "safe",
                            "Open",
                            RectI32 { x: i32::from(x) - 30, y: i32::from(y) - 20, width: 60, height: 40 },
                            TargetControlType::Button,
                        ));
                    }
                    frame = Some(make_frame(t, 0.0, 0.0, 1.0));
                }
                PropStep::TickNoFace { dt_ms } => {
                    t += f64::from(dt_ms) / 1000.0;
                    frame = Some(empty_face_frame(t));
                }
                PropStep::TickMissingFrame { dt_ms } => {
                    t += f64::from(dt_ms) / 1000.0;
                }
                PropStep::SwitchEv { is_b, down } => {
                    t += 0.02;
                    sw.queued.push(SwitchEvent {
                        t,
                        id: if is_b { SwitchId::B } else { SwitchId::A },
                        down,
                    });
                }
                PropStep::DisconnectSwitch { is_b } => {
                    t += 0.02;
                    if is_b {
                        sw.b_connected = false;
                    } else {
                        sw.a_connected = false;
                    }
                    must_be_released = true;
                }
                PropStep::ReconnectSwitch { is_b } => {
                    t += 0.02;
                    if is_b {
                        sw.b_connected = true;
                    } else {
                        sw.a_connected = true;
                    }
                }
                PropStep::Pause => {
                    explicit_actions = engine.pause();
                    must_be_released = true;
                }
                PropStep::Resume => {
                    engine.resume();
                }
                PropStep::PanicStop => {
                    explicit_actions = engine.panic_stop();
                    must_be_released = true;
                }
                PropStep::PhysicalMouseMove => {
                    t += 0.02;
                    inj.physical_moved = true;
                }
                PropStep::SetMode { mode_idx, locked } => {
                    let mode = match mode_idx % 6 {
                        0 => InteractionMode::Left,
                        1 => InteractionMode::Right,
                        2 => InteractionMode::Double,
                        3 => InteractionMode::Middle,
                        4 => InteractionMode::Drag,
                        _ => InteractionMode::Scroll,
                    };
                    engine.set_mode(mode, locked);
                }
                PropStep::Undo => {
                    explicit_actions = engine.undo_last();
                }
            }

            if !explicit_actions.is_empty() {
                verify_and_apply_actions(&explicit_actions, &mut os_held, must_be_released)?;
            }

            let out = engine.tick(t, frame.as_ref(), &mut sw, &mut el, &sc, &mut inj);
            inj.physical_moved = false;

            if engine.state().paused {
                must_be_released = true;
            }
            verify_and_apply_actions(&out.actions, &mut os_held, must_be_released)?;

            let engine_held: HashSet<MouseButton> =
                engine.state().held_buttons.iter().copied().collect();
            prop_assert_eq!(&engine_held, &os_held, "EngineState.held_buttons diverged from OS injector state");
            if engine.state().paused {
                prop_assert!(!engine.state().drag_active);
                prop_assert!(os_held.is_empty());
            }
        }

        // Final panic stop guarantees clean ReleaseAll.
        let final_stop = engine.panic_stop();
        verify_and_apply_actions(&final_stop, &mut os_held, true)?;
        prop_assert!(engine.state().held_buttons.is_empty());
    }
}
