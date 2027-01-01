//! What a run was: plain records of all that happened, written as it happens
//! and read by the report and by the tests. Nothing here decides anything.

use chrono::{DateTime, Datelike, TimeDelta, Utc, Weekday};

use super::roster::Seat;
use super::trials::Tally;
use crate::app::atlas::base::model::{DockOrder, DockRefusal};
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::content::stations::StationId;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::fight::pilots::Hand;
use crate::app::atlas::house::bearing::Bearings;
use crate::app::atlas::house::model::{Deed, LogLine, OldSignal, OutpostOnMap, Siege};
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::unit::{CaptainId, Wins};
use crate::app::atlas::voyage::model::{ChoiceId, ExpeditionEnd, HelmOrder, HelmRefusal, Stakes};
use crate::app::atlas::voyage::rumour::Ring;
use crate::app::atlas::world::{Coord, WorldSeed};

/// A day of the run, counted from 1. Day 1 is a Monday.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Day(pub u32);

/// The Thursday chrono counts from, to the first Monday.
const FIRST_MONDAY: i64 = 4;

impl Day {
    pub(super) fn midnight(self) -> DateTime<Utc> {
        DateTime::<Utc>::UNIX_EPOCH + TimeDelta::days(FIRST_MONDAY + i64::from(self.0) - 1)
    }

    /// The day of the calendar that `at` is in, which the rules count bearings
    /// by. An evening is in the one after it by the days of a run.
    pub(super) fn of(at: DateTime<Utc>) -> Day {
        let days = (at - DateTime::<Utc>::UNIX_EPOCH).num_days() - FIRST_MONDAY + 1;
        Day(u32::try_from(days).expect("a run begins on its first Monday"))
    }

    /// When everybody looks in.
    pub(super) fn noon(self) -> DateTime<Utc> {
        self.midnight() + TimeDelta::hours(12)
    }

    pub(super) fn weekday(self) -> Weekday {
        self.midnight().weekday()
    }
}

/// A captain's place in the house, from 0.
pub(super) type Place = usize;

/// All that happened in a run. A day here goes from noon to noon: what the
/// clock did in the night belongs to the day whose captains wake up to it.
pub(super) struct Chronicle {
    pub seats: Vec<Seat>,
    /// One after the other; only the last can be unfinished.
    pub worlds: Vec<Played>,
    pub days: Vec<Dusk>,
    pub fights: Vec<Fought>,
    pub flights: Vec<Flown>,
    pub choices: Vec<Chose>,
    /// The guns and parts aboard in a fight, by its place in `fights`.
    pub carried: Vec<(usize, Item)>,
    /// First visits to stations, what was bought there, and the rings.
    pub called: Vec<Called>,
    pub bought: Vec<Bought>,
    pub heard: Vec<Heard>,
    /// Whose ship had all the power and every level there is, and since when:
    /// once a world.
    pub finished: Vec<(Day, Place)>,
    pub books: Vec<Entry>,
    /// The house's log, every world's after the one before.
    pub log: Vec<(Day, LogLine)>,
    pub wrongs: Vec<Trouble>,
    pub waits: Waits,
    /// The days on which somebody left a voice alone because they win next to
    /// nothing against it.
    pub given_up: Vec<(Day, Place, VoiceId)>,
    /// The voices that the plan of the house stopped waiting for.
    pub moved_on: Vec<(Day, VoiceId)>,
    /// What the trials of ships for the source took, once the run is over.
    pub trials: Tally,
}

impl Chronicle {
    /// The log of each world, in the order of `worlds`.
    pub(super) fn pages(&self) -> impl Iterator<Item = &[(Day, LogLine)]> {
        self.log.split(|(_, line)| line.deed == Deed::WorldOpened)
    }
}

