//! Every kind of station, and the one place its signature things are kept.
//! A world hides seven of these twelve; which, and where, is the seed's to
//! say and the rules' to place. No kind is met twice in one world.
//!
//! A signature thing is one a table marks as a station's
//! ([`Market::Stations`], [`PartFrom::Stations`]). It is on the counter of
//! one kind and nowhere else, and its price is here alone.
//!
//! [`Market::Stations`]: super::model::Market::Stations
//! [`PartFrom::Stations`]: super::model::PartFrom::Stations

use serde::{Deserialize, Serialize};

use super::guns::GunId;
use super::parts::PartId;
use super::signal::VoiceId;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::ship::model::Item;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StationId {
    SaltHouse,
    PawnShop,
    CoilWinder,
    WheelHouse,
    ClockMender,
    CountingHouse,
    LockSmith,
    DoorYard,
    LeadWard,
    LetterOffice,
    BoneYard,
    BoilerRoom,
}

/// How far out a station may stand, nearest first. A world has one in the
/// shallows, two before the wall, three in the deep and one near the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ground {
    Shallows,
    BeforeWall,
    Deep,
    NearSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StationSpec {
    /// What kind of place it is. Its own name is its finder's to give.
    pub kind: &'static str,
    /// What its picture shows, in a few words.
    pub looks: &'static str,
    /// What its keeper says, a line each.
    pub keeper: &'static [&'static str],
    /// Any of these, at least one.
    pub stands: &'static [Ground],
    /// One or two.
    pub keeps: &'static [Kept],
    /// The voice of the Old Signal that is a fair fight with what is kept
    /// here.
    pub answers: Option<VoiceId>,
}

/// A thing on a station's counter: always there, always at this price.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    pub item: Item,
    pub price: Salvage,
}

impl StationId {
    pub const ALL: [StationId; 12] = [
        StationId::SaltHouse,
        StationId::PawnShop,
        StationId::CoilWinder,
        StationId::WheelHouse,
        StationId::ClockMender,
        StationId::CountingHouse,
        StationId::LockSmith,
        StationId::DoorYard,
        StationId::LeadWard,
        StationId::LetterOffice,
        StationId::BoneYard,
        StationId::BoilerRoom,
    ];

    pub fn spec(self) -> &'static StationSpec {
        match self {
            StationId::SaltHouse => &SALT_HOUSE,
            StationId::PawnShop => &PAWN_SHOP,
            StationId::CoilWinder => &COIL_WINDER,
            StationId::WheelHouse => &WHEEL_HOUSE,
            StationId::ClockMender => &CLOCK_MENDER,
            StationId::CountingHouse => &COUNTING_HOUSE,
            StationId::LockSmith => &LOCK_SMITH,
            StationId::DoorYard => &DOOR_YARD,
            StationId::LeadWard => &LEAD_WARD,
            StationId::LetterOffice => &LETTER_OFFICE,
            StationId::BoneYard => &BONE_YARD,
            StationId::BoilerRoom => &BOILER_ROOM,
        }
    }
}

/// What a signature thing costs at the station that keeps it; `None` for
/// what no station keeps.
pub fn price(item: Item) -> Option<Salvage> {
    StationId::ALL
        .into_iter()
        .flat_map(|station| station.spec().keeps)
        .find(|kept| kept.item == item)
        .map(|kept| kept.price)
}

const fn gun(gun: GunId, price: u32) -> Kept {
    Kept {
        item: Item::Gun(gun),
        price: Salvage(price),
    }
}

const fn part(part: PartId, price: u32) -> Kept {
    Kept {
        item: Item::Part(part),
        price: Salvage(price),
    }
}

static SALT_HOUSE: StationSpec = StationSpec {
    kind: "salt house",
    looks: "low roofs on a white floor",
    keeper: &[
        "Wipe your feet. Not for me. For it.",
        "It cannot step over a line of this. I have had forty years to check.",
        "Lay it round the room you cannot lose. There is only enough for one.",
    ],
    stands: &[Ground::Shallows, Ground::BeforeWall],
    keeps: &[part(PartId::SaltLine, 70)],
    answers: Some(VoiceId::Hum),
};

static PAWN_SHOP: StationSpec = StationSpec {
    kind: "pawn shop",
    looks: "three lamps over a barred window",
    keeper: &[
        "Everything in here was somebody else's. That is what makes it cheap.",
        "It takes a coat off their back and hangs it on yours.",
        "It has never once been returned, so I would not worry about that.",
    ],
    stands: &[Ground::Shallows, Ground::BeforeWall],
    keeps: &[gun(GunId::Borrower, 65)],
    answers: None,
};

