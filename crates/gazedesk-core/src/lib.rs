pub mod adapt;
pub mod blink;
pub mod calibration;
pub mod clock;
pub mod config;
pub mod dwell;
pub mod engine;
pub mod features;
pub mod filters;
pub mod fixation;
pub mod frame_codec;
pub mod keyboard_predict;
pub mod model;
pub mod modes;
pub mod safety;
pub mod snap;
pub mod switches;
pub mod testkit;
pub mod traits;
pub mod types;

#[cfg(test)]
mod tests {
    use super::config::{Config, ConfigValidationError, SwitchGesture, SwitchTarget};
    use super::frame_codec::{decode_frame, encode_frame, FrameCodecError};
    use super::types::{
        Action, EngineState, LandmarkFrame, MouseButton, FRAME_WIRE_LEN, FRAME_WIRE_VERSION,
        LANDMARK_FLOATS,
    };

    #[test]
    fn frame_codec_round_trip_with_face_and_transform() {
        let mut landmarks = vec![0.0f32; LANDMARK_FLOATS];
        for (i, slot) in landmarks.iter_mut().enumerate() {
            *slot = (i as f32) * 0.0005;
        }
        let mut transform = [0.0f32; 16];
        transform[0] = 1.0;
        transform[5] = 1.0;
        transform[10] = 1.0;
        transform[15] = 1.0;

        let frame = LandmarkFrame {
            t_recv: 12.345,
            capture_lag_ms: 8.25,
            face_found: true,
            landmarks,
            transform: Some(transform),
        };

        let bytes = encode_frame(&frame).expect("encode should succeed");
        assert_eq!(bytes.len(), FRAME_WIRE_LEN);
        assert_eq!(bytes[0], FRAME_WIRE_VERSION);
        assert_eq!(bytes[1], 0b11);

        let decoded = decode_frame(&bytes, 12.345).expect("decode should succeed");
        assert_eq!(decoded, frame);
    }

    #[test]
    fn frame_codec_empty_face_round_trip() {
        let frame = LandmarkFrame {
            t_recv: 4.5,
            capture_lag_ms: 1.5,
            face_found: false,
            landmarks: Vec::new(),
            transform: None,
        };
        let bytes = encode_frame(&frame).expect("encode empty face");
        assert_eq!(bytes[1], 0);
        assert!(bytes[8..].iter().all(|&b| b == 0));

        let decoded = decode_frame(&bytes, 4.5).expect("decode empty face");
        assert_eq!(decoded, frame);
        assert!(decoded.landmarks.is_empty());
    }

    #[test]
    fn frame_codec_rejects_bad_headers_and_nan() {
        let mut bytes = [0u8; FRAME_WIRE_LEN];
        bytes[0] = 99;
        assert_eq!(
            decode_frame(&bytes, 0.0),
            Err(FrameCodecError::UnsupportedVersion(99))
        );

        bytes[0] = FRAME_WIRE_VERSION;
        bytes[1] = 0b100;
        assert_eq!(
            decode_frame(&bytes, 0.0),
            Err(FrameCodecError::InvalidFlags(0b100))
        );

        bytes[1] = 0;
        bytes[2] = 1;
        assert_eq!(
            decode_frame(&bytes, 0.0),
            Err(FrameCodecError::NonZeroReserved(1, 0))
        );

        let bad_frame = LandmarkFrame {
            t_recv: 0.0,
            capture_lag_ms: -1.0,
            face_found: false,
            landmarks: Vec::new(),
            transform: None,
        };
        assert_eq!(
            encode_frame(&bad_frame),
            Err(FrameCodecError::InvalidCaptureLag)
        );
    }

    #[test]
    fn config_default_validates_with_double_tap_warning() {
        let cfg = Config::default();
        let warnings = cfg.validate().expect("default config must validate");
        assert!(warnings.iter().any(|w| w.code == "DOUBLE_TAP_DELAY"));
    }

    #[test]
    fn config_rejects_press_with_delayed_gesture() {
        let mut cfg = Config::default();
        cfg.switches.bindings.push(super::config::SwitchBinding {
            switch: SwitchTarget::A,
            gesture: SwitchGesture::Tap,
            action: "mode.next".to_owned(),
        });
        assert_eq!(
            cfg.validate(),
            Err(ConfigValidationError::PressWithDelayedGesture {
                switch: SwitchTarget::A,
                gesture: SwitchGesture::Tap,
            })
        );
    }

    #[test]
    fn config_rejects_invalid_limits_and_missing_switch_b() {
        let mut cfg = Config::default();
        cfg.switches.max_hold_s = 0;
        assert_eq!(
            cfg.validate(),
            Err(ConfigValidationError::InvalidMaxHold(0))
        );

        cfg.switches.max_hold_s = 601;
        assert_eq!(
            cfg.validate(),
            Err(ConfigValidationError::InvalidMaxHold(601))
        );

        cfg = Config::default();
        cfg.switches.inputs.b = None;
        assert_eq!(
            cfg.validate(),
            Err(ConfigValidationError::MissingSwitchB {
                switch: SwitchTarget::B,
            })
        );
    }

    #[test]
    fn config_warns_when_no_pause_and_swallowed_typing_key() {
        let mut cfg = Config::default();
        cfg.switches.bindings.clear();
        cfg.ui.selector_pause = false;
        cfg.switches.inputs.a.key = "Space".to_owned();
        let warnings = cfg.validate().expect("should validate with warnings");
        assert!(warnings.iter().any(|w| w.code == "NO_PAUSE_PATH"));
        assert!(warnings.iter().any(|w| w.code == "SWALLOWED_TYPING_KEY"));
    }

    #[test]
    fn types_json_camel_case_round_trip() {
        let state = EngineState::default();
        let json = serde_json::to_string(&state).expect("serialize state");
        assert!(json.contains("\"dwellPhase\""));
        assert!(json.contains("\"browserA11yEmpty\""));
        let parsed: EngineState = serde_json::from_str(&json).expect("deserialize state");
        assert_eq!(parsed, state);

        let act = Action::MouseDown {
            button: MouseButton::Left,
        };
        let act_json = serde_json::to_string(&act).expect("serialize action");
        assert!(act_json.contains("\"type\":\"mouseDown\""));
        let parsed_act: Action = serde_json::from_str(&act_json).expect("deserialize action");
        assert_eq!(parsed_act, act);
    }
}