/// The day of the calendar on which the first deed of a log that `is` one was
/// done.
pub(super) fn first_on(page: &[(Day, LogLine)], is: impl Fn(&Deed) -> bool) -> Option<Day> {
    let (_, line) = page.iter().find(|(_, line)| is(&line.deed))?;
    Some(Day::of(line.at))
}

/// A world of the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Played {
    pub seed: WorldSeed,
    pub opened: Day,
    /// The day its heart fell.
    pub fell: Option<Day>,
    /// Of each voice, by `VoiceId`.
    pub sung: [Sung; VoiceId::ALL.len()],
}

/// What became of the wins against one voice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Sung {
    /// The most it ever held at once while it sang.
    pub most: usize,
    /// How often it lost them, because nobody won against it for too long.
    pub forgotten: usize,
    /// How often the house gave it its last win before the other voices were as
    /// far, because it was about to lose the others.
    pub hurried: usize,
    /// How often it came back whole after it was silent, the times that the
    /// heart shut on the house included.
    pub returned: usize,
}

/// Captains who stayed away from a voice for its answer, which was for sale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Waits {
    /// How often one began, the days of all of them, and how many went on for as
    /// long as they may and ended without the answer.
    pub begun: usize,
    pub days: usize,
    pub in_vain: usize,
}

/// The house at the end of one day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Dusk {
    pub day: Day,
    /// How many captains the house counts as playing (`HouseMap::active`),
    /// and how many were there today.
    pub active: u32,
    pub there: usize,
    pub near_lit: usize,
    pub deep_lit: usize,
    /// Lit sectors as far from home as the wall or farther.
    pub at_wall: usize,
    pub outposts: Vec<OutpostOnMap>,
    pub sieges: Vec<Siege>,
    pub signal: OldSignal,
    /// Toward the fix, and with it the house knows where the source is.
    pub bearings: Bearings,
    /// A ship has been at the source, and there was more than static.
    pub source_reached: bool,
    /// What the dark was on in the morning, before anybody looked in.
    pub front: Front,
    /// What moved since the noon before.
    pub moved: Moved,
    /// The outposts with no road to home in the morning.
    pub cut: Vec<Coord>,
    /// Sectors outside every shelter that were ever lit, and how many of them
    /// are lit now.
    pub held_open: usize,
    pub ever_open: usize,
    /// By captain, in the order they are in the house: what they have done, and
    /// what it takes to have a ship built like theirs (`dock::worth`).
    pub records: Vec<Record>,
    pub ships: Vec<Salvage>,
    /// What each captain at the helm could have flown to that day.
    pub offers: Vec<Offer>,
}

/// The dim sectors that are dark the next night unless somebody holds them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Front {
    pub dim: usize,
    /// Captains there that day to fly by hand; those of them who could get to
    /// a dim sector and back on a full tank, and of those the ones who dared
    /// to fight for one.
    pub at_helm: usize,
    pub reached_by: usize,
    pub dared_by: usize,
}

/// Sectors the light and the dark took from each other in a day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Moved {
    pub dimmed: usize,
    pub lost: usize,
    pub held: usize,
    pub taken_back: usize,
}

/// What one captain has done so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Record {
    /// Days they looked in on.
    pub days: u32,
    pub lit: u32,
    /// Dim sectors held and lost ones taken back, by hand or by the ship.
    pub held: u32,
    pub trips: u32,
    /// Dark sectors met at the helm, whatever came of them.
    pub met: u32,
    pub sent: u32,
    pub turned_back: u32,
    /// Salvage brought home, and what of it went into outposts.
    pub banked: u32,
    pub given: u32,
}

