//! The game in plain words: what a gun or a part does, what a choice or a
//! lock wants, why something was not done, and a line of the log.
//!
//! Every number in here is read from the tables of `content/`, so the words
//! change with the balance.

use super::scene::Scene;
use crate::app::atlas::base::model::{DockRefusal, Good, OutpostLevel, OutpostRefusal};
use crate::app::atlas::base::outpost;
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::locks::LockId;
use crate::app::atlas::content::model::{
    EventOutcome, GunAction, GunSpec, Hit, Knack, PartEffect, Requirement,
};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::{BadGround, Fuel, OUTPOST_SPACING, Salvage};
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::house::bearing::Bearing;
use crate::app::atlas::house::model::{Deed, LogLine};
use crate::app::atlas::service::command::CaptainRefusal;
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::model::{Item, Mastery, Skill, Skills};
use crate::app::atlas::ui::{count, sector_name};
use crate::app::atlas::unit::{BEAT, Beats, Health, HullPoints, Level, Percent, Spikes};
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::voyage::event::{self, Lack, Price};
use crate::app::atlas::voyage::model::{Cargo, Encounter, HelmRefusal};
use crate::app::atlas::voyage::rumour::{Reach, Ring};
use crate::app::atlas::world::{Coord, Danger, HOME, SiteSlot};

/// How a line is to be taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tone {
    Good,
    Bad,
    Plain,
    /// Worth less than the rest.
    Faint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Said {
    pub tone: Tone,
    pub words: String,
}

pub(super) fn said(tone: Tone, words: impl Into<String>) -> Said {
    Said {
        tone,
        words: words.into(),
    }
}

// Names

/// `a light pulse`, `an eye`, `spare plates`.
pub(super) fn a(name: &str) -> String {
    let is_many = name.ends_with('s') && !name.ends_with("ss") && !name.ends_with("us");
    if is_many || name.starts_with("the ") {
        name.to_string()
    } else if name.starts_with(['a', 'e', 'i', 'o', 'u']) {
        format!("an {name}")
    } else {
        format!("a {name}")
    }
}

/// The same thing once it is known: `the lurk`. Some carry the article in
/// their name.
pub(super) fn the(name: &str) -> String {
    match name.starts_with("the ") {
        true => name.to_string(),
        false => format!("the {name}"),
    }
}

/// The first letter as a sentence starts.
pub(super) fn opening(words: &str) -> String {
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

pub(super) fn item_name(item: Item) -> &'static str {
    match item {
        Item::Gun(gun) => gun.spec().name,
        Item::Part(part) => part.spec().name,
    }
}

pub(super) fn base_name(at: Coord) -> String {
    match at == HOME {
        true => "home".to_string(),
        false => format!("outpost {}", sector_name(at)),
    }
}

/// A base as somebody tells of it: by the name of what was found where it
/// stands, once that has one.
pub(super) fn known_as(scene: &Scene<'_>, base: Coord) -> String {
    let finds = scene.finds(base);
    let main = finds.iter().find(|find| find.slot == SiteSlot::Main);
    match main.and_then(|find| find.name.as_ref()) {
        Some(name) if base != HOME => name.as_str().to_string(),
        Some(_) | None => base_name(base),
    }
}

pub(super) fn level_name(level: OutpostLevel) -> &'static str {
    match level {
        OutpostLevel::Post => "post",
        OutpostLevel::Yard => "yard",
        OutpostLevel::Beacon => "beacon",
    }
}

/// What a level adds to the one before it.
pub(super) fn level_brings(level: OutpostLevel) -> &'static str {
    match level {
        OutpostLevel::Post => {
            "a base: ships launch, mend, refuel and bank here, and nothing near it goes dark"
        }
        OutpostLevel::Yard => "a store, repairs at half the price, and more shelter from the dark",
        OutpostLevel::Beacon => {
            "exact forecasts and free scans around it, and the most shelter from the dark"
        }
    }
}

pub(super) fn system_name(system: System) -> &'static str {
    match system {
        System::Guns => "guns",
        System::Shields => "shields",
        System::Engines => "engines",
        System::Scanner => "scanner",
        System::Medbay => "medbay",
    }
}

/// What power in it buys.
pub(super) fn system_does(system: System) -> &'static str {
    match system {
        System::Guns => "How much power the fitted guns can take between them.",
        System::Shields => {
            "Layers round the ship. One stops one shot, then comes back. Every other level is a new layer, the ones between bring them back sooner."
        }
        System::Engines => "The chance a shot misses, and how soon you can jump out of a fight.",
        System::Scanner => {
            "How much of the enemy you see, what you can read from beside it, and the luck of a search."
        }
        System::Medbay => "Heals whoever stands in it, for as long as you can spare the power.",
    }
}

