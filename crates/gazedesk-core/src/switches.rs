use std::collections::VecDeque;

use crate::config::{SwitchBinding, SwitchGesture, SwitchPreset, SwitchTarget, SwitchesConfig};
use crate::types::{Action, MouseButton, SwitchEvent, SwitchId};

const GAZE_RING_BUFFER_S: f64 = 0.500;
const MAX_GAZE_RING_SAMPLES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchCommand {
    Action(Action),
    MouseCurrentDown,
    MouseCurrentUp,
    MouseCurrentClick,
    MouseDragToggle,
    DwellModifierActive(bool),
    TogglePause,
    CycleModeNext,
    CycleModePrev,
    ToggleSnap,
    ToggleMenu,
    ToggleKeyboard,
    OpenMagnifier,
    QuickCorrection,
    Undo,
}

#[must_use]
pub fn bindings_for_preset(preset: SwitchPreset, has_b: bool) -> Vec<SwitchBinding> {
    match preset {
        SwitchPreset::OneButton => vec![
            SwitchBinding {
                switch: SwitchTarget::A,
                gesture: SwitchGesture::Tap,
                action: "mouse.current".to_owned(),
            },
            SwitchBinding {
                switch: SwitchTarget::A,
                gesture: SwitchGesture::DoubleTap,
                action: "mode.next".to_owned(),
            },
            SwitchBinding {
                switch: SwitchTarget::A,
                gesture: SwitchGesture::LongPress,
                action: "menu.open".to_owned(),
            },
        ],
        SwitchPreset::MouseButtons => {
            if has_b {
                vec![
                    SwitchBinding {
                        switch: SwitchTarget::A,
                        gesture: SwitchGesture::Press,
                        action: "mouse.left".to_owned(),
                    },
                    SwitchBinding {
                        switch: SwitchTarget::B,
                        gesture: SwitchGesture::Press,
                        action: "mouse.right".to_owned(),
                    },
                    SwitchBinding {
                        switch: SwitchTarget::AB,
                        gesture: SwitchGesture::Chord,
                        action: "app.pause".to_owned(),
                    },
                ]
            } else {
                vec![SwitchBinding {
                    switch: SwitchTarget::A,
                    gesture: SwitchGesture::Press,
                    action: "mouse.left".to_owned(),
                }]
            }
        }
        SwitchPreset::ActionCommand => {
            if has_b {
                vec![
                    SwitchBinding {
                        switch: SwitchTarget::A,
                        gesture: SwitchGesture::Press,
                        action: "mouse.current".to_owned(),
                    },
                    SwitchBinding {
                        switch: SwitchTarget::B,
                        gesture: SwitchGesture::Tap,
                        action: "mode.next".to_owned(),
                    },
                    SwitchBinding {
                        switch: SwitchTarget::B,
                        gesture: SwitchGesture::LongPress,
                        action: "menu.open".to_owned(),
                    },
                    SwitchBinding {
                        switch: SwitchTarget::B,
                        gesture: SwitchGesture::DoubleTap,
                        action: "snap.toggle".to_owned(),
                    },
                    SwitchBinding {
                        switch: SwitchTarget::AB,
                        gesture: SwitchGesture::Chord,
                        action: "app.pause".to_owned(),
                    },
                ]
            } else {
                vec![SwitchBinding {
                    switch: SwitchTarget::A,
                    gesture: SwitchGesture::Press,
                    action: "mouse.current".to_owned(),
                }]
            }
        }
        SwitchPreset::Custom => Vec::new(),
    }
}

#[must_use]
pub fn dwell_modifier_bindings(has_b: bool) -> Vec<SwitchBinding> {
    if has_b {
        vec![
            SwitchBinding {
                switch: SwitchTarget::A,
                gesture: SwitchGesture::Hold,
                action: "dwell.modifier".to_owned(),
            },
            SwitchBinding {
                switch: SwitchTarget::B,
                gesture: SwitchGesture::Tap,
                action: "mode.next".to_owned(),
            },
            SwitchBinding {
                switch: SwitchTarget::AB,
                gesture: SwitchGesture::Chord,
                action: "app.pause".to_owned(),
            },
        ]
    } else {
        vec![SwitchBinding {
            switch: SwitchTarget::A,
            gesture: SwitchGesture::Hold,
            action: "dwell.modifier".to_owned(),
        }]
    }
}

