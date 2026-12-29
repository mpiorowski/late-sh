//! The Old Signal: the voices around the heart and the body each of them,
//! and the heart, fights with. How they fall is `house/signal.rs`.

use serde::{Deserialize, Serialize};

use super::foes::FoeId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceId {
    Hum,
    Click,
    Whisper,
    Carrier,
}

impl VoiceId {
    pub const ALL: [VoiceId; 4] = [
        VoiceId::Hum,
        VoiceId::Click,
        VoiceId::Whisper,
        VoiceId::Carrier,
    ];

    pub fn name(self) -> &'static str {
        match self {
            VoiceId::Hum => "the hum",
            VoiceId::Click => "the click",
            VoiceId::Whisper => "the whisper",
            VoiceId::Carrier => "the carrier",
        }
    }

    /// The body it fights with.
    pub fn foe(self) -> FoeId {
        match self {
            VoiceId::Hum => FoeId::Hum,
            VoiceId::Click => FoeId::Click,
            VoiceId::Whisper => FoeId::Whisper,
            VoiceId::Carrier => FoeId::Carrier,
        }
    }
}

/// What the heart fights with.
pub const HEART_FOE: FoeId = FoeId::SignalHeart;