/// What there was to fly to for one captain when they looked in, with what
/// was in the tank: by the rules, whatever their nerve made of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Offer {
    /// The hunts of the day they had not won.
    pub hunts: usize,
    /// Of those, from farther out than the ship is a match for: one a day at
    /// the most, better paid, and put there by the rules on purpose.
    pub harder: usize,
    /// Dark sectors within one trip with a plain fight in them that the ship
    /// is a match for.
    pub nests: usize,
    /// Of those, behind other dark that the trip has to light first.
    pub past_dark: usize,
    /// The hunts, and the dark sectors beside the light with a fight in them,
    /// that they dared that morning. The source is among them once they are up
    /// to it.
    pub dared: usize,
    /// Hunts and dark sectors beside the light, whatever is in them.
    pub in_reach: usize,
}

impl Offer {
    /// The fights worth flying to.
    pub(super) fn fights(&self) -> usize {
        self.hunts + self.nests
    }
}

/// A fight with a captain at the helm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fought {
    pub day: Day,
    pub by: Place,
    pub hand: Hand,
    /// The hull they flew.
    pub design: HullId,
    /// Whether the ship had all the power and every level there is.
    pub is_built_up: bool,
    pub out: Out,
    pub foe: FoeId,
    pub stakes: Stakes,
    pub end: FightEnd,
    /// Fights in a hundred that this very ship had been proven to win, if it was.
    pub expected: Option<u32>,
    /// And what its guns and parts had won in the looks at them, if there were any.
    pub looked: Option<u32>,
    /// What the ship had of its hull when it began, and what the fight took of
    /// it, both of the whole hull and in percent.
    pub hull: u32,
    pub hull_cost: u32,
    /// The spikes aboard when it began, of all the ship holds and in percent;
    /// `None` with no gun aboard that takes them.
    pub rack: Option<u32>,
    /// What the foe had left of its own at the end, in percent.
    pub foe_hull: u32,
    pub crew_lost: usize,
    pub beats: u32,
}

/// A captain at a station for the first time in a world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Called {
    pub day: Day,
    pub by: Place,
    pub station: StationId,
}

/// Something off a station's counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Bought {
    pub day: Day,
    pub item: Item,
}

/// A ring that came onto a captain's chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Heard {
    pub day: Day,
    pub by: Place,
    pub ring: Ring,
    /// The last day a ship went into a dark sector inside it, whoever's it
    /// was; the day it was heard until then.
    pub followed: Day,
    /// `None` while it is on the chart.
    pub end: Option<RingEnd>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RingEnd {
    /// Somebody lit the station's sector.
    Found(Day),
    /// They heard more of it: there is a smaller ring in its place.
    Narrowed,
    WorldOver,
}

/// How far out something was, in the steps a captain feels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Out {
    Doorstep,
    Shallows,
    Near,
    Mid,
    Far,
    Deep,
    Source,
}

impl Out {
    pub(super) const ALL: [Out; 7] = [
        Out::Doorstep,
        Out::Shallows,
        Out::Near,
        Out::Mid,
        Out::Far,
        Out::Deep,
        Out::Source,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Out::Doorstep => "doorstep",
            Out::Shallows => "shallows",
            Out::Near => "near",
            Out::Mid => "mid",
            Out::Far => "far",
            Out::Deep => "deep",
            Out::Source => "source",
        }
    }
}

/// An expedition that has landed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Flown {
    pub end: ExpeditionEnd,
    pub brought: Salvage,
    pub hull_cost: u32,
}

/// An event settled, and what came of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Chose {
    pub event: EventId,
    pub choice: ChoiceId,
    /// What the choice did to the hold, the tank, the hull and the crew. Not
    /// in here is what comes with the light of a sector whatever was chosen,
    /// and the fight it may have turned into.
    pub salvage: i64,
    pub items: usize,
    pub fuel: i64,
    pub hull: i64,
    pub crew: i64,
    pub hurt: bool,
    pub scouted: usize,
    /// How the fight it turned into ended.
    pub fight: Option<FightEnd>,
}

/// Salvage that came into a captain's hands (bank and hold together) or left
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub day: Day,
    pub by: Place,
    pub flow: Flow,
    pub change: i64,
}