#[derive(Debug, Clone, Default)]
struct PerSwitchState {
    is_down: bool,
    down_t: f64,
    last_edge_t: Option<f64>,
    press_fired: bool,
    hold_fired: bool,
    long_press_fired: bool,
    consumed_by_chord: bool,
    ignored_until_release: bool,
    pending_tap_release_t: Option<f64>,
    last_click_t: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct SwitchRecognizer {
    any_held: bool,
    a: PerSwitchState,
    b: PerSwitchState,
    both_down_since: Option<f64>,
    chord_fired: bool,
    gaze_buffer: VecDeque<(f64, f64, f64)>,
    last_latched_gaze: Option<(f64, f64)>,
    double_click_freeze_until: f64,
    max_hold_triggered_alert: bool,
}

impl SwitchRecognizer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_gaze(&mut self, t: f64, x: f64, y: f64, valid: bool) {
        if !t.is_finite() || !x.is_finite() || !y.is_finite() || !valid {
            return;
        }
        if let Some(&(back_t, _, _)) = self.gaze_buffer.back() {
            if t < back_t {
                self.gaze_buffer.clear();
            }
        }
        self.gaze_buffer.push_back((t, x, y));
        while self.gaze_buffer.len() > MAX_GAZE_RING_SAMPLES {
            self.gaze_buffer.pop_front();
        }
        while let Some(&(front_t, _, _)) = self.gaze_buffer.front() {
            if t - front_t > GAZE_RING_BUFFER_S + 1e-9 {
                self.gaze_buffer.pop_front();
            } else {
                break;
            }
        }
    }

    fn latch_gaze_for_press(&mut self, press_t: f64, latch_ms: u32) -> Option<(f64, f64)> {
        let target_t = press_t - (f64::from(latch_ms) / 1000.0);
        let found = self
            .gaze_buffer
            .iter()
            .filter(|&&(t, _, _)| t <= press_t + 1e-9)
            .min_by(|a, b| {
                let da = (a.0 - target_t).abs();
                let db = (b.0 - target_t).abs();
                da.total_cmp(&db).then_with(|| a.0.total_cmp(&b.0))
            })
            .map(|&(_, x, y)| (x, y));
        if found.is_some() {
            self.last_latched_gaze = found;
        }
        found
    }

    #[must_use]
    pub fn last_latched_gaze(&self) -> Option<(f64, f64)> {
        self.last_latched_gaze
    }

    #[must_use]
    pub fn double_click_freeze_until(&self) -> f64 {
        self.double_click_freeze_until
    }

    pub fn take_max_hold_alert(&mut self) -> bool {
        let v = self.max_hold_triggered_alert;
        self.max_hold_triggered_alert = false;
        v
    }

    #[must_use]
    pub fn is_switch_down(&self, id: SwitchId) -> bool {
        match id {
            SwitchId::A => self.a.is_down,
            SwitchId::B => self.b.is_down,
        }
    }

    #[must_use]
    pub fn is_ignored_until_release(&self, id: SwitchId) -> bool {
        match id {
            SwitchId::A => self.a.ignored_until_release,
            SwitchId::B => self.b.ignored_until_release,
        }
    }

