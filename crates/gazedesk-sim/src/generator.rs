use gazedesk_core::types::{LandmarkFrame, LANDMARK_FLOATS};

#[must_use]
pub fn synthetic_neutral_frame(t_recv: f64) -> LandmarkFrame {
    LandmarkFrame {
        t_recv,
        capture_lag_ms: 4.0,
        face_found: true,
        landmarks: vec![0.5f32; LANDMARK_FLOATS],
        transform: Some([
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0, //
        ]),
    }
}
