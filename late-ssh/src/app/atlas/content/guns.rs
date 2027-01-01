//! Every gun, and everything a body fires. The entries are in
//! `guns_ships.rs`, `guns_kept.rs` and `guns_bodies.rs`.

use serde::{Deserialize, Serialize};

use super::model::GunSpec;
use super::{guns_bodies as bodies, guns_kept as kept, guns_ships as ships};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GunId {
    /// The one every ship starts with.
    LightPulse,
    /// The honest one. It wants a shell of one layer.
    TwinPulse,
    /// Opens the way and breaks nothing: somebody else has to follow it in.
    Stutter,
    /// Has to land just behind a layer that went down.
    HeavyPulse,
    /// Shuts a part by filling it. Nothing against a full shell.
    TarPulse,
    /// What a twin pulse is to one layer this is to two, for half again the
    /// power.
    BurstPulse,
    /// One dodge or one layer and it is all gone.
    Hammer,
    /// The answer to a shell, as long as the spikes last.
    Needle,
    /// More out of every spike than a needle, and hungrier for power.
    Harpoon,
    /// Hardly marks the hull. The one to shut a throat with, or to clear a
    /// dead ship.
    ColdSpike,
    /// Shuts the part you choose, shell or no shell, for a spike each time.
    Splinter,
    /// Worth its power against a body with its parts in a row.
    LampCutter,
    /// Takes a body to pieces and leaves killing it to another gun.
    LongWire,
    /// The most there is against a bare body. Wants a jammer in front of it.
    Torch,
    /// Drops one layer, or hushes a small throat, just long enough.
    SmallJammer,
    /// Opens a thick shell for one good volley.
    BigHush,
    /// Fired without a break it holds one part down for the whole fight.
    LongHush,
    /// Something of it hits even what dodges. You do not get to say where.
    Scatter,
    /// Slow trouble everywhere at once. Best on a body that feeds many
    /// parts.
    SnowGun,
    /// Buries a shell and finds what dodges. Never the part you wanted.
    Hail,
    // Signature guns, each kept by one kind of station.
    /// Everything fired at a shut shell lands the moment it opens. Slow and
    /// plain against what never shuts.
    PatientKnock,
    /// Worth as much as what is thrown at you, if you fire it in time.
    ReturnPost,
    /// Wants a thick shell in front of it. Hardly marks a bare body.
    Borrower,
    /// Save up while there is nothing to shoot at. A cut in the power spends
    /// it all on nothing.
    Tally,
    /// All the power goes elsewhere, and no jam reaches it. Dear in a long
    /// fight.
    BoneGun,
    /// Go for the part with the most doors. Wasted on a body with its parts
    /// in a row.
    SkeletonKey,
    /// What a small throat fires.
    Spit,
    /// Little and often: it keeps one shield layer down by itself.
    Flick,
    /// Hurts nothing on the way in. A layer stops it like any shot.
    Breath,
    /// One mote, if no layer is up when it lands.
    Seed,
    /// One layer stops it, so it waits, full, for the last one to go.
    Howl,
    /// Through the shield, into whoever is standing there.
    ColdHand,
    /// The first is for the layer.
    TestTone,
    /// Puts out whatever it settles on.
    Dust,
    /// A wave.
    Hatch,
    /// Static with a little weight.
    Scorch,
    /// Heavy enough to put a system out.
    Stare,
    /// Never where you braced for it.
    Crackle,
    /// Drops a shield whole, for the bite that is timed to follow.
    Latch,
    /// Lands behind a latch or not at all.
    Bite,
    /// Thin shots, too many for any shield.
    Verse,
    /// Slow enough to be stopped, too big not to be.
    Scream,
    /// Several rooms at once, and shields only thin it.
    Rip,
    /// Five flakes, and it simply will not stop.
    Drift,
    /// A system gone for as long as it takes to be hurt.
    CrossedLine,
    /// Goes through shields.
    WrongNumber,
    /// Through the shield, and sometimes it stays in and hums.
    LivePlug,
    /// Half a good hull. One layer stops it.
    JawsShut,
    /// Three motes behind one shot at the shield.
    Swallow,
    /// Two for the layers and one for you.
    Glare,
    /// A system silent for most of the next bar.
    LongNote,
    /// No layer has time to come back.
    Tick,
    /// Through any shield. The hull is not what it wants.
    YourName,
    /// A line across the whole ship.
    Broadcast,
    /// Stop it or do not be there.
    FirstNote,
}

