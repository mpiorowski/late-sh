//! Contract. The shape of everything the tables of this folder hold. The
//! tables are data and the rules live elsewhere: a rule reads a `*Spec` and
//! matches on the closed enums here ([`GunAction`], [`PartEffect`],
//! [`ConditionRule`], [`Habit`], [`Effect`]), never on an id. So a new
//! entry in a table needs no change outside `content/`, and a new way for
//! one to behave does not compile until its rule is written.
//!
//! An id's variant is what is stored in a captain's row, in snake case:
//! renaming one is a migration.

use super::foes::FoeId;
use super::guns::GunId;
use super::hulls::HullId;
use super::parts::PartId;
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::ship::blueprint::{Blueprint, System};
use crate::app::atlas::ship::model::{Item, Mastery, Skill, SystemLevels};
use crate::app::atlas::unit::{Beats, Health, HullPoints, Layers, Level, Percent, Power, Spikes};
use crate::app::atlas::world::Distance;

/// How far out something belongs, nearest first. `voyage::encounter` maps a
/// sector to one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tier {
    /// Around home.
    Near,
    /// Half way to the wall.
    Mid,
    /// Up to the wall.
    Far,
    /// Past it.
    Deep,
    /// At the source, and met nowhere else.
    Source,
}

/// A ship somebody can fly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HullSpec {
    pub name: &'static str,
    /// One line on what it is for.
    pub blurb: &'static str,
    pub blueprint: Blueprint,
    pub hull: HullPoints,
    pub crew_limit: u8,
    pub gun_slots: u8,
    pub part_slots: u8,
    pub tank: Fuel,
    pub hold: Hold,
    /// The most spikes it carries. They take no room in the hold.
    pub spikes: Spikes,
    pub from: HullFrom,
}

/// What a trip can carry home.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hold {
    pub salvage: Salvage,
    /// Loose guns and parts, one each.
    pub items: u8,
}

/// How a captain comes by a design.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HullFrom {
    /// Everyone's first.
    Start,
    /// Any store that is good enough.
    Sold { price: Salvage, tier: Tier },
    /// Never sold: an event or a lock gives it ([`Effect::Design`]).
    Found,
}

/// What everybody starts with, in every world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirstShip {
    pub design: HullId,
    pub systems: SystemLevels,
    pub guns: &'static [GunId],
    pub parts: &'static [PartId],
    /// One of a crew each, able at this and green at the rest.
    pub crew: &'static [Skill],
    pub spikes: Spikes,
}

/// A gun, or what a body fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GunSpec {
    pub name: &'static str,
    pub blurb: &'static str,
    pub action: GunAction,
    pub knack: Knack,
    /// All of it or the gun is off.
    pub power: Power,
    /// Beats to a full charge with nobody helping.
    pub charge: Beats,
    pub market: Market,
}

/// What a gun does when it fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GunAction {
    /// `shots` one after another at one room. A layer stops each.
    Pulse { shots: u8, hit: Hit },
    /// Goes through shields. Uses up one spike.
    Spike { hit: Hit },
    /// A line from one room to another ([`Aim::Line`]): every room it
    /// crosses takes the hit. Each layer that is up takes `weakened` off
    /// its damage and none stops it.
    ///
    /// [`Aim::Line`]: crate::app::atlas::fight::model::Aim::Line
    Cutter { hit: Hit, weakened: Percent },
    /// No damage. Knocks `power` out of the room it hits for `lasts`. A
    /// layer does not stop it; aimed at the shields it drops theirs.
    Jammer { power: Power, lasts: Beats },
    /// `shots` at once, each at a room it picks itself. A layer stops each.
    Scatter { shots: u8, hit: Hit },
    /// Throws motes aboard, into the room it hits. A layer stops the whole
    /// throw. For bodies alone: a captain does not board.
    Brood { motes: u8 },
}

/// The rule of a fight a gun bends, over and above what it does. All but the
/// signature guns of the stations are plain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knack {
    Plain,
    /// Its shots do not glance off a shut shell: they hang in front of it
    /// and come down on the beat it is no longer shut, past the layers of the
    /// shield. One that did not have to wait is stopped by them as any other.
    WaitsOutside,
    /// As it fires, the heaviest shot the other side has in the air turns
    /// round and flies where this gun is aimed. A throw of motes does not
    /// turn. With nothing in the air to turn it fires its own.
    TurnsBack,
    /// A layer it takes down goes up on its own ship as a spare one, while
    /// there are fewer than `most` of those.
    Borrows {
        most: Layers,
    },
    /// Held, it goes on charging past ready, up to `most` charges, and lets
    /// go of all of them at once.
    SavesUp {
        most: u8,
    },
    /// Every time it fires it takes this much off its own ship's hull. It
    /// never fires the last of it away.
    BurnsHull(HullPoints),
    /// The rooms behind every door of the room it hits lose as many levels as
    /// that one does. The hull is hit once.
    GoesNextDoor,
}