    pub fn process_events(
        &mut self,
        now: f64,
        events: &[SwitchEvent],
        cfg: &SwitchesConfig,
        double_click_time_ms: u32,
    ) -> Vec<SwitchCommand> {
        if !now.is_finite() {
            return Vec::new();
        }

        let mut cmds = Vec::new();
        let debounce_s = f64::from(cfg.debounce_ms) / 1000.0;
        let min_press_s = f64::from(cfg.min_press_ms) / 1000.0;
        let tap_max_s = f64::from(cfg.tap_max_ms.max(50)) / 1000.0;
        let long_press_s = f64::from(cfg.long_press_ms.max(100)) / 1000.0;
        let double_tap_s = f64::from(cfg.double_tap_ms.max(50)) / 1000.0;
        let chord_s = f64::from(cfg.chord_ms.max(100)) / 1000.0;
        let max_hold_s = f64::from(cfg.max_hold_s.clamp(1, 600));
        let dbl_click_s = f64::from(double_click_time_ms.max(100)) / 1000.0;

        for &ev in events {
            if !ev.t.is_finite() {
                continue;
            }
            let target = match ev.id {
                SwitchId::A => SwitchTarget::A,
                SwitchId::B => SwitchTarget::B,
            };

            let st = match ev.id {
                SwitchId::A => &mut self.a,
                SwitchId::B => &mut self.b,
            };

            // Ignore OS auto-repeat (duplicate down: true while already down) or redundant up.
            if ev.down == st.is_down {
                continue;
            }

            // Debounce window.
            if let Some(prev_edge) = st.last_edge_t {
                if (ev.t - prev_edge) < debounce_s - 1e-9 {
                    continue;
                }
            }
            st.last_edge_t = Some(ev.t);

            if ev.down {
                st.is_down = true;
                st.down_t = ev.t;
                st.press_fired = false;
                st.hold_fired = false;
                st.long_press_fired = false;
                st.consumed_by_chord = false;

                if st.ignored_until_release {
                    continue;
                }

                // 100 ms pre-press gaze latch on switch press.
                self.latch_gaze_for_press(ev.t, cfg.latch_ms);

                // Refresh chord timer if both A and B are now down.
                if self.a.is_down
                    && self.b.is_down
                    && !self.a.ignored_until_release
                    && !self.b.ignored_until_release
                {
                    self.both_down_since = Some(ev.t);
                    self.chord_fired = false;
                }

                // Fire immediate Press (or Hold when no Tap/DoubleTap exists) if min_press_ms == 0.
                if cfg.min_press_ms == 0 {
                    if let Some(binding) = find_binding(cfg, target, SwitchGesture::Press) {
                        let st = match ev.id {
                            SwitchId::A => &mut self.a,
                            SwitchId::B => &mut self.b,
                        };
                        st.press_fired = true;
                        let cmd = map_action(&binding.action, Phase::Down);
                        if matches!(
                            cmd,
                            SwitchCommand::MouseCurrentDown
                                | SwitchCommand::Action(Action::MouseDown { .. })
                        ) {
                            self.any_held = true;
                        }
                        if matches!(cmd, SwitchCommand::Action(Action::DoubleClick)) {
                            self.double_click_freeze_until =
                                self.double_click_freeze_until.max(ev.t + dbl_click_s);
                        }
                        if matches!(
                            cmd,
                            SwitchCommand::MouseCurrentDown | SwitchCommand::MouseCurrentClick
                        ) {
                            let st = match ev.id {
                                SwitchId::A => &mut self.a,
                                SwitchId::B => &mut self.b,
                            };
                            if let Some(prev_click) = st.last_click_t {
                                if ev.t - prev_click <= dbl_click_s {
                                    self.double_click_freeze_until =
                                        self.double_click_freeze_until.max(ev.t + dbl_click_s);
                                }
                            }
                            st.last_click_t = Some(ev.t);
                        }
                        cmds.push(cmd);
                    } else if find_binding(cfg, target, SwitchGesture::Hold).is_some()
                        && find_binding(cfg, target, SwitchGesture::Tap).is_none()
                        && find_binding(cfg, target, SwitchGesture::DoubleTap).is_none()
                    {
                        let binding = find_binding(cfg, target, SwitchGesture::Hold).unwrap();
                        let st = match ev.id {
                            SwitchId::A => &mut self.a,
                            SwitchId::B => &mut self.b,
                        };
                        st.hold_fired = true;
                        let cmd = map_action(&binding.action, Phase::Down);
                        if matches!(
                            cmd,
                            SwitchCommand::MouseCurrentDown
                                | SwitchCommand::Action(Action::MouseDown { .. })
                        ) {
                            self.any_held = true;
                        }
                        cmds.push(cmd);
                    }
                }
            } else {
                // Physical release.
                st.is_down = false;
                self.both_down_since = None;

                if st.ignored_until_release {
                    st.ignored_until_release = false;
                    st.press_fired = false;
                    st.hold_fired = false;
                    st.long_press_fired = false;
                    st.consumed_by_chord = false;
                    continue;
                }

                let was_press_fired = st.press_fired;
                let was_hold_fired = st.hold_fired;
                let was_long_press_fired = st.long_press_fired;
                let was_chord = st.consumed_by_chord;
                let hold_dur = (ev.t - st.down_t).max(0.0);

                st.press_fired = false;
                st.hold_fired = false;
                st.long_press_fired = false;
                st.consumed_by_chord = false;

                if was_chord {
                    continue;
                }

                if was_press_fired {
                    if let Some(binding) = find_binding(cfg, target, SwitchGesture::Press) {
                        let cmd = map_action(&binding.action, Phase::Up);
                        if matches!(
                            cmd,
                            SwitchCommand::MouseCurrentUp
                                | SwitchCommand::Action(Action::MouseUp { .. })
                        ) {
                            cmds.push(cmd);
                        }
                    }
                    self.recompute_any_held();
                    continue;
                }

                if was_hold_fired {
                    if let Some(binding) = find_binding(cfg, target, SwitchGesture::Hold) {
                        let cmd = map_action(&binding.action, Phase::Up);
                        if matches!(
                            cmd,
                            SwitchCommand::MouseCurrentUp
                                | SwitchCommand::Action(Action::MouseUp { .. })
                                | SwitchCommand::DwellModifierActive(false)
                        ) {
                            cmds.push(cmd);
                        }
                    }
                    self.recompute_any_held();
                    continue;
                }

                if was_long_press_fired {
                    continue;
                }

                // Check min_press_ms & tap_max_ms for Tap / DoubleTap.
                if hold_dur >= min_press_s && hold_dur <= tap_max_s {
                    let has_tap = find_binding(cfg, target, SwitchGesture::Tap).is_some();
                    let has_dbl = find_binding(cfg, target, SwitchGesture::DoubleTap).is_some();

                    if has_dbl {
                        let st = match ev.id {
                            SwitchId::A => &mut self.a,
                            SwitchId::B => &mut self.b,
                        };
                        if let Some(prev_rel) = st.pending_tap_release_t {
                            if ev.t - prev_rel <= double_tap_s {
                                st.pending_tap_release_t = None;
                                if let Some(b) = find_binding(cfg, target, SwitchGesture::DoubleTap)
                                {
                                    self.double_click_freeze_until =
                                        self.double_click_freeze_until.max(ev.t + dbl_click_s);
                                    cmds.push(map_action(&b.action, Phase::Discrete));
                                }
                                continue;
                            }
                        }
                        st.pending_tap_release_t = Some(ev.t);
                    } else if has_tap {
                        if let Some(b) = find_binding(cfg, target, SwitchGesture::Tap) {
                            let st = match ev.id {
                                SwitchId::A => &mut self.a,
                                SwitchId::B => &mut self.b,
                            };
                            if let Some(prev_click) = st.last_click_t {
                                if ev.t - prev_click <= dbl_click_s {
                                    self.double_click_freeze_until =
                                        self.double_click_freeze_until.max(ev.t + dbl_click_s);
                                }
                            }
                            st.last_click_t = Some(ev.t);
                            let cmd = map_action(&b.action, Phase::Discrete);
                            if matches!(cmd, SwitchCommand::Action(Action::DoubleClick)) {
                                self.double_click_freeze_until =
                                    self.double_click_freeze_until.max(ev.t + dbl_click_s);
                            }
                            cmds.push(cmd);
                        }
                    }
                }
            }
        }

        // Check delayed Press / Hold when min_press_ms > 0 or Hold coexists with Tap.
        let both_active_no_chord = self.a.is_down && self.b.is_down && !self.chord_fired;
        for (id, target) in [
            (SwitchId::A, SwitchTarget::A),
            (SwitchId::B, SwitchTarget::B),
        ] {
            let st = match id {
                SwitchId::A => &mut self.a,
                SwitchId::B => &mut self.b,
            };
            if !st.is_down || st.ignored_until_release || st.consumed_by_chord {
                continue;
            }
            let held_dur = (now - st.down_t).max(0.0);

            // Max-hold auto-release safety check.
            if held_dur >= max_hold_s {
                st.ignored_until_release = true;
                st.press_fired = false;
                st.hold_fired = false;
                st.long_press_fired = false;
                st.pending_tap_release_t = None;
                self.any_held = false;
                self.max_hold_triggered_alert = true;
                cmds.push(SwitchCommand::Action(Action::ReleaseAll));
                continue;
            }

            if !st.press_fired && held_dur >= min_press_s {
                if let Some(binding) = find_binding(cfg, target, SwitchGesture::Press) {
                    st.press_fired = true;
                    let cmd = map_action(&binding.action, Phase::Down);
                    if matches!(
                        cmd,
                        SwitchCommand::MouseCurrentDown
                            | SwitchCommand::Action(Action::MouseDown { .. })
                    ) {
                        self.any_held = true;
                    }
                    cmds.push(cmd);
                    continue;
                }
            }

            if !st.hold_fired {
                if let Some(binding) = find_binding(cfg, target, SwitchGesture::Hold) {
                    let has_tap = find_binding(cfg, target, SwitchGesture::Tap).is_some()
                        || find_binding(cfg, target, SwitchGesture::DoubleTap).is_some();
                    let threshold = if has_tap {
                        tap_max_s.max(min_press_s)
                    } else {
                        min_press_s
                    };
                    if held_dur >= threshold {
                        st.hold_fired = true;
                        let cmd = map_action(&binding.action, Phase::Down);
                        if matches!(
                            cmd,
                            SwitchCommand::MouseCurrentDown
                                | SwitchCommand::Action(Action::MouseDown { .. })
                        ) {
                            self.any_held = true;
                        }
                        cmds.push(cmd);
                    }
                }
            }

            if !st.long_press_fired
                && !st.press_fired
                && !both_active_no_chord
                && held_dur >= long_press_s
            {
                if let Some(binding) = find_binding(cfg, target, SwitchGesture::LongPress) {
                    st.long_press_fired = true;
                    st.pending_tap_release_t = None;
                    cmds.push(map_action(&binding.action, Phase::Discrete));
                }
            }
        }

        // Check AB Chord (default 2000 ms).
        if let Some(since) = self.both_down_since {
            if !self.chord_fired
                && self.a.is_down
                && self.b.is_down
                && !self.a.ignored_until_release
                && !self.b.ignored_until_release
                && (now - since) >= chord_s
            {
                if let Some(binding) = find_binding(cfg, SwitchTarget::AB, SwitchGesture::Chord) {
                    self.chord_fired = true;
                    self.a.consumed_by_chord = true;
                    self.b.consumed_by_chord = true;
                    self.a.pending_tap_release_t = None;
                    self.b.pending_tap_release_t = None;
                    if self.any_held || self.a.press_fired || self.b.press_fired {
                        self.a.press_fired = false;
                        self.b.press_fired = false;
                        self.a.hold_fired = false;
                        self.b.hold_fired = false;
                        self.any_held = false;
                        cmds.push(SwitchCommand::Action(Action::ReleaseAll));
                    }
                    cmds.push(map_action(&binding.action, Phase::Discrete));
                }
            }
        }

        // Flush expired pending single taps when DoubleTap window elapses.
        for (id, target) in [
            (SwitchId::A, SwitchTarget::A),
            (SwitchId::B, SwitchTarget::B),
        ] {
            let st = match id {
                SwitchId::A => &mut self.a,
                SwitchId::B => &mut self.b,
            };
            if !st.is_down {
                if let Some(rel_t) = st.pending_tap_release_t {
                    if now - rel_t >= double_tap_s {
                        st.pending_tap_release_t = None;
                        if let Some(b) = find_binding(cfg, target, SwitchGesture::Tap) {
                            cmds.push(map_action(&b.action, Phase::Discrete));
                        }
                    }
                }
            }
        }

        self.recompute_any_held();
        cmds
    }

