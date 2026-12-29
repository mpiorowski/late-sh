//! Every enemy: the glyphs, the dead ships and the Old Signal. The entries
//! are in the `foes_*.rs` files, by where they are met, and all of them are
//! drawn in `gallery.txt`.

use serde::{Deserialize, Serialize};

use super::model::FoeSpec;
use super::{
    foes_dead as dead, foes_deep as deep, foes_far as far, foes_mid as mid, foes_near as near,
    foes_source as source,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoeId {
    Lurk,
    Flicker,
    Hiss,
    Burr,
    Howler,
    GhostFrame,
    TestCard,
    Moth,
    Hive,
    BurnIn,
    Ferry,
    Interference,
    Leech,
    Chorus,
    Reel,
    Tear,
    Gunboat,
    Snow,
    Operators,
    Tangle,
    Afterimage,
    Maw,
    Liner,
    Hum,
    Click,
    Whisper,
    Carrier,
    SignalHeart,
}

impl FoeId {
    pub const ALL: [FoeId; 28] = [
        FoeId::Lurk,
        FoeId::Flicker,
        FoeId::Hiss,
        FoeId::Burr,
        FoeId::Howler,
        FoeId::GhostFrame,
        FoeId::TestCard,
        FoeId::Moth,
        FoeId::Hive,
        FoeId::BurnIn,
        FoeId::Ferry,
        FoeId::Interference,
        FoeId::Leech,
        FoeId::Chorus,
        FoeId::Reel,
        FoeId::Tear,
        FoeId::Gunboat,
        FoeId::Snow,
        FoeId::Operators,
        FoeId::Tangle,
        FoeId::Afterimage,
        FoeId::Maw,
        FoeId::Liner,
        FoeId::Hum,
        FoeId::Click,
        FoeId::Whisper,
        FoeId::Carrier,
        FoeId::SignalHeart,
    ];

    pub fn spec(self) -> &'static FoeSpec {
        match self {
            FoeId::Lurk => &near::LURK,
            FoeId::Flicker => &near::FLICKER,
            FoeId::Hiss => &near::HISS,
            FoeId::Burr => &near::BURR,
            FoeId::Howler => &near::HOWLER,
            FoeId::GhostFrame => &mid::GHOST_FRAME,
            FoeId::TestCard => &mid::TEST_CARD,
            FoeId::Moth => &mid::MOTH,
            FoeId::Hive => &mid::HIVE,
            FoeId::BurnIn => &mid::BURN_IN,
            FoeId::Ferry => &dead::FERRY,
            FoeId::Interference => &far::INTERFERENCE,
            FoeId::Leech => &far::LEECH,
            FoeId::Chorus => &far::CHORUS,
            FoeId::Reel => &far::REEL,
            FoeId::Tear => &far::TEAR,
            FoeId::Gunboat => &dead::GUNBOAT,
            FoeId::Snow => &deep::SNOW,
            FoeId::Operators => &deep::OPERATORS,
            FoeId::Tangle => &deep::TANGLE,
            FoeId::Afterimage => &deep::AFTERIMAGE,
            FoeId::Maw => &deep::MAW,
            FoeId::Liner => &dead::LINER,
            FoeId::Hum => &source::HUM,
            FoeId::Click => &source::CLICK,
            FoeId::Whisper => &source::WHISPER,
            FoeId::Carrier => &source::CARRIER,
            FoeId::SignalHeart => &source::SIGNAL_HEART,
        }
    }
}