/// What one shot that lands does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub hull: HullPoints,
    /// Levels off the room it hits.
    pub room: Level,
    /// To everybody standing in it.
    pub crew: Health,
    /// The chance it leaves static there.
    pub leaves_static: Percent,
}

/// Who can have a gun.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Market {
    /// Sold, and found from `tier` outward.
    Ships { price: Salvage, tier: Tier },
    /// A signature gun: kept by one kind of station ([`super::stations`],
    /// which has its price) and never on a shelf or in a find.
    Stations,
    /// Part of a body, never loose.
    Bodies,
}

/// A part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartSpec {
    pub name: &'static str,
    pub blurb: &'static str,
    pub effect: PartEffect,
    pub from: PartFrom,
}

/// How a captain comes by a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartFrom {
    /// Found and sold from `tier` outward.
    Stores { price: Salvage, tier: Tier },
    /// A signature part, as [`Market::Stations`] is for a gun.
    Stations,
}

/// The one rule a part bends. Two of the same part do not add up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartEffect {
    // In a fight: `fight/` has the rule.
    /// The sector's condition counts half for this ship.
    HalvesCondition,
    /// The scanner sees this much further than its power, and with none.
    FreeScanner(Level),
    /// The fight starts with this many layers over what the shields can
    /// hold; once shot off they are gone.
    SpareLayers(Layers),
    /// Guns charge this much faster.
    FasterGuns(Percent),
    /// The jump drive charges this much faster.
    FasterDrive(Percent),
    /// Static crawls out of a room this much more slowly.
    SlowerStatic(Percent),
    /// Crew repair this much faster.
    FasterRepair(Percent),
    /// Static never takes the room of this system: it does not settle there
    /// and does not crawl in.
    KeepsStaticOut(System),
    /// A gun without its power keeps the charge it has. One that is switched
    /// off goes on charging, slowly, while its room works and it has a spike
    /// if it takes one. It does not fire until the power is back.
    GunsKeepCharge,
    /// Engines are at what they are given on the beat after, not a level at
    /// a time.
    EnginesAtOnce,
    /// While a layer is up, a hit that comes through the shields hurts nobody:
    /// where it would, it takes a layer down instead.
    LayersForCrew,
    /// A line drawn across this ship stops in the first room it crosses.
    StopsLines,
    /// Rooms with static in them give the reactor power, up to this in all.
    StaticPowers(Power),
    /// Boarders lose this much health a beat in the room of a system that
    /// takes no power.
    ChokesBoarders(Health),

    // On the map: `voyage/` has the rule.
    /// Opens the locks that ask for it ([`Requirement::Part`]) and does
    /// nothing else.
    Key,
    /// A wreck's cargo comes home whole: nothing is lost to its size.
    CarriesWrecks,
    /// This much more salvage from everything cleared.
    MoreSalvage(Percent),
    /// The chance to slip past a nest: the ship passes, and the sector
    /// stays as dark as it was.
    SlipsPast(Percent),
    /// More room in the tank.
    BiggerTank(Fuel),
}

/// An enemy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoeSpec {
    pub name: &'static str,
    pub blurb: &'static str,
    pub nature: Nature,
    /// Its rooms are its parts.
    pub body: Blueprint,
    pub hull: HullPoints,
    pub reactor: Power,
    /// A level is zero exactly where the body has no such room.
    pub systems: SystemLevels,
    pub guns: &'static [GunId],
    pub parts: &'static [PartId],
    pub spikes: Spikes,
    pub habit: Habit,
    /// Its phases, one after the other and round again from the first beat
    /// on. Empty for a foe that is the same all fight long.
    pub rhythm: &'static [Phase],
    pub tier: Tier,
    pub rank: Rank,
    pub loot: Loot,
}

/// One stretch of a foe's rhythm. The three things it can change mean the
/// same for every foe (`fight/numbers.rs` has how much), so what a captain
/// learns of one kind reads the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Phase {
    /// What it is doing, two or three words for the screen.
    pub name: &'static str,
    pub lasts: Beats,
    pub fire: Fire,
    pub guard: Guard,
    pub air: Air,
}

/// What its guns do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fire {
    /// They charge and wait, ready: all of them go off with the next phase.
    Holds,
    Fires,
    /// They charge much faster.
    Pours,
}

/// What a hit does to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    /// Nothing gets as far as a layer but a jam, and a spike, for half.
    Shut,
    Sound,
    /// It takes double off the hull, and breaks no more than ever.
    Open,
}

/// What is in the air about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Air {
    Clear,
    /// Static comes down on one of the captain's systems after another, and
    /// stays where there is power.
    Thick,
}

/// What kind of thing it is, which decides who works its rooms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nature {
    /// Its parts work and mend on their own. It has no helm.
    Glyph,
    /// A hull the static took, with this many motes for a crew. Everything
    /// aboard works by ship rules, the helm included.
    DeadShip { motes: u8 },
}

