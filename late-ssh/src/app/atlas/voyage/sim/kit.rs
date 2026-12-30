//! What a captain puts into the slots of a ship, and what of a shelf or a
//! counter is worth having for it. Pure.
//!
//! A careless captain and the autopilot fit the dearest guns they can feed.
//! One who aims or keeps time looks at what is ahead: how many layers it has
//! up, whether it shuts, how often it is not where the shot is
//! (`pilots::shows`). What that comes to is a rule of thumb of a captain's,
//! and not what a fight will be.

use crate::app::atlas::base::store;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::model::{GunAction, Hit, Knack, Rank, Tier};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::content::stations::Kept;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::fight::pilots::{Hand, Shows, shows};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::{Item, Ship};
use crate::app::atlas::unit::{HullPoints, Level};
use crate::app::atlas::voyage::encounter::{self, Belt};

/// What a ship is fitted out for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Job {
    /// Whatever it may meet: one if it is known, or every plain kind there is
    /// that far out.
    pub foes: Vec<FoeId>,
    /// What has to be aboard for it before anything else, of what they have.
    pub first: Vec<Item>,
}

/// The plain kinds of a belt.
pub(super) fn kinds(belt: Belt) -> Vec<FoeId> {
    let tier = match belt {
        Belt::Near => Tier::Near,
        Belt::Mid => Tier::Mid,
        Belt::Far => Tier::Far,
        Belt::Deep => Tier::Deep,
    };
    encounter::foes(tier, Rank::Plain)
}

/// The thing off a station's counter that makes a fair fight of a voice.
pub(super) fn answer(voice: VoiceId) -> Item {
    match voice {
        VoiceId::Hum => Item::Part(PartId::SaltLine),
        VoiceId::Click => Item::Gun(GunId::PatientKnock),
        VoiceId::Whisper => Item::Part(PartId::LeadCurtain),
        VoiceId::Carrier => Item::Part(PartId::FireDoors),
    }
}

/// The voice a thing is the answer to.
pub(super) fn answers(item: Item) -> Option<VoiceId> {
    VoiceId::ALL
        .into_iter()
        .find(|voice| answer(*voice) == item)
}

pub(super) fn is_fitted(ship: &Ship, item: Item) -> bool {
    match item {
        Item::Gun(gun) => ship.guns.contains(&gun),
        Item::Part(part) => ship.parts.contains(&part),
    }
}

/// Fitted, in the locker or in the hold.
pub(super) fn owns(captain: &Captain, item: Item) -> bool {
    let is_aboard = match &captain.whereabouts {
        Whereabouts::Voyage(voyage) => voyage.cargo.items.contains(&item),
        Whereabouts::Docked { .. }
        | Whereabouts::Expedition(_)
        | Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_) => false,
    };
    is_aboard || is_fitted(&captain.ship, item) || captain.locker.contains(&item)
}

// Guns.

pub(super) fn guns_among(items: &[Item]) -> Vec<GunId> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Gun(gun) => Some(*gun),
            Item::Part(_) => None,
        })
        .collect()
}

/// A gun the routine does something with by itself: it does not wait for a
/// jammer.
pub(super) fn shoots(gun: GunId) -> bool {
    match gun.spec().action {
        GunAction::Pulse { .. }
        | GunAction::Cutter { .. }
        | GunAction::Scatter { .. }
        | GunAction::Spike { .. } => true,
        GunAction::Jammer { .. } | GunAction::Brood { .. } => false,
    }
}

pub(super) fn takes_spikes(gun: GunId) -> bool {
    match gun.spec().action {
        GunAction::Spike { .. } => true,
        GunAction::Pulse { .. }
        | GunAction::Cutter { .. }
        | GunAction::Scatter { .. }
        | GunAction::Jammer { .. }
        | GunAction::Brood { .. } => false,
    }
}

/// How good a set of guns is, by what counts first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Rate {
    /// Guns of `Job::first` in it.
    first: usize,
    /// Two before one, because what one gun strips off a shield grows back,
    /// and then two that need no spikes.
    pair: usize,
    steady: usize,
    /// Salvage for whoever goes by the price, and for the others what of the
    /// foes ahead is gone in a while.
    worth: u32,
}