static COIL_WINDER: StationSpec = StationSpec {
    kind: "coil winder",
    looks: "a tower wound in wire",
    keeper: &[
        "You turn a thing off and it forgets. Mine do not forget.",
        "Load it, cut the power, go dark, count to ten. It will still be loaded.",
        "Mind your fingers. That one was switched off in spring.",
    ],
    stands: &[Ground::Shallows, Ground::BeforeWall],
    keeps: &[part(PartId::SlowCoil, 75)],
    answers: None,
};

static WHEEL_HOUSE: StationSpec = StationSpec {
    kind: "wheel house",
    looks: "one great wheel, turning",
    keeper: &[
        "They will tell you an engine has to warm up. An engine has to be asked.",
        "One breath of power and you are somewhere else.",
        "Then take the power back. It never needed it for long.",
    ],
    stands: &[Ground::Shallows, Ground::BeforeWall, Ground::Deep],
    keeps: &[part(PartId::LooseFlywheel, 80)],
    answers: None,
};

static CLOCK_MENDER: StationSpec = StationSpec {
    kind: "clock mender",
    looks: "a wall of stopped clocks",
    keeper: &[
        "Everything that shuts has to open. I only ever needed to know when.",
        "Knock, and let the knock wait on the step. You need not stand there.",
        "There is one out there that has been winding since before clocks.",
    ],
    stands: &[Ground::BeforeWall, Ground::Deep],
    keeps: &[gun(GunId::PatientKnock, 95)],
    answers: Some(VoiceId::Click),
};

static COUNTING_HOUSE: StationSpec = StationSpec {
    kind: "counting house",
    looks: "long desks under one green lamp",
    keeper: &[
        "Do not spend one because you have one. Wait until you have three.",
        "Of course, if somebody cuts your power you had none all along.",
        "That is not advice. That is only how saving works.",
    ],
    stands: &[Ground::BeforeWall, Ground::Deep],
    keeps: &[gun(GunId::Tally, 100)],
    answers: None,
};

static LOCK_SMITH: StationSpec = StationSpec {
    kind: "locksmith",
    looks: "a door with no wall round it",
    keeper: &[
        "People aim at the room. The room is nothing. Look at the doors.",
        "Find the one that all the others open on, and turn this in it.",
        "If it has only the one door you have wasted your money and my time.",
    ],
    stands: &[Ground::BeforeWall, Ground::Deep],
    keeps: &[gun(GunId::SkeletonKey, 100)],
    answers: None,
};

static DOOR_YARD: StationSpec = StationSpec {
    kind: "door yard",
    looks: "doors stacked as high as houses",
    keeper: &[
        "A ship is one long corridor. What gets in at one end wants to see the other.",
        "Hang these and it gets in, and there it is, in a cupboard, feeling foolish.",
        "The valve is for company you did not ask for. Turn the lights off first.",
    ],
    stands: &[Ground::BeforeWall, Ground::Deep],
    keeps: &[part(PartId::FireDoors, 90), part(PartId::BilgeValve, 80)],
    answers: Some(VoiceId::Carrier),
};

static LEAD_WARD: StationSpec = StationSpec {
    kind: "lead ward",
    looks: "grey curtains round empty beds",
    keeper: &[
        "Speak up. I hung these so I would not have to hear my name.",
        "It will still come through your shield. It will leave with that instead.",
        "Keep a layer up. Behind a bare curtain you are only behind a curtain.",
    ],
    stands: &[Ground::Deep, Ground::NearSource],
    keeps: &[part(PartId::LeadCurtain, 130)],
    answers: Some(VoiceId::Whisper),
};

static LETTER_OFFICE: StationSpec = StationSpec {
    kind: "letter office",
    looks: "sacks of mail to the ceiling",
    keeper: &[
        "Not at this address. That is all it says, and that is all it needs to.",
        "Wait until it is on its way. The heavier the better. Then stamp it.",
        "There is one letter out there I should dearly like to see go back.",
    ],
    stands: &[Ground::Deep, Ground::NearSource],
    keeps: &[gun(GunId::ReturnPost, 140)],
    answers: None,
};

static BONE_YARD: StationSpec = StationSpec {
    kind: "bone yard",
    looks: "ribs of ships in rows",
    keeper: &[
        "It does not want your power. Keep your power.",
        "It wants a little of the ship. Every time. You will hardly notice.",
        "All of these hardly noticed.",
    ],
    stands: &[Ground::Deep, Ground::NearSource],
    keeps: &[gun(GunId::BoneGun, 120)],
    answers: None,
};

static BOILER_ROOM: StationSpec = StationSpec {
    kind: "boiler room",
    looks: "a red door in the cold",
    keeper: &[
        "Everybody puts it out. Nobody ever asked what it burns at.",
        "Let it have a room you do not need. Then feel how warm the rest gets.",
        "Two rooms is plenty. I had a third, once, and a cat.",
    ],
    stands: &[Ground::Deep, Ground::NearSource],
    keeps: &[part(PartId::StaticStove, 125)],
    answers: None,
};