/// Which of its tier a foe is. A storm sector holds a strong one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rank {
    Plain,
    Strong,
}

/// How a foe fights: what it aims at, and what it does with its power.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Habit {
    /// Always at the same system, whatever else is open.
    Hunts(System),
    /// Leaves static where it feeds best, then puts its power into its
    /// shell and waits.
    Smothers,
    /// Goes where the crew are thinnest, and with motes first. What it has
    /// that goes through a shield looks for whoever is hurt worst.
    Boards,
    /// At whatever is weakest, until its hull is under this much of whole;
    /// then all of its power goes to getting away.
    Runs { under: Percent },
    /// At whatever is weakest, to the end.
    Hungry,
}

/// What beating it brings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loot {
    /// Before the sector's richness.
    pub salvage: Salvage,
    /// The chance of a gun or a part of its tier.
    pub item: Percent,
}

/// How a storm, or the quiet around home, bends the fight in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConditionSpec {
    pub name: &'static str,
    /// The words on the sector's card.
    pub blurb: &'static str,
    pub rule: ConditionRule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConditionRule {
    /// A scanner sees half as far, rounded down.
    HalfSight,
    /// Nobody dodges.
    NoDodging,
    /// Both reactors give this much more.
    MorePower(Power),
    /// Layers take this much longer to come back.
    SlowerShields(Percent),
    /// Static crawls this much sooner.
    FasterStatic(Percent),
    /// Every gun charges this much faster.
    FasterGuns(Percent),
    /// Hands and bodies take this much longer to mend.
    SlowerMending(Percent),
    /// Static settles in a room of each side, any room, this often.
    FallingStatic(Beats),
    /// The foe, and it alone, takes this much longer over its guns, its shell
    /// and its mending, and over its way out.
    DrowsyFoe {
        slower: Percent,
        slower_away: Percent,
    },
}

/// A few lines and a choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventSpec {
    pub title: &'static str,
    /// In the announcer's voice, a line each.
    pub text: &'static [&'static str],
    /// Met from here outward.
    pub tier: Tier,
    /// Offered above the safe choice, in order.
    pub bold: &'static [Choice],
    /// Open to every ship, listed last, and what the autopilot takes. None
    /// of its outcomes is a fight or hurts anybody.
    pub safe: SafeChoice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub label: &'static str,
    /// Without it the choice is not shown.
    pub needs: Option<Requirement>,
    /// At least one.
    pub outcomes: &'static [EventOutcome],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SafeChoice {
    pub label: &'static str,
    /// At least one.
    pub outcomes: &'static [EventOutcome],
}

/// What a ship has to have for a choice or a lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requirement {
    /// Fitted, not loose.
    Part(PartId),
    System {
        system: System,
        at_least: Level,
    },
    /// Somebody alive aboard is this good.
    Crew {
        skill: Skill,
        at_least: Mastery,
    },
}

/// One way a choice can turn out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventOutcome {
    /// Its share among its choice's outcomes, never zero.
    pub weight: u8,
    pub text: &'static str,
    /// In order. The sector is lit after them, or after the fight one of
    /// them starts is won.
    pub effects: &'static [Effect],
}

/// What an outcome or an opened lock does. What does not fit in the hold,
/// the tank or the crew is left behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Salvage(Salvage),
    /// Out of the hold, as much as is there.
    LoseSalvage(Salvage),
    Fuel(Fuel),
    LoseFuel(Fuel),
    Spikes(Spikes),
    /// This one, loose in the hold.
    Item(Item),
    /// Any gun or part of the sector's tier.
    AnyItem,
    Design(HullId),
    Repair(HullPoints),
    /// Never the last of the hull.
    Damage(HullPoints),
    /// One of the crew, picked by luck. Never the last of their health.
    HurtCrew(Health),
    /// Somebody who is able at this asks to come aboard.
    Recruit(Skill),
    /// Whoever is best at it learns more.
    Learn {
        skill: Skill,
        practice: u16,
    },
    /// The dark sectors this near are scouted.
    Reveal(Distance),
    /// The captain hears of the nearest station nobody has found. Nothing
    /// when there is none left to hear of, so it never stands alone.
    Rumour,
    /// A fight. Always the last effect of its outcome.
    Fight(EventFoe),
}

/// Who an event sends at a ship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventFoe {
    Kind(FoeId),
    /// A plain one of the sector's tier.
    Local,
}

/// A thing in a lit sector that stays shut until somebody brings the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockSpec {
    pub name: &'static str,
    /// What the map says it wants: "needs a cutting arm".
    pub wants: &'static str,
    pub needs: Requirement,
    /// The words when it opens.
    pub opened: &'static str,
    /// No fight among them.
    pub inside: &'static [Effect],
}