/// What salvage came from or went to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Flow {
    // What brings some.
    Purse,
    Nest,
    Event,
    Still,
    Hunt,
    SiegeWave,
    OldSignal,
    Search,
    Lock,
    /// Recovered, their own and other captains'.
    Wreck,
    /// Their own, that somebody else brought back.
    WreckReturned,
    /// Shades beaten at the helm, on a dim sector or in a lost one.
    Shade,
    ExpeditionNew,
    /// Gleaned from a sector that was lit already.
    ExpeditionLit,
    /// To hold a sector or to take one back.
    ExpeditionFront,
    SiegeHeld,
    Sold,
    // What takes some.
    Repair,
    Refuel,
    Reactor,
    Systems,
    Guns,
    Parts,
    Spikes,
    Crew,
    Hulls,
    /// Off a station's counter.
    Stations,
    Outposts,
    /// Fell with the ship.
    Wrecked,
    /// For the tow, or given up for it.
    Tow,
    /// Left in a world that is over.
    OldWorld,
}

impl Flow {
    pub(super) const ALL: [Flow; 31] = [
        Flow::Purse,
        Flow::Nest,
        Flow::Event,
        Flow::Still,
        Flow::Hunt,
        Flow::SiegeWave,
        Flow::OldSignal,
        Flow::Search,
        Flow::Lock,
        Flow::Wreck,
        Flow::WreckReturned,
        Flow::Shade,
        Flow::ExpeditionNew,
        Flow::ExpeditionLit,
        Flow::ExpeditionFront,
        Flow::SiegeHeld,
        Flow::Sold,
        Flow::Repair,
        Flow::Refuel,
        Flow::Reactor,
        Flow::Systems,
        Flow::Guns,
        Flow::Parts,
        Flow::Spikes,
        Flow::Crew,
        Flow::Hulls,
        Flow::Stations,
        Flow::Outposts,
        Flow::Wrecked,
        Flow::Tow,
        Flow::OldWorld,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Flow::Purse => "first purse",
            Flow::Nest => "nests beaten, with their find",
            Flow::Event => "events",
            Flow::Still => "still sectors",
            Flow::Hunt => "hunts",
            Flow::SiegeWave => "siege waves beaten",
            Flow::OldSignal => "fights at the source",
            Flow::Search => "lit sectors searched",
            Flow::Lock => "locks opened",
            Flow::Wreck => "wrecks recovered",
            Flow::WreckReturned => "own wrecks others brought back",
            Flow::ExpeditionNew => "expeditions into the dark",
            Flow::ExpeditionLit => "expeditions to lit sectors",
            Flow::Shade => "shades beaten at the helm",
            Flow::ExpeditionFront => "expeditions against the dark",
            Flow::SiegeHeld => "pay for sieges held",
            Flow::Sold => "spares sold",
            Flow::Repair => "repairs",
            Flow::Refuel => "fuel",
            Flow::Reactor => "reactor",
            Flow::Systems => "systems",
            Flow::Guns => "guns",
            Flow::Parts => "parts",
            Flow::Spikes => "spikes",
            Flow::Crew => "crew",
            Flow::Hulls => "hull designs",
            Flow::Stations => "bought at stations",
            Flow::Outposts => "outposts",
            Flow::Wrecked => "fell with a wrecked ship",
            Flow::Tow => "tows and cargo given up",
            Flow::OldWorld => "left behind in a finished world",
        }
    }
}

/// Whether nights fall in a run. They do in the game: a run without is there
/// to be held against one with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dark {
    Falls,
    Sleeps,
}

/// What came of flying home over the gap in a road.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Crossing {
    Home,
    /// Whose captain only sends the ship out and flies nothing by hand.
    NotAtHelm,
    /// Not fit to leave, after all that could be paid for.
    NotFit,
    /// More jumps than a full tank has.
    TooFar {
        jumps: usize,
    },
    /// It left and is not home, with so many fights not won on the way.
    Stopped {
        lost: usize,
    },
}