impl GunId {
    pub const ALL: [GunId; 55] = [
        GunId::LightPulse,
        GunId::TwinPulse,
        GunId::Stutter,
        GunId::HeavyPulse,
        GunId::TarPulse,
        GunId::BurstPulse,
        GunId::Hammer,
        GunId::Needle,
        GunId::Harpoon,
        GunId::ColdSpike,
        GunId::Splinter,
        GunId::LampCutter,
        GunId::LongWire,
        GunId::Torch,
        GunId::SmallJammer,
        GunId::BigHush,
        GunId::LongHush,
        GunId::Scatter,
        GunId::SnowGun,
        GunId::Hail,
        GunId::PatientKnock,
        GunId::ReturnPost,
        GunId::Borrower,
        GunId::Tally,
        GunId::BoneGun,
        GunId::SkeletonKey,
        GunId::Spit,
        GunId::Flick,
        GunId::Breath,
        GunId::Seed,
        GunId::Howl,
        GunId::ColdHand,
        GunId::TestTone,
        GunId::Dust,
        GunId::Hatch,
        GunId::Scorch,
        GunId::Stare,
        GunId::Crackle,
        GunId::Latch,
        GunId::Bite,
        GunId::Verse,
        GunId::Scream,
        GunId::Rip,
        GunId::Drift,
        GunId::CrossedLine,
        GunId::WrongNumber,
        GunId::LivePlug,
        GunId::JawsShut,
        GunId::Swallow,
        GunId::Glare,
        GunId::LongNote,
        GunId::Tick,
        GunId::YourName,
        GunId::Broadcast,
        GunId::FirstNote,
    ];

    pub fn spec(self) -> &'static GunSpec {
        match self {
            GunId::LightPulse => &ships::LIGHT_PULSE,
            GunId::TwinPulse => &ships::TWIN_PULSE,
            GunId::Stutter => &ships::STUTTER,
            GunId::HeavyPulse => &ships::HEAVY_PULSE,
            GunId::TarPulse => &ships::TAR_PULSE,
            GunId::BurstPulse => &ships::BURST_PULSE,
            GunId::Hammer => &ships::HAMMER,
            GunId::Needle => &ships::NEEDLE,
            GunId::Harpoon => &ships::HARPOON,
            GunId::ColdSpike => &ships::COLD_SPIKE,
            GunId::Splinter => &ships::SPLINTER,
            GunId::LampCutter => &ships::LAMP_CUTTER,
            GunId::LongWire => &ships::LONG_WIRE,
            GunId::Torch => &ships::TORCH,
            GunId::SmallJammer => &ships::SMALL_JAMMER,
            GunId::BigHush => &ships::BIG_HUSH,
            GunId::LongHush => &ships::LONG_HUSH,
            GunId::Scatter => &ships::SCATTER,
            GunId::SnowGun => &ships::SNOW_GUN,
            GunId::Hail => &ships::HAIL,
            GunId::PatientKnock => &kept::PATIENT_KNOCK,
            GunId::ReturnPost => &kept::RETURN_POST,
            GunId::Borrower => &kept::BORROWER,
            GunId::Tally => &kept::TALLY,
            GunId::BoneGun => &kept::BONE_GUN,
            GunId::SkeletonKey => &kept::SKELETON_KEY,
            GunId::Spit => &bodies::SPIT,
            GunId::Flick => &bodies::FLICK,
            GunId::Breath => &bodies::BREATH,
            GunId::Seed => &bodies::SEED,
            GunId::Howl => &bodies::HOWL,
            GunId::ColdHand => &bodies::COLD_HAND,
            GunId::TestTone => &bodies::TEST_TONE,
            GunId::Dust => &bodies::DUST,
            GunId::Hatch => &bodies::HATCH,
            GunId::Scorch => &bodies::SCORCH,
            GunId::Stare => &bodies::STARE,
            GunId::Crackle => &bodies::CRACKLE,
            GunId::Latch => &bodies::LATCH,
            GunId::Bite => &bodies::BITE,
            GunId::Verse => &bodies::VERSE,
            GunId::Scream => &bodies::SCREAM,
            GunId::Rip => &bodies::RIP,
            GunId::Drift => &bodies::DRIFT,
            GunId::CrossedLine => &bodies::CROSSED_LINE,
            GunId::WrongNumber => &bodies::WRONG_NUMBER,
            GunId::LivePlug => &bodies::LIVE_PLUG,
            GunId::JawsShut => &bodies::JAWS_SHUT,
            GunId::Swallow => &bodies::SWALLOW,
            GunId::Glare => &bodies::GLARE,
            GunId::LongNote => &bodies::LONG_NOTE,
            GunId::Tick => &bodies::TICK,
            GunId::YourName => &bodies::YOUR_NAME,
            GunId::Broadcast => &bodies::BROADCAST,
            GunId::FirstNote => &bodies::FIRST_NOTE,
        }
    }
}