pub(super) const SKILLS: [Skill; 6] = [
    Skill::Helm,
    Skill::Engines,
    Skill::Shields,
    Skill::Guns,
    Skill::Repair,
    Skill::Fighting,
];

pub(super) fn skill_name(skill: Skill) -> &'static str {
    match skill {
        Skill::Helm => "helm",
        Skill::Engines => "engines",
        Skill::Shields => "shields",
        Skill::Guns => "guns",
        Skill::Repair => "repair",
        Skill::Fighting => "fighting",
    }
}

/// What somebody practised at it changes.
pub(super) fn skill_does(skill: Skill) -> &'static str {
    match skill {
        Skill::Helm | Skill::Engines => "the ship dodges more",
        Skill::Shields => "layers come back sooner",
        Skill::Guns => "guns charge sooner",
        Skill::Repair => "rooms are mended sooner",
        Skill::Fighting => "boarders are beaten sooner",
    }
}

pub(super) fn mastery_name(mastery: Mastery) -> &'static str {
    match mastery {
        Mastery::Green => "green",
        Mastery::Able => "able",
        Mastery::Veteran => "veteran",
    }
}

/// What somebody is known for: the skills they are more than green at, the
/// best first. "green" for a new hand.
pub(super) fn known_for(skills: &Skills) -> String {
    let mut good: Vec<(Mastery, Skill)> = SKILLS
        .into_iter()
        .map(|skill| (skills.practice(skill).mastery(), skill))
        .filter(|(mastery, _)| *mastery > Mastery::Green)
        .collect();
    good.sort_by_key(|(mastery, _)| std::cmp::Reverse(*mastery));
    match good.is_empty() {
        true => "green".to_string(),
        false => good
            .into_iter()
            .map(|(mastery, skill)| format!("{} {}", mastery_name(mastery), skill_name(skill)))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

// What things do

/// Beats as somebody waits them out.
pub(super) fn seconds(beats: Beats) -> String {
    let millis = u128::from(beats.0) * BEAT.as_millis();
    format!("{}s", millis.div_ceil(1000))
}

/// What a gun does, a sentence each, and last the rule it bends.
pub(super) fn gun_does(gun: &GunSpec) -> Vec<String> {
    let mut lines = action_does(gun.action);
    lines.extend(knack_does(gun.knack));
    lines
}

fn action_does(action: GunAction) -> Vec<String> {
    match action {
        GunAction::Pulse { shots: 1, hit } => vec![
            "One shot at the room you aim at. A shield layer stops it.".to_string(),
            hit_words(hit, "It"),
        ],
        GunAction::Pulse { shots, hit } => vec![
            format!(
                "{} shots at the room you aim at, one after another. A layer stops each.",
                opening(&spelled(shots.into()))
            ),
            hit_words(hit, "Each"),
        ],
        GunAction::Spike { hit } => vec![
            "Goes straight through shields. Every shot uses up a spike.".to_string(),
            hit_words(hit, "It"),
        ],
        GunAction::Cutter { hit, weakened } => vec![
            format!(
                "A line from one room to another: everything on it is cut. Nothing stops it, each layer takes {}% off.",
                weakened.0
            ),
            hit_words(hit, "It"),
        ],
        GunAction::Jammer { power, lasts } => vec![format!(
            "No damage. Knocks {} power out of the room it hits for {}, shields or no shields. Aimed at the shields, it opens them.",
            power.0,
            seconds(lasts)
        )],
        GunAction::Scatter { shots, hit } => vec![
            format!(
                "{} shots at once, each at a room it picks itself. A layer stops each.",
                opening(&spelled(shots.into()))
            ),
            hit_words(hit, "Each"),
        ],
        GunAction::Brood { motes } => vec![format!(
            "Throws {} aboard. A layer stops the whole throw.",
            count(u32::from(motes), "mote", "motes")
        )],
    }
}

/// What a gun of the stations does that no other does.
fn knack_does(knack: Knack) -> Option<String> {
    match knack {
        Knack::Plain => None,
        Knack::WaitsOutside => Some(
            "Its shots wait outside a shut shell and land when it opens, past the shields."
                .to_string(),
        ),
        Knack::TurnsBack => {
            Some("Fired while a shot is coming at you, it turns the heaviest one back.".to_string())
        }
        Knack::Borrows { most } => Some(format!(
            "A layer it takes down goes up on your shield, {} at most.",
            spelled(most.0.into())
        )),
        Knack::SavesUp { most } => Some(format!(
            "Held, it saves up to {} shots and fires them together. Cut its power and they are gone.",
            spelled(most.into())
        )),
        Knack::BurnsHull(HullPoints(n)) => Some(format!(
            "Takes no power. Every shot costs {n} of your own hull."
        )),
        Knack::GoesNextDoor => {
            Some("The rooms behind every door of the one it hits break as well.".to_string())
        }
    }
}

/// What a gun is the answer to.
pub(super) fn gun_answers(action: GunAction) -> &'static str {
    match action {
        GunAction::Pulse { shots: 1, .. } => "Good against one thin shell, or a hull laid bare.",
        GunAction::Pulse { .. } => "Good for stripping layers before a heavier shot.",
        GunAction::Spike { .. } => "Good against a thick shell, or for one part that has to go.",
        GunAction::Cutter { .. } => "Good against a bare body with its parts in a row.",
        GunAction::Jammer { .. } => "Good against a shell in the way, or a gun about to fire.",
        GunAction::Scatter { .. } => "Good against whatever dodges.",
        GunAction::Brood { .. } => "Good for keeping their hands full.",
    }
}

/// A gun in a few words, for a card and for comparing.
pub(super) fn gun_in_brief(action: GunAction) -> String {
    let (what, hit) = match action {
        GunAction::Pulse { shots: 1, hit } => ("a shot".to_string(), hit),
        GunAction::Pulse { shots, hit } => (format!("{shots} shots"), hit),
        GunAction::Spike { hit } => ("through shields".to_string(), hit),
        GunAction::Cutter { hit, .. } => ("across rooms".to_string(), hit),
        GunAction::Scatter { shots, hit } => (format!("{shots} at once"), hit),
        GunAction::Jammer { power, lasts } => {
            return format!("jams {} power {}", power.0, seconds(lasts));
        }
        GunAction::Brood { motes } => {
            return format!("throws {}", count(motes.into(), "mote", "motes"));
        }
    };
    let mut words = what;
    if hit.hull.0 > 0 {
        words.push_str(&format!(", hull {}", hit.hull.0));
    }
    if hit.leaves_static > Percent(0) {
        words.push_str(", static");
    }
    words
}

fn hit_words(hit: Hit, what: &str) -> String {
    let mut takes = Vec::new();
    if hit.hull.0 > 0 {
        takes.push(format!("{} off the hull", hit.hull.0));
    }
    if hit.room.0 > 0 {
        takes.push(format!(
            "{} off the room",
            count(hit.room.0.into(), "level", "levels")
        ));
    }
    if hit.crew.0 > 0 {
        takes.push(format!("{} off anybody in it", hit.crew.0));
    }
    let damage = match takes.is_empty() {
        true => format!("{what} does no damage"),
        false => format!("{what} takes {}", listed(&takes)),
    };
    match hit.leaves_static {
        Percent(0) => format!("{damage}."),
        Percent(100) => format!("{damage}, and leaves static."),
        Percent(odds) => format!("{damage}, and leaves static {odds} times in 100."),
    }
}

/// What a part changes, a sentence each.
pub(super) fn part_does(part: PartId) -> Vec<String> {
    let effect = match part.spec().effect {
        PartEffect::HalvesCondition => {
            "In a storm, what the storm does to the fight counts half for you.".to_string()
        }
        PartEffect::FreeScanner(Level(n)) => format!(
            "The scanner sees {} further than its power, and even with none.",
            count(n.into(), "level", "levels")
        ),
        PartEffect::SpareLayers(layers) => format!(
            "Every fight starts with {} over your own. Shot off, they are gone until the next.",
            count(layers.0.into(), "shield layer", "shield layers")
        ),
        PartEffect::FasterGuns(Percent(n)) => format!("Every gun charges {n}% faster."),
        PartEffect::FasterDrive(Percent(n)) => {
            format!("The jump drive charges {n}% faster: you leave a bad fight sooner.")
        }
        PartEffect::SlowerStatic(Percent(n)) => {
            format!("Static crawls to the next room {n}% more slowly.")
        }
        PartEffect::FasterRepair(Percent(n)) => format!("Crew mend rooms {n}% faster."),
        PartEffect::KeepsStaticOut(system) => format!(
            "Static never gets into the room of the {}.",
            system_name(system)
        ),
        PartEffect::GunsKeepCharge => {
            "Guns with no power keep their charge. One you switch off goes on charging, half as fast, while the gun room works."
                .to_string()
        }
        PartEffect::EnginesAtOnce => {
            "Power you give the engines counts at once, not a level at a time.".to_string()
        }
        PartEffect::LayersForCrew => {
            "A shot that goes through your shield takes a layer down and hurts nobody.".to_string()
        }
        PartEffect::StopsLines => {
            "A line cut across your ship stops in the first room it hits.".to_string()
        }
        PartEffect::StaticPowers(most) => {
            format!(
                "Every room with static in it gives two power, {} at most.",
                spelled(most.0.into())
            )
        }
        PartEffect::ChokesBoarders(Health(n)) => {
            format!("Boarders lose {n} health a beat in the room of a system without power.")
        }
        PartEffect::Key => "A key. It does nothing in a fight.".to_string(),
        PartEffect::CarriesWrecks => {
            "A wreck's cargo comes along whole, however full the hold is.".to_string()
        }
        PartEffect::MoreSalvage(Percent(n)) => {
            format!("{n}% more salvage from everything you clear.")
        }
        PartEffect::SlipsPast(Percent(n)) => {
            format!("{n} times in 100 the ship slips past a nest unseen. The sector stays dark.")
        }
        PartEffect::BiggerTank(Fuel(n)) => format!("Room for {n} more jumps in the tank."),
    };
    let wanted = Requirement::Part(part);
    let mut lines = vec![effect];
    let opens: Vec<String> = LockId::ALL
        .into_iter()
        .map(LockId::spec)
        .filter(|lock| lock.needs == wanted)
        .map(|lock| format!("every {}", lock.name))
        .collect();
    if !opens.is_empty() {
        lines.push(format!("On the map it opens {}.", listed(&opens)));
    }
    let is_asked_for = EventId::ALL.into_iter().any(|event| {
        let choices = event.spec().bold;
        choices.iter().any(|choice| choice.needs == Some(wanted))
    });
    if is_asked_for {
        lines.push("Some events have a choice only for a ship with one.".to_string());
    }
    lines
}

pub(super) fn item_does(item: Item) -> Vec<String> {
    match item {
        Item::Gun(gun) => gun_does(gun.spec()),
        Item::Part(part) => part_does(part),
    }
}

/// `needs scanner level 2`, as a greyed choice says it.
pub(super) fn needs(requirement: Requirement) -> String {
    match requirement {
        Requirement::Part(part) => format!("needs {} fitted", a(part.spec().name)),
        Requirement::System { system, at_least } => {
            format!("needs {} level {}", system_name(system), at_least.0)
        }
        Requirement::Crew { skill, at_least } => match at_least {
            Mastery::Green => "needs somebody aboard".to_string(),
            Mastery::Able => format!("needs somebody able at {}", at_skill(skill)),
            Mastery::Veteran => format!("needs a veteran at {}", at_skill(skill)),
        },
    }
}

/// What a choice is sure to cost: `2 fuel and a hurt hand`. `None` where
/// nothing is sure: what only may come is the bet, and not a price.
pub(super) fn sure_price(outcomes: &[EventOutcome]) -> Option<String> {
    let prices: Vec<String> = event::sure_prices(outcomes)
        .into_iter()
        .map(|price| match price {
            Price::Fuel(Fuel(n)) => format!("{n} fuel"),
            Price::Salvage(Salvage(n)) => format!("{n} salvage"),
            Price::Hull(HullPoints(n)) => format!("{n} hull"),
            Price::HurtHand => "a hurt hand".to_string(),
        })
        .collect();
    (!prices.is_empty()).then(|| listed(&prices))
}

/// What a ship is short of for a choice, as the end of a sentence about it.
pub(super) fn lacks(lack: Lack) -> String {
    match lack {
        Lack::Needs(requirement) => needs(requirement),
        Lack::Salvage(cost) => format!("costs {} salvage from the hold", cost.0),
        Lack::Fuel(cost) => format!("costs {} fuel", cost.0),
    }
}

fn at_skill(skill: Skill) -> &'static str {
    match skill {
        Skill::Helm => "the helm",
        Skill::Engines => "the engines",
        Skill::Shields => "the shields",
        Skill::Guns => "the guns",
        Skill::Repair => "repair",
        Skill::Fighting => "fighting",
    }
}