/// Something that went wrong, for one captain or for the house.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Trouble {
    pub day: Day,
    pub by: Option<Place>,
    pub what: Wrong,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wrong {
    /// A captain looked in and flew nothing.
    NothingToDo(Idle),
    /// A ship that is not fit to fly on the morning of a day, with nothing in
    /// the bank for it.
    CannotGetGoing {
        hull: u32,
        crew: usize,
        bank: Salvage,
    },
    /// The day ended early: the ship was not fit for more, and a mend or a
    /// hand costs more than there is.
    DayCutShort {
        hull: u32,
        crew: usize,
        bank: Salvage,
    },
    /// So many lost or left in a row, with the one that made it so many.
    LosingRun {
        fights: u32,
        last: Fought,
    },
    /// They play, and nothing was put into the ship for so many days.
    ShipStandsStill {
        days: u32,
        bank: Salvage,
    },
    /// Everything is built, and salvage piles up.
    NothingToBuy {
        bank: Salvage,
    },
    /// No captain who was there had a fight they dared.
    NobodyDares,
    /// The lit ground is less than it was a week ago.
    GoingBack {
        was: usize,
        is: usize,
    },
    /// No new sector was lit for a week.
    NoNewLight {
        lit: usize,
    },
    /// No captain at the helm could fly to a dim sector they dared to fight
    /// for.
    NoFront(Front),
    /// A day past the wall with captains at the helm and no bearing.
    NoBearing(NoBearing),
    /// A ship went to the source, or looked at it, before the house had its
    /// fix. Once one has, the others keep away.
    OnlyStatic,
    /// An outpost with no road home for so many days.
    RoadStaysCut {
        base: Coord,
        days: u32,
    },
    /// A ship at an outpost with no road home.
    CutOff {
        at: Coord,
        then: Crossing,
    },
    /// The house lost an outpost.
    SiegeLost(Raid),
    /// Nobody had lit a station's sector when the world or the run was over.
    StationNeverFound {
        station: StationId,
        at: Coord,
    },
    /// No ship went into a ring on a captain's chart for so many days.
    RingLeftAlone {
        ring: Ring,
        days: u32,
    },
    /// The house has fought a voice so often in this world and never won.
    VoiceHoldsOut {
        voice: VoiceId,
        fights: usize,
    },
    /// The rules said no to something a player would have expected to work.
    HelmSaidNo {
        asked: HelmOrder,
        said: HelmRefusal,
    },
    DockSaidNo {
        asked: DockOrder,
        said: DockRefusal,
    },
}

/// Why a captain flew nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Idle {
    /// The ship was not at a base.
    ShipIsOut,
    /// Too battered or too few aboard.
    NotFit,
    /// Everything in reach has beaten a ship like theirs.
    NothingDared,
    /// Nothing dark and no hunt in reach at all.
    NothingInReach,
}

/// Why nobody took the bearing of a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoBearing {
    /// Nobody at the helm had a ship at a base.
    NobodyLooked,
    /// No new ground past the wall was in reach of any of them.
    NoGround,
    /// So many could have flown to some, and had no ship for it or not the
    /// nerve.
    NobodyDared { reached_by: usize },
    /// So many would have, and the ship was not fit when it came to it.
    NobodyWent { dared_by: usize },
    /// So many left for it, and none of them lit any.
    NotLit { tried_by: usize },
}

/// Who came to a siege, and who did not and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Raid {
    pub at: Coord,
    pub foe: FoeId,
    pub opened: Day,
    pub needs: Wins,
    /// Visits of captains, by what came of each.
    pub won: u32,
    pub beaten: u32,
    pub no_way_there: u32,
    pub did_not_dare: u32,
}

/// Whose deed a line of the log is.
pub(super) fn place(captain: CaptainId) -> Place {
    captain.0.as_u128() as usize - 1
}
