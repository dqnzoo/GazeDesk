use base64::Engine;
use gazedesk_core::types::MagnifierFrame;

#[must_use]
pub fn capture_region_stub(
    origin_x: i32,
    origin_y: i32,
    width: u32,
    height: u32,
) -> MagnifierFrame {
    let encoded = base64::engine::general_purpose::STANDARD.encode([]);
    MagnifierFrame {
        origin_x,
        origin_y,
        width,
        height,
        scale: 2.0,
        rgba_base64: encoded,
    }
}