/// What a danger means for whoever jumps in.
pub(super) fn danger_means(danger: Danger) -> &'static str {
    match danger {
        Danger::Quiet => "An event, or only the site. Now and then a nest.",
        Danger::Rough => "Most likely a nest.",
        Danger::Storm => "Almost surely a strong nest, in a storm that bends the fight.",
    }
}

// Amounts

/// Small numbers as words, for a sentence.
fn spelled(n: u32) -> String {
    const SMALL: [&str; 10] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    let small = (n as usize).checked_sub(1).and_then(|at| SMALL.get(at));
    small.map_or_else(|| n.to_string(), |word| word.to_string())
}

/// `a, b and c`.
pub(super) fn listed(things: &[String]) -> String {
    match things {
        [] => "nothing".to_string(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// `18 salvage and a light pulse`; `None` for an empty hold.
pub(super) fn cargo(cargo: &Cargo) -> Option<String> {
    let mut things = Vec::new();
    if cargo.salvage > Salvage(0) {
        things.push(format!("{} salvage", cargo.salvage.0));
    }
    things.extend(cargo.items.iter().map(|item| a(item_name(*item))));
    (!things.is_empty()).then(|| listed(&things))
}

pub(super) fn good_name(good: &Good) -> String {
    match good {
        Good::Item(item) => item_name(*item).to_string(),
        Good::Spikes(Spikes(n)) => count((*n).into(), "spike", "spikes"),
        Good::Crew(recruit) => recruit.name.0.clone(),
        Good::Design(design) => format!("{} hull", design.spec().name),
    }
}

/// How somebody is.
pub(super) fn health_word(health: Health) -> &'static str {
    match health.0 {
        100.. => "well",
        67..=99 => "bruised",
        34..=66 => "hurt",
        0..=33 => "badly hurt",
    }
}

// Refusals

pub(super) fn refused(refusal: CaptainRefusal) -> String {
    match refusal {
        CaptainRefusal::Helm(refusal) => helm_refused(refusal),
        CaptainRefusal::Dock(refusal) => dock_refused(refusal),
        CaptainRefusal::Outpost(refusal) => outpost_refused(refusal),
        CaptainRefusal::NotAtTheHelm => {
            "Another session of yours has the helm. This one only looks.".to_string()
        }
        CaptainRefusal::NoFight => "There is no fight to finish.".to_string(),
        CaptainRefusal::NotFound => "Nobody has found that yet.".to_string(),
        CaptainRefusal::NotTheFinder => "Only its finder can name it.".to_string(),
        CaptainRefusal::AlreadyNamed => "It has a name already.".to_string(),
        CaptainRefusal::NoReport => "That report has been read.".to_string(),
    }
}

pub(super) fn helm_refused(refusal: HelmRefusal) -> String {
    match refusal {
        HelmRefusal::WorldClosed => "The atlas is finished. Ships only come home.".to_string(),
        HelmRefusal::NotDocked => "The ship has to be docked for that.".to_string(),
        HelmRefusal::NotOut => "The ship is not out. Launch it first.".to_string(),
        HelmRefusal::NotAdrift => "The ship is not adrift.".to_string(),
        HelmRefusal::Busy => "First deal with what is here.".to_string(),
        HelmRefusal::NotABase { .. } => "There is no base here.".to_string(),
        HelmRefusal::NoLitWay { to } => format!(
            "Dark lies across the road to {}. Fly the gap and light it.",
            base_name(to)
        ),
        HelmRefusal::NeedsRepair => "The hull is broken. Repair it first.".to_string(),
        HelmRefusal::NoCrew => "Nobody is aboard. Hire somebody first.".to_string(),
        HelmRefusal::NoFuel => "Not enough fuel.".to_string(),
        HelmRefusal::NotBeside { .. } => {
            "Too far: a jump goes to a sector beside the ship.".to_string()
        }
        HelmRefusal::WeakScanner { needs } => {
            format!("Reading this one needs scanner level {}.", needs.0)
        }
        HelmRefusal::NothingToScan => "Nothing more to find here.".to_string(),
        HelmRefusal::NoSuchChoice => "Your ship cannot do that.".to_string(),
        HelmRefusal::NoLock => "Nothing is locked here.".to_string(),
        HelmRefusal::LockWants(lock) => {
            format!("The {} {}.", lock.spec().name, needs(lock.spec().needs))
        }
        HelmRefusal::OutOfRange { distance, tank } => format!(
            "{} away, and fuel for {}.",
            count(distance.0.into(), "sector", "sectors"),
            tank.0
        ),
        HelmRefusal::NothingThere => "There is nothing to find there.".to_string(),
        HelmRefusal::NoSiege => "Nothing is besieging this place.".to_string(),
        HelmRefusal::NotDim => "The dark is not on this sector.".to_string(),
        HelmRefusal::AlreadyWon => "You have won yours. The rest is for the others.".to_string(),
        HelmRefusal::TriedToday => "You have tried this one today. Tomorrow again.".to_string(),
        HelmRefusal::NotSinging => "That one is silent.".to_string(),
        HelmRefusal::NoFix => {
            "Only static here. Nobody can face it before the house has its fix.".to_string()
        }
        HelmRefusal::NobodyAdrift => "Nobody is adrift here.".to_string(),
        HelmRefusal::NoStation => "No counter is open here.".to_string(),
        HelmRefusal::NotKept => "They do not keep that here.".to_string(),
        HelmRefusal::NotEnoughSalvage { cost, have } => {
            format!("It costs {} salvage and the bank has {}.", cost.0, have.0)
        }
        HelmRefusal::HoldFull => "The hold has no room for one more thing.".to_string(),
        HelmRefusal::HaveOne => {
            "You have one already: aboard, in the locker, or in your wreck. If it is in the wreck, recover it."
                .to_string()
        }
        HelmRefusal::RoadHome => {
            "The way home is open: take the ship there, it is free.".to_string()
        }
    }
}

/// What making the hull whole costs right now.
pub(super) fn full_repair(price: Salvage) -> String {
    match price {
        Salvage(0) => "A full repair is free today.".to_string(),
        Salvage(price) => format!("A full repair costs {price} salvage."),
    }
}

pub(super) fn dock_refused(refusal: DockRefusal) -> String {
    match refusal {
        DockRefusal::NotDocked => "Only at a base.".to_string(),
        DockRefusal::NotABase => "This outpost has fallen. The ship can only leave.".to_string(),
        DockRefusal::NoLitWay => {
            "Dark lies across the road there. Fly the gap and light it.".to_string()
        }
        DockRefusal::NothingToDo => "No need for it.".to_string(),
        DockRefusal::NotEnoughSalvage { cost, have } => {
            format!("That costs {} salvage and you have {}.", cost.0, have.0)
        }
        DockRefusal::NoSuchThing => "It is not there any more.".to_string(),
        DockRefusal::NoFreeSlot => "Every slot is taken. Take something out first.".to_string(),
        DockRefusal::FittedAlready => {
            "The ship has one fitted already, and it takes one of each.".to_string()
        }
        DockRefusal::NoStore => "This base has no store.".to_string(),
        DockRefusal::BoughtAlready => "You bought it today.".to_string(),
        DockRefusal::CrewFull => "There is no berth free.".to_string(),
        DockRefusal::LastCrew => "The last two of a crew stay.".to_string(),
        DockRefusal::FullSize => "It is as good as it gets.".to_string(),
        DockRefusal::Design => "You have that design.".to_string(),
    }
}

pub(super) fn outpost_refused(refusal: OutpostRefusal) -> String {
    match refusal {
        OutpostRefusal::BadGround(BadGround::Dark) => {
            "An outpost needs a lit sector to stand on.".to_string()
        }
        OutpostRefusal::BadGround(BadGround::TooClose { to }) => format!(
            "Too close to {}: outposts stand {} apart.",
            base_name(to),
            OUTPOST_SPACING.0
        ),
        OutpostRefusal::OnStation => {
            "A station stands here. Nobody builds on a keeper's doorstep.".to_string()
        }
        OutpostRefusal::NotThere => "Fly there first: it is started on the spot.".to_string(),
        OutpostRefusal::NoOutpost => "There is no outpost here.".to_string(),
        OutpostRefusal::FullSize => "This beacon is as big as they get.".to_string(),
        OutpostRefusal::WorldClosed => "The atlas is finished.".to_string(),
        OutpostRefusal::NotEnoughSalvage { cost, have } => {
            format!("It takes {} salvage and you have {}.", cost.0, have.0)
        }
    }
}

pub(super) fn ending(end: FightEnd, foe: &str) -> String {
    let foe = opening(&the(foe));
    match end {
        FightEnd::Won => format!("{foe} is beaten."),
        FightEnd::Left => format!("You got away. {foe} is still there."),
        FightEnd::FoeLeft => format!("{foe} got away, and it will be back."),
        FightEnd::HullLost => "The hull gave way.".to_string(),
        FightEnd::CrewLost => "Nobody was left alive aboard.".to_string(),
    }
}

// The front

/// `three sectors past Cold Lantern`: ground beyond the base nearest to it.
pub(super) fn sectors_past(scene: &Scene<'_>, sectors: &[Coord], past: Coord) -> String {
    let n = sectors.len() as u32;
    format!(
        "{} {} past {}",
        spelled(n),
        match n {
            1 => "sector",
            _ => "sectors",
        },
        known_as(scene, past)
    )
}

// Rumours

/// `north-east of Cold Lantern`: from the base nearest to it.
fn from_a_base(scene: &Scene<'_>, at: Coord) -> String {
    let (base, _) = outpost::bases(scene.map()).nearest(at);
    let along = |to: u8, from: u8| i32::from(to) - i32::from(from);
    let (across, down) = (along(at.x(), base.x()), along(at.y(), base.y()));
    // The lesser of the two counts from half of the greater on.
    let counts = |this: i32, other: i32| this != 0 && this.abs() * 2 >= other.abs();
    let tall = counts(down, across).then_some(if down < 0 { "north" } else { "south" });
    let wide = counts(across, down).then_some(if across < 0 { "west" } else { "east" });
    let base = known_as(scene, base);
    match (tall, wide) {
        (Some(tall), Some(wide)) => format!("{tall}-{wide} of {base}"),
        (Some(way), None) | (None, Some(way)) => format!("{way} of {base}"),
        (None, None) => format!("close to {base}"),
    }
}

/// A rumour, at the moment it is heard. `who` is "You" or "They".
pub(super) fn heard(scene: &Scene<'_>, who: &str, ring: Ring) -> Said {
    let place = from_a_base(scene, ring.middle);
    said(
        Tone::Good,
        match ring.reach {
            Reach::Vague => format!(
                "{who} heard of a station somewhere {place}. Your chart has a ring round it."
            ),
            Reach::Close => format!(
                "{who} heard more of a station {place}. The ring on your chart is smaller now."
            ),
            Reach::Exact => format!(
                "{who} heard just where a station is: {}, {place}. Your chart has it.",
                sector_name(ring.middle)
            ),
        },
    )
}

/// What the rings round a sector say of it. One that is found already
/// (`is_found`) cannot be what they are about.
pub(super) fn ringed(rings: &[Ring], is_found: bool) -> Option<Said> {
    let what = match rings {
        [] => return None,
        [_] => "a station".to_string(),
        [_, ..] => format!("{} stations", spelled(rings.len() as u32)),
    };
    let is_exact = rings.iter().any(|ring| ring.reach == Reach::Exact);
    Some(match (is_found, is_exact) {
        (true, _) => said(
            Tone::Faint,
            format!("You heard of {what} somewhere round here."),
        ),
        (false, true) => said(Tone::Good, "You heard that a station is right here."),
        (false, false) => said(
            Tone::Good,
            format!("You heard of {what} somewhere in here."),
        ),
    })
}

// The log

/// A line of the house's news. `None` for one that the line beside it tells
/// better: whoever lights a sector finds what is there.
pub(super) fn deed(scene: &Scene<'_>, line: &LogLine) -> Option<Said> {
    let who = scene.who(line.captain);
    let mine = line.captain == Some(scene.me);
    let site = |at: Coord, slot: SiteSlot| {
        let site = scene.map().world.sector(at).site(slot);
        site.map(|site| a(site.kind.label()))
    };
    let own = |tone| match mine {
        true => Tone::Good,
        false => tone,
    };
    Some(match &line.deed {
        Deed::Scouted { at } => {
            // By what was there, which the world knows, and not by how the
            // sector stands now: the line stays as it was written.
            let found = match encounter::holds(&scene.map().world, *at).encounter {
                Encounter::Nest(foe) => a(foe.spec().name),
                Encounter::Event(_) => "something waiting".to_string(),
                Encounter::Still => "nobody".to_string(),
                // Nobody was there: the fix put it on the chart.
                Encounter::OldSignal => {
                    return Some(said(
                        Tone::Good,
                        format!("The source is at {}.", sector_name(*at)),
                    ));
                }
            };
            said(
                own(Tone::Faint),
                format!("{who} scouted {} and found {found}.", sector_name(*at)),
            )
        }
        Deed::Lit { at } => said(
            own(Tone::Plain),
            match site(*at, SiteSlot::Main) {
                Some(site) => format!("{who} lit {} and found {site}.", sector_name(*at)),
                None => format!("{who} lit {}.", sector_name(*at)),
            },
        ),
        Deed::Held { at } => said(
            own(Tone::Plain),
            format!("{who} held {} against the dark.", sector_name(*at)),
        ),
        Deed::TakenBack { at } => said(
            own(Tone::Plain),
            format!("{who} took {} back from the dark.", sector_name(*at)),
        ),
        Deed::WentDim { past, sectors } => said(
            Tone::Bad,
            format!("The dark is on {}.", sectors_past(scene, sectors, *past)),
        ),
        Deed::Lost { past, sectors } => said(
            Tone::Bad,
            format!("The dark took {}.", sectors_past(scene, sectors, *past)),
        ),
        Deed::Found { at, slot } => match slot {
            SiteSlot::Main => return None,
            SiteSlot::Hidden(_) => said(
                own(Tone::Plain),
                format!(
                    "{who} found {} hidden at {}.",
                    site(*at, *slot).unwrap_or_else(|| "something".to_string()),
                    sector_name(*at)
                ),
            ),
        },
        Deed::Named { at, slot } => {
            let find = scene.finds(*at).iter().find(|find| find.slot == *slot);
            let name = find.and_then(|find| find.name.as_ref());
            said(
                own(Tone::Plain),
                match name {
                    Some(name) => format!("{who} named {}: {}.", sector_name(*at), name.as_str()),
                    None => format!("{who} named what is at {}.", sector_name(*at)),
                },
            )
        }
        Deed::LockOpened { at, lock } => said(
            own(Tone::Plain),
            format!(
                "{who} opened the {} at {}.",
                lock.spec().name,
                sector_name(*at)
            ),
        ),
        Deed::CrewLost { at, name } => said(
            Tone::Bad,
            match mine {
                true => format!("{} of your crew died at {}.", name.0, sector_name(*at)),
                false => format!("{} of {who}'s crew died at {}.", name.0, sector_name(*at)),
            },
        ),
        Deed::Wrecked {
            at,
            by,
            cargo: lost,
        } => {
            let fell = format!(
                "{who} lost to {} at {}",
                a(by.spec().name),
                sector_name(*at)
            );
            said(
                Tone::Bad,
                match cargo(lost) {
                    Some(lost) => format!("{fell} and left {lost} there."),
                    None => format!("{fell}."),
                },
            )
        }
        Deed::WreckRecovered { at, owner, .. } => {
            let at = sector_name(*at);
            match owner {
                Some(owner) if line.captain == Some(*owner) => said(
                    own(Tone::Plain),
                    format!("{who} got back what was lost at {at}."),
                ),
                Some(owner) if *owner == scene.me => said(
                    Tone::Good,
                    format!("{who} recovered your wreck at {at}. Half of it is in your bank."),
                ),
                Some(owner) => said(
                    own(Tone::Plain),
                    format!(
                        "{who} recovered {}'s wreck at {at}.",
                        scene.whom(Some(*owner))
                    ),
                ),
                None => said(
                    own(Tone::Plain),
                    format!("{who} recovered an old wreck at {at}."),
                ),
            }
        }
        Deed::WentAdrift { at } => said(
            Tone::Bad,
            format!("{who} ran out of fuel at {}.", sector_name(*at)),
        ),
        Deed::FuelPassed { at, to, fuel } => said(
            match *to == scene.me {
                true => Tone::Good,
                false => own(Tone::Plain),
            },
            format!(
                "{who} brought {} {} fuel at {}.",
                scene.whom(Some(*to)),
                fuel.0,
                sector_name(*at)
            ),
        ),
        Deed::OutpostStarted { at } => said(
            own(Tone::Plain),
            format!("{who} started an outpost at {}.", sector_name(*at)),
        ),
        Deed::OutpostGiven { at, salvage } => said(
            own(Tone::Faint),
            format!("{who} gave {} salvage to {}.", salvage.0, base_name(*at)),
        ),
        Deed::OutpostStood { at } => said(
            Tone::Good,
            format!(
                "{} stands. Ships leave from it now.",
                opening(&base_name(*at))
            ),
        ),
        Deed::OutpostRaised { at, to } => said(
            Tone::Good,
            format!("{} is a {} now.", opening(&base_name(*at)), level_name(*to)),
        ),
        Deed::WaveBeaten { at, .. } => said(
            own(Tone::Plain),
            format!("{who} beat a wave at {}.", base_name(*at)),
        ),
        Deed::BearingTaken { nth, .. } => said(
            own(Tone::Plain),
            format!(
                "{who} took a bearing, {} of {}.",
                nth.get(),
                Bearing::FIX.get()
            ),
        ),
        Deed::FixMade => said(Tone::Good, "The house has a fix on the source."),
        Deed::VoiceBeaten { voice } => said(
            own(Tone::Plain),
            format!("{who} won against {}.", voice.name()),
        ),
        Deed::HeartBeaten => said(
            own(Tone::Plain),
            format!("{who} won against the heart of the Old Signal."),
        ),
        Deed::WorldOpened => said(Tone::Good, "A new map opened. All of it is dark."),
        Deed::SiegeOpened { at, needs, .. } => said(
            Tone::Bad,
            format!(
                "The dark moved on {}. Holding it takes {}.",
                base_name(*at),
                count(needs.0.into(), "win", "wins")
            ),
        ),
        Deed::SiegeHeld { at, .. } => said(
            Tone::Good,
            format!(
                "{} was held. Every defender is paid.",
                opening(&base_name(*at))
            ),
        ),
        Deed::SiegeLost { at, .. } => said(
            Tone::Bad,
            format!(
                "{} fell. It has to be paid for again.",
                opening(&base_name(*at))
            ),
        ),
        Deed::VoiceSilenced { voice } => {
            said(Tone::Good, format!("{} is silent.", opening(voice.name())))
        }
        Deed::VoiceReturned { voice } => {
            said(Tone::Bad, format!("{} is back.", opening(voice.name())))
        }
        Deed::HeartOpened { .. } => said(
            Tone::Good,
            "Every voice is silent. The heart of the Old Signal is open.",
        ),
        Deed::HeartShut => said(
            Tone::Bad,
            "The heart is shut again, and the voices are back.",
        ),
        Deed::HeartFell => said(Tone::Good, "The Old Signal fell. The atlas is finished."),
    })
}