fn rate(set: &[GunId], hand: Hand, job: &Job) -> Rate {
    let first = set
        .iter()
        .filter(|gun| job.first.contains(&Item::Gun(**gun)));
    let steady = set.iter().filter(|gun| !takes_spikes(**gun));
    Rate {
        first: first.count(),
        pair: set.len().min(2),
        steady: steady.count().min(2),
        worth: match hand {
            Hand::Careless | Hand::Autopilot => set
                .iter()
                .filter_map(|gun| store::worth(Item::Gun(*gun)))
                .map(|worth| worth.0)
                .sum(),
            Hand::Aim | Hand::Timing => job.foes.iter().map(|foe| bite(set, shows(*foe))).sum(),
        },
    }
}

/// Of `guns`, the ones they go into this job with, as many as the ship has
/// slots for and its gun room feeds.
pub(super) fn best_guns(ship: &Ship, guns: &[GunId], hand: Hand, job: &Job) -> Vec<GunId> {
    let slots = usize::from(ship.design.spec().gun_slots);
    let guns: Vec<GunId> = guns.iter().copied().filter(|gun| shoots(*gun)).collect();
    (0..1_u32 << guns.len())
        .map(|picked| {
            let picks = |(place, _): &(u32, &GunId)| picked & (1 << place) != 0;
            (0..)
                .zip(&guns)
                .filter(picks)
                .map(|(_, gun)| *gun)
                .collect::<Vec<GunId>>()
        })
        .filter(|set| {
            let power: u8 = set.iter().map(|gun| gun.spec().power.0).sum();
            set.len() <= slots && power <= ship.systems.guns.0
        })
        .max_by_key(|set| rate(set, hand, job))
        .unwrap_or_default()
}

/// Whether one gun more makes a better set of the ones they have. Whoever
/// looks at what is ahead does not pay for a little.
pub(super) fn is_better_with(
    ship: &Ship,
    guns: &[GunId],
    gun: GunId,
    hand: Hand,
    job: &Job,
) -> bool {
    let best = |guns: &[GunId]| rate(&best_guns(ship, guns, hand, job), hand, job);
    let now = best(guns);
    let with = best(&[guns, &[gun]].concat());
    match hand {
        Hand::Careless | Hand::Autopilot => with > now,
        Hand::Aim | Hand::Timing => {
            let is_another_kind = Rate { worth: 0, ..with } > Rate { worth: 0, ..now };
            is_another_kind || (with.worth > now.worth && with.worth * 4 >= now.worth * 5)
        }
    }
}

/// What a volley does to a foe in a while, in parts of a thousand of its hull,
/// by rule of thumb. All of it waits for the slowest gun, the thinnest shots
/// go first to strip the layers, and what breaks a part counts for half of
/// what comes off the hull.
fn bite(guns: &[GunId], foe: Shows) -> u32 {
    let Some(volley) = guns.iter().map(|gun| gun.spec().charge.0).max() else {
        return 0;
    };
    let mut stopped: Vec<u32> = Vec::new();
    let mut through = 0;
    let mut lines = Vec::new();
    for gun in guns {
        let spec = gun.spec();
        let tells = |hit: Hit| worth(hit, spec.knack, foe) * lands(spec.knack, foe) / 100;
        let reaches = |worth: u32| worth * (100 - foe.dodges) / 100;
        match spec.action {
            GunAction::Pulse { shots, hit } | GunAction::Scatter { shots, hit } => {
                let shots = u32::from(shots) * saved(spec.knack, volley / spec.charge.0);
                stopped.extend((0..shots).map(|_| reaches(tells(hit))));
                stopped.extend(turned(spec.knack, foe).map(reaches));
            }
            GunAction::Spike { hit } => {
                // The one thing a shut shell takes only half of.
                let shut = u32::from(hit.hull.0) * foe.shut / round(foe);
                through += reaches(tells(hit) + shut);
            }
            GunAction::Cutter { hit, weakened } => lines.push((tells(hit), weakened)),
            GunAction::Jammer { .. } | GunAction::Brood { .. } => {}
        }
    }
    stopped.sort_unstable();
    let layers = usize::from(foe.layers);
    let left = layers.saturating_sub(stopped.len()) as u32;
    through += stopped.iter().skip(layers).sum::<u32>();
    for (worth, weakened) in lines {
        through += worth * 100_u32.saturating_sub(u32::from(weakened.0) * left) / 100;
    }
    through * 100_000 / volley / u32::from(foe.hull.0)
}

