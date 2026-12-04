use gazedesk_core::types::LandmarkFrame;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RecordedSession {
    pub frames: Vec<LandmarkFrame>,
}