    fn recompute_any_held(&mut self) {
        self.any_held =
            self.a.press_fired || self.b.press_fired || self.a.hold_fired || self.b.hold_fired;
    }

    pub fn release_all(&mut self) {
        self.any_held = false;
        self.a.press_fired = false;
        self.a.hold_fired = false;
        self.a.long_press_fired = false;
        self.a.pending_tap_release_t = None;
        if self.a.is_down {
            self.a.ignored_until_release = true;
        }
        self.b.press_fired = false;
        self.b.hold_fired = false;
        self.b.long_press_fired = false;
        self.b.pending_tap_release_t = None;
        if self.b.is_down {
            self.b.ignored_until_release = true;
        }
        self.both_down_since = None;
        self.chord_fired = false;
    }

    #[must_use]
    pub fn is_any_held(&self) -> bool {
        self.any_held
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Down,
    Up,
    Discrete,
}

fn find_binding(
    cfg: &SwitchesConfig,
    target: SwitchTarget,
    gesture: SwitchGesture,
) -> Option<&SwitchBinding> {
    cfg.bindings
        .iter()
        .find(|b| b.switch == target && b.gesture == gesture)
}

fn map_action(action: &str, phase: Phase) -> SwitchCommand {
    match (action, phase) {
        ("mouse.current", Phase::Down) => SwitchCommand::MouseCurrentDown,
        ("mouse.current", Phase::Up) => SwitchCommand::MouseCurrentUp,
        ("mouse.current", Phase::Discrete) => SwitchCommand::MouseCurrentClick,

        ("mouse.left", Phase::Down) => SwitchCommand::Action(Action::MouseDown {
            button: MouseButton::Left,
        }),
        ("mouse.left", Phase::Up) => SwitchCommand::Action(Action::MouseUp {
            button: MouseButton::Left,
        }),
        ("mouse.left", Phase::Discrete) => SwitchCommand::Action(Action::Click {
            button: MouseButton::Left,
        }),

        ("mouse.right", Phase::Down) => SwitchCommand::Action(Action::MouseDown {
            button: MouseButton::Right,
        }),
        ("mouse.right", Phase::Up) => SwitchCommand::Action(Action::MouseUp {
            button: MouseButton::Right,
        }),
        ("mouse.right", Phase::Discrete) => SwitchCommand::Action(Action::Click {
            button: MouseButton::Right,
        }),

        ("mouse.middle", Phase::Down) => SwitchCommand::Action(Action::MouseDown {
            button: MouseButton::Middle,
        }),
        ("mouse.middle", Phase::Up) => SwitchCommand::Action(Action::MouseUp {
            button: MouseButton::Middle,
        }),
        ("mouse.middle", Phase::Discrete) => SwitchCommand::Action(Action::Click {
            button: MouseButton::Middle,
        }),

        ("mouse.double", Phase::Down | Phase::Discrete) => {
            SwitchCommand::Action(Action::DoubleClick)
        }
        ("mouse.double", Phase::Up) => SwitchCommand::Action(Action::Move { x: 0, y: 0 }),

        ("mouse.drag", Phase::Down | Phase::Discrete) => SwitchCommand::MouseDragToggle,
        ("mouse.drag", Phase::Up) => SwitchCommand::Action(Action::Move { x: 0, y: 0 }),

        ("dwell.modifier", Phase::Down) => SwitchCommand::DwellModifierActive(true),
        ("dwell.modifier", Phase::Up) => SwitchCommand::DwellModifierActive(false),
        ("dwell.modifier", Phase::Discrete) => SwitchCommand::DwellModifierActive(true),

        ("app.pause", _) => SwitchCommand::TogglePause,
        ("mode.next", _) => SwitchCommand::CycleModeNext,
        ("mode.prev", _) => SwitchCommand::CycleModePrev,
        ("snap.toggle", _) => SwitchCommand::ToggleSnap,
        ("menu.open", _) => SwitchCommand::ToggleMenu,
        ("keyboard.toggle", _) => SwitchCommand::ToggleKeyboard,
        ("magnifier.open", _) => SwitchCommand::OpenMagnifier,
        ("quick.correction", _) => SwitchCommand::QuickCorrection,
        ("action.undo", _) => SwitchCommand::Undo,
        _ => SwitchCommand::Action(Action::ReleaseAll),
    }
}