fn round(foe: Shows) -> u32 {
    foe.shut + foe.sound + foe.open
}

/// A hit past every layer: the hull counts double, and a gun that breaks what
/// is behind the doors too breaks that much more.
fn worth(hit: Hit, knack: Knack, foe: Shows) -> u32 {
    let Level(breaks) = hit.room;
    let rooms = match knack {
        Knack::GoesNextDoor => 1 + foe.joined as u32,
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::BurnsHull(_) => 1,
    };
    let own = match knack {
        Knack::BurnsHull(own) => own,
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::GoesNextDoor => HullPoints(0),
    };
    let hull = hit.hull.0.saturating_sub(own.0);
    2 * u32::from(hull) + u32::from(breaks) * rooms + u32::from(hit.leaves_static.0) / 50
}

/// How much of what it throws tells over a round of the foe's rhythm, in
/// percent: nothing into a shut shell and double into an open one, and what
/// waits outside comes down when it opens.
fn lands(knack: Knack, foe: Shows) -> u32 {
    let double = match knack {
        Knack::WaitsOutside if foe.open > 0 => foe.open + foe.shut,
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => foe.open,
    };
    (foe.sound + 2 * double) * 100 / round(foe)
}

/// Charges in one volley, of `times` it could have had by then.
fn saved(knack: Knack, times: u32) -> u32 {
    match knack {
        Knack::SavesUp { most } => times.clamp(1, u32::from(most)),
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => 1,
    }
}

/// The foe's own shot that comes back with one, if it has any that turn.
fn turned(knack: Knack, foe: Shows) -> Option<u32> {
    match knack {
        Knack::TurnsBack => foe.heaviest.map(|hull| 2 * u32::from(hull.0)),
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => None,
    }
}

// Parts and the counter.

/// The parts they fly with: what has to be aboard, then what is fitted
/// already, then what lies loose. Two of a kind do not add up.
pub(super) fn best_parts(ship: &Ship, loose: &[Item], first: &[Item]) -> Vec<PartId> {
    let part = |item: &Item| match item {
        Item::Part(part) => Some(*part),
        Item::Gun(_) => None,
    };
    let fitted = ship.parts.iter().copied();
    let mut parts: Vec<PartId> = Vec::new();
    for part in first
        .iter()
        .filter_map(part)
        .chain(fitted)
        .chain(loose.iter().filter_map(part))
    {
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    parts.truncate(usize::from(ship.design.spec().part_slots));
    parts
}

/// Whether a thing that lies loose would be of use on this ship.
pub(super) fn is_of_use(ship: &Ship, guns: &[GunId], item: Item, hand: Hand, job: &Job) -> bool {
    match item {
        Item::Gun(gun) => shoots(gun) && is_better_with(ship, guns, gun, hand, job),
        Item::Part(part) => {
            !ship.parts.contains(&part)
                && ship.parts.len() < usize::from(ship.design.spec().part_slots)
        }
    }
}

/// What they buy off a counter with this much in the bank: something they are
/// after for all they have, and otherwise what is of use, with `put_by` left
/// for a bad day.
pub(super) fn to_buy(
    captain: &Captain,
    keeps: &[Kept],
    after: &[Item],
    put_by: Salvage,
    hand: Hand,
    job: &Job,
) -> Option<Kept> {
    let bank = captain.bank.0;
    let guns = [guns_among(&captain.locker), captain.ship.guns.clone()].concat();
    let is_new = |kept: &&Kept| !owns(captain, kept.item);
    let wanted = keeps
        .iter()
        .filter(is_new)
        .find(|kept| after.contains(&kept.item) && kept.price.0 <= bank);
    let useful = keeps.iter().filter(is_new).find(|kept| {
        kept.price.0 + put_by.0 <= bank && is_of_use(&captain.ship, &guns, kept.item, hand, job)
    });
    wanted.or(useful).copied()
}
