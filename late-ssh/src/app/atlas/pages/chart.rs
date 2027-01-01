//! What the chart says about a sector, and what there is to do from here.
//! Pure.
//!
//! An [`Offer`] is something the ship or the captain could do with the
//! cursor where it is. One that cannot be done now is still offered, with
//! what stands in the way, as long as it belongs to the place.

use super::front;
use super::rows::{Row, pair, say};
use super::scene::{Place, Scene, jumps};
use super::words::{self, Said, Tone, said};
use crate::app::atlas::base::model::{DockOrder, OutpostRefusal, OutpostState};
use crate::app::atlas::base::{outpost, stowage};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::model::{ConditionRule, Nature};
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::{Flight, Survey};
use crate::app::atlas::house::model::{OldSignal, Voice};
use crate::app::atlas::records::Kept;
use crate::app::atlas::ui::{count, sector_name, time_left};
use crate::app::atlas::unit::{CaptainId, ExpeditionId, Level};
use crate::app::atlas::voyage::encounter::{self, Belt};
use crate::app::atlas::voyage::hunt;
use crate::app::atlas::voyage::model::{
    Encounter, Facing, HelmOrder, HelmRefusal, Holds, Known, Shade,
};
use crate::app::atlas::voyage::station::KnownStation;
use crate::app::atlas::world::{Coord, Danger, HOME};

/// What a key of the chart is for. [`ACTS`] is the order they are shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Act {
    Launch,
    Jump,
    Dock,
    /// A wave of a siege.
    Defend,
    /// The shade on a dim sector.
    Hold,
    /// A voice of the Old Signal, or its heart.
    Face,
    Unlock,
    /// The counter of a station.
    Trade,
    PassFuel,
    Scan,
    Search,
    SendOut,
    TakeShip,
    Start,
    Give,
    Finds,
    HandOver,
    /// Home from a base with no road.
    Tow,
    Abandon,
}

pub(super) const ACTS: [Act; 19] = [
    Act::Launch,
    Act::Jump,
    Act::Dock,
    Act::Defend,
    Act::Hold,
    Act::Face,
    Act::Unlock,
    Act::Trade,
    Act::PassFuel,
    Act::Scan,
    Act::Search,
    Act::SendOut,
    Act::TakeShip,
    Act::Start,
    Act::Give,
    Act::Finds,
    Act::HandOver,
    Act::Tow,
    Act::Abandon,
];

impl Act {
    /// The key it is on. Two may share one where no place offers both.
    pub(super) fn key(self) -> char {
        match self {
            Act::Launch => 'l',
            Act::Jump => 'j',
            Act::Dock => 'd',
            Act::Defend | Act::Hold | Act::Face => 'w',
            Act::Unlock => 'u',
            Act::Trade => 'k',
            Act::PassFuel => 'p',
            Act::Scan | Act::Search => 's',
            Act::SendOut => 'e',
            Act::TakeShip => 't',
            Act::Start => 'b',
            Act::Give => 'g',
            Act::Finds => 'c',
            Act::HandOver | Act::Tow => 'h',
            Act::Abandon => 'x',
        }
    }

    /// Whether Enter does it, with the cursor on the ship or away from it.
    fn is_main(self, on_ship: bool) -> bool {
        match self {
            Act::Launch
            | Act::Dock
            | Act::Defend
            | Act::Hold
            | Act::Face
            | Act::Unlock
            | Act::Trade
            | Act::Abandon => on_ship,
            Act::Jump | Act::SendOut | Act::TakeShip => !on_ship,
            Act::PassFuel
            | Act::Scan
            | Act::Search
            | Act::Start
            | Act::Give
            | Act::Finds
            | Act::HandOver
            | Act::Tow => false,
        }
    }
}

/// What Enter does: the first thing the sector under the cursor is for.
pub(super) fn main_offer(scene: &Scene<'_>, cursor: Coord) -> Option<Offer> {
    let on_ship = cursor == scene.at();
    offers(scene, cursor)
        .into_iter()
        .find(|offer| offer.act.is_main(on_ship))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Offer {
    pub act: Act,
    pub words: String,
    /// What it takes, when that is not nothing.
    pub cost: String,
    /// Why it cannot be done now.
    pub refused: Option<String>,
}

pub(super) fn offers(scene: &Scene<'_>, cursor: Coord) -> Vec<Offer> {
    ACTS.into_iter()
        .filter_map(|act| offer(scene, cursor, act))
        .collect()
}

/// Expeditions are asked about by a number the session draws when one
/// leaves. For asking whether it could, any will do.
const ANY_EXPEDITION: ExpeditionId = ExpeditionId(uuid::Uuid::nil());

/// `None` when it has nothing to do with this place.
fn offer(scene: &Scene<'_>, cursor: Coord, act: Act) -> Option<Offer> {
    let map = scene.map();
    let place = scene.place();
    let docked = match place {
        Place::Dock { at } => Some(at),
        Place::Event { .. }
        | Place::Fight { .. }
        | Place::Out(_)
        | Place::Expedition(_)
        | Place::Homeward(_)
        | Place::Adrift(_) => None,
    };
    let out = match place {
        Place::Out(voyage) => Some(voyage),
        Place::Dock { .. }
        | Place::Event { .. }
        | Place::Fight { .. }
        | Place::Expedition(_)
        | Place::Homeward(_)
        | Place::Adrift(_) => None,
    };
    let is_open = !scene.is_closed();
    let helm = |words: String, cost: String, order: HelmOrder| {
        Some(Offer {
            act,
            words,
            cost,
            refused: scene.try_helm(order).err().map(words::helm_refused),
        })
    };
    let lit = map.chart.survey(cursor) != Survey::Dark && map.chart.is_lit(cursor);
    match act {
        Act::Launch => {
            let from = docked.filter(|at| *at == cursor && is_open)?;
            helm(
                format!("launch from {}", words::base_name(from)),
                String::new(),
                HelmOrder::Launch { from },
            )
        }
        Act::Jump => {
            let voyage = out.filter(|voyage| jumps(voyage.at, cursor) == 1)?;
            let fight = |foe: FoeId| format!("jump in and fight {}", words::the(foe.spec().name));
            helm(
                match (scene.hunt(cursor), encounter::known(map, cursor)) {
                    (Some(hunt), _) => fight(hunt.foe),
                    (None, Known::Taken(shade)) => fight(shade.foe),
                    (None, Known::Lit { .. }) => format!("jump to {}", sector_name(cursor)),
                    (None, Known::Dark { .. } | Known::Scouted(_)) => {
                        format!("jump into the dark at {}", sector_name(cursor))
                    }
                },
                "1 fuel".to_string(),
                HelmOrder::Jump { to: cursor },
            )
            .filter(|_| voyage.at != cursor)
        }
        Act::Dock => {
            let voyage = out.filter(|voyage| outpost::is_base(map, voyage.at))?;
            helm(
                format!("dock at {}", words::base_name(voyage.at)),
                "banks the hold".to_string(),
                HelmOrder::Dock,
            )
        }
        Act::Defend => {
            let at = docked.or(out.map(|voyage| voyage.at))?;
            let siege = scene.siege(at)?;
            helm(
                format!("fight a wave at {}", words::base_name(at)),
                String::new(),
                HelmOrder::Defend { siege: siege.id },
            )
        }
        // A siege of the base here goes first: the key is the same one.
        Act::Hold => {
            let voyage = out.filter(|voyage| is_open && scene.siege(voyage.at).is_none())?;
            match map.chart.is_dim(voyage.at) {
                true => helm(
                    format!("hold {} against the dark", sector_name(voyage.at)),
                    String::new(),
                    HelmOrder::Hold,
                ),
                false => None,
            }
        }
        Act::Face => {
            let voyage = out?;
            if !is_open || scene.source() != Some(voyage.at) {
                return None;
            }
            Some(Offer {
                act,
                words: "face the Old Signal".to_string(),
                cost: String::new(),
                refused: match faces(scene).iter().any(|face| face.refused.is_none()) {
                    true => None,
                    false => Some("There is nothing left here for you to win.".to_string()),
                },
            })
        }
        Act::Unlock => {
            let voyage = out?;
            let Known::Lit {
                lock: Some(lock), ..
            } = encounter::known(map, voyage.at)
            else {
                return None;
            };
            helm(
                format!("open the {}", lock.spec().name),
                String::new(),
                HelmOrder::OpenLock,
            )
        }
        Act::Trade => {
            scene.counter()?;
            Some(Offer {
                act,
                words: "see what the keeper has".to_string(),
                cost: String::new(),
                refused: None,
            })
        }
        Act::PassFuel => {
            let (to, _) = stranded(scene)?;
            Some(Offer {
                act,
                words: format!("pass fuel to {}", scene.whom(Some(to))),
                cost: "some of yours".to_string(),
                refused: match fuel_to_spare(scene) {
                    0 => Some("You need what is in the tank yourself.".to_string()),
                    _ => None,
                },
            })
        }
        Act::Scan => {
            out.filter(|voyage| jumps(voyage.at, cursor) == 1)?;
            match map.chart.survey(cursor) {
                Survey::Dark => helm(
                    format!("scan {}", sector_name(cursor)),
                    // A beacon looks at what is near it, wherever the ship is.
                    match outpost::under_beacon(map, cursor) {
                        true => "free".to_string(),
                        false => "1 fuel".to_string(),
                    },
                    HelmOrder::Scan { at: cursor },
                ),
                Survey::Scouted | Survey::Lit { .. } | Survey::Taken { .. } => None,
            }
        }
        Act::Search => {
            let voyage = out.filter(|voyage| voyage.at == cursor)?;
            match lit && voyage.at != HOME {
                true => helm(
                    "search here for something hidden".to_string(),
                    "1 fuel".to_string(),
                    HelmOrder::Scan { at: cursor },
                ),
                false => None,
            }
        }
        Act::SendOut => {
            let at = docked.filter(|_| is_open && !outpost::is_base(map, cursor))?;
            let distance = at.distance(cursor);
            helm(
                format!(
                    "send an expedition{}, back in {}",
                    match encounter::shade(map, cursor) {
                        Some(_) => " to fight for it",
                        None => "",
                    },
                    count(Flight::over(distance).hours().0.into(), "hour", "hours")
                ),
                format!("{} fuel", distance.0),
                HelmOrder::SendOut {
                    id: ANY_EXPEDITION,
                    target: cursor,
                },
            )
        }
        Act::TakeShip => {
            docked.filter(|at| *at != cursor && outpost::is_base(map, cursor))?;
            let order = DockOrder::MoveTo { base: cursor };
            Some(Offer {
                act,
                words: format!("take the ship to {}", words::base_name(cursor)),
                cost: "free".to_string(),
                refused: scene.try_dock(order).err().map(words::dock_refused),
            })
        }
        Act::Start => {
            if !lit || cursor == HOME || scene.outpost(cursor).is_some() || !is_open {
                return None;
            }
            let refused = match scene.try_start(cursor) {
                Ok(()) => None,
                // Said of every sector around a base it is only noise.
                Err(OutpostRefusal::BadGround(_)) => return None,
                Err(
                    refusal @ (OutpostRefusal::OnStation
                    | OutpostRefusal::NotThere
                    | OutpostRefusal::NoOutpost
                    | OutpostRefusal::FullSize
                    | OutpostRefusal::WorldClosed
                    | OutpostRefusal::NotEnoughSalvage { .. }),
                ) => Some(words::outpost_refused(refusal)),
            };
            Some(Offer {
                act,
                words: "start an outpost here".to_string(),
                cost: format!("from {} salvage", outpost::FIRST_STONE.0),
                refused,
            })
        }
        Act::Give => {
            let state = scene.outpost(cursor).filter(|_| is_open)?;
            let left = outpost::to_go(scene.map(), cursor, state)?;
            Some(Offer {
                act,
                words: format!("give salvage to {}", words::base_name(cursor)),
                cost: format!("{} to go", left.0),
                refused: scene.try_give(cursor).err().map(words::outpost_refused),
            })
        }
        Act::Finds => match scene.finds(cursor) {
            [] => None,
            finds => Some(Offer {
                act,
                words: match (finds.len(), scene.to_name(cursor).len()) {
                    (_, 1..) => "name what you found here".to_string(),
                    (1, 0) => "see what was found here".to_string(),
                    (n, 0) => format!("see the {n} finds here"),
                },
                cost: String::new(),
                refused: None,
            }),
        },
        Act::HandOver => {
            let voyage = out.filter(|voyage| !outpost::is_base(map, voyage.at))?;
            let (_, distance) = outpost::bases(map).nearest(voyage.at);
            let fuel = match is_open {
                true => format!("{} fuel", distance.0.div_ceil(2)),
                false => "free".to_string(),
            };
            let hours = Flight::over(distance).hours_home().0.into();
            helm(
                "let the ship fly home".to_string(),
                format!("{fuel}, {}", count(hours, "hour", "hours")),
                HelmOrder::HandOver,
            )
        }
        Act::Tow => {
            let from = docked.filter(|at| cursor == *at || cursor == HOME)?;
            if !is_cut_off(scene) {
                return None;
            }
            helm(
                "have the ship towed home".to_string(),
                format!(
                    "free, {}",
                    count(
                        Flight::over(from.distance(HOME)).hours().0.into(),
                        "hour",
                        "hours"
                    )
                ),
                HelmOrder::TowHome,
            )
        }
        Act::Abandon => {
            let Place::Adrift(adrift) = place else {
                return None;
            };
            helm(
                "give up the cargo and be home now".to_string(),
                words::cargo(&adrift.voyage.cargo).unwrap_or_else(|| "nothing".to_string()),
                HelmOrder::AbandonCargo,
            )
        }
    }
}

/// Whether the ship is docked where no lit road leads home from.
fn is_cut_off(scene: &Scene<'_>) -> bool {
    scene.try_helm(HelmOrder::TowHome).is_ok()
}

/// Somebody else's ship that drifts where this one is.
pub(super) fn stranded(scene: &Scene<'_>) -> Option<(CaptainId, Coord)> {
    let Place::Out(voyage) = scene.place() else {
        return None;
    };
    scene
        .map()
        .adrift
        .iter()
        .find(|adrift| adrift.at == voyage.at && adrift.captain != scene.me)
        .map(|adrift| (adrift.captain, adrift.at))
}

/// The most that can be passed on: one jump stays aboard.
pub(super) fn fuel_to_spare(scene: &Scene<'_>) -> u8 {
    scene.ship().tank.0.saturating_sub(1)
}

/// The Old Signal's voices and its heart, as somebody would pick one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Face {
    pub facing: Facing,
    pub name: String,
    pub foe: FoeId,
    /// Where the house stands with it.
    pub standing: String,
    /// Those who won, by name.
    pub won_by: Vec<CaptainId>,
    /// Why the helm would not go at it now.
    pub refused: Option<String>,
}

pub(super) fn faces(scene: &Scene<'_>) -> Vec<Face> {
    let signal = &scene.map().signal;
    let now = scene.clock.now;
    let refused = |facing| {
        let refusal = scene.try_helm(HelmOrder::Face(facing)).err()?;
        Some(match refusal {
            HelmRefusal::AlreadyWon => "you have won this one".to_string(),
            HelmRefusal::NotSinging => "silent".to_string(),
            HelmRefusal::TriedToday => "tried today".to_string(),
            HelmRefusal::NoFix => "no fix yet".to_string(),
            // The ship is not there, or not free to: no picker is up then.
            HelmRefusal::WorldClosed
            | HelmRefusal::NotDocked
            | HelmRefusal::NotOut
            | HelmRefusal::NotAdrift
            | HelmRefusal::Busy
            | HelmRefusal::NotABase { .. }
            | HelmRefusal::NoLitWay { .. }
            | HelmRefusal::NeedsRepair
            | HelmRefusal::NoCrew
            | HelmRefusal::NoFuel
            | HelmRefusal::NotBeside { .. }
            | HelmRefusal::WeakScanner { .. }
            | HelmRefusal::NothingToScan
            | HelmRefusal::NoSuchChoice
            | HelmRefusal::NoLock
            | HelmRefusal::LockWants(_)
            | HelmRefusal::OutOfRange { .. }
            | HelmRefusal::NothingThere
            | HelmRefusal::NoSiege
            | HelmRefusal::NotDim
            | HelmRefusal::NobodyAdrift
            | HelmRefusal::NoStation
            | HelmRefusal::NotKept
            | HelmRefusal::HaveOne
            | HelmRefusal::NotEnoughSalvage { .. }
            | HelmRefusal::HoldFull
            | HelmRefusal::RoadHome => words::helm_refused(refusal),
        })
    };
    match signal {
        OldSignal::Singing { voices } => VoiceId::ALL
            .into_iter()
            .zip(voices)
            .map(|(id, voice)| {
                let facing = Facing::Voice(id);
                let (standing, won_by) = match voice {
                    Voice::Sings { needs, won_by, .. } => (
                        format!("{} of {} wins", won_by.len(), needs.0),
                        won_by.clone(),
                    ),
                    Voice::Silent { until } => {
                        (format!("silent for {}", time_left(now, *until)), Vec::new())
                    }
                };
                Face {
                    facing,
                    name: id.name().to_string(),
                    foe: id.foe(),
                    standing,
                    won_by,
                    refused: refused(facing),
                }
            })
            .collect(),
        OldSignal::Open {
            until,
            needs,
            won_by,
        } => vec![Face {
            facing: Facing::Heart,
            name: "the heart".to_string(),
            foe: FoeId::SignalHeart,
            standing: format!(
                "{} of {} wins, shuts in {}",
                won_by.len(),
                needs.0,
                time_left(now, *until)
            ),
            won_by: won_by.clone(),
            refused: refused(Facing::Heart),
        }],
        OldSignal::Fallen { .. } => Vec::new(),
    }
}

// The card of a sector

pub(super) fn belt_name(belt: Belt) -> &'static str {
    match belt {
        Belt::Near => "near space",
        Belt::Mid => "the middle belt",
        Belt::Far => "far out",
        Belt::Deep => "past the wall",
    }
}

/// Everything known about a sector, what matters most first.
pub(super) fn card(scene: &Scene<'_>, at: Coord) -> Vec<Row> {
    let map = scene.map();
    let title = match (at == HOME, scene.outpost(at)) {
        (true, _) => "Home".to_string(),
        (false, Some(_)) => words::opening(&words::base_name(at)),
        (false, None) => format!("Sector {}", sector_name(at)),
    };
    let known = encounter::known(map, at);
    let state = match (at == HOME, known) {
        (true, _) => said(Tone::Good, "always lit"),
        (false, Known::Dark { .. }) => said(Tone::Faint, "dark"),
        (false, Known::Scouted(_)) => said(Tone::Plain, "scouted"),
        (false, Known::Lit { shade: None, .. }) => said(Tone::Good, "lit"),
        (false, Known::Lit { shade: Some(_), .. }) => said(Tone::Bad, "dim"),
        (false, Known::Taken(_)) => said(Tone::Bad, "lost to the dark"),
    };
    let mut rows = vec![Row::Pair(said(Tone::Good, title), state)];
    let ship = scene.at();
    if at != HOME {
        rows.push(pair(
            belt_name(encounter::belt(at)),
            match jumps(ship, at) {
                0 => "you are here".to_string(),
                n => format!("{} from you", count(n.into(), "jump", "jumps")),
            },
        ));
    }
    if at == ship && is_cut_off(scene) {
        rows.push(say(Tone::Bad, "No lit road leads home from here."));
    }
    if let Some(siege) = scene.siege(at) {
        rows.push(say(
            Tone::Bad,
            format!(
                "Under siege: {} of {} waves beaten, {} left.",
                siege.won_by.len(),
                siege.needs.0,
                time_left(scene.clock.now, siege.closes_at)
            ),
        ));
    }
    if let Some(hunt) = scene.hunt(at) {
        rows.push(say(Tone::Bad, "Your hunt: a fight waits here."));
        rows.push(Row::Pair(
            said(Tone::Good, format!("pays {} salvage", hunt.pays.0)),
            said(Tone::Faint, "lights nothing"),
        ));
        rows.extend(foe_rows(hunt.foe));
        rows.extend(hunt.condition.map(bend));
    }
    match known {
        _ if at == HOME => {}
        Known::Dark { forecast, exact } => rows.extend(dark(scene, at, forecast, exact)),
        Known::Scouted(holds) => rows.extend(scouted(holds)),
        Known::Taken(shade) => rows.extend(taken(scene, at, shade)),
        Known::Lit { lock, shade } => {
            rows.extend(shade.into_iter().flat_map(|shade| dim(scene, at, shade)));
            if let Some(lock) = lock {
                let spec = lock.spec();
                rows.push(say(
                    Tone::Plain,
                    format!(
                        "{} is here, shut: it {}.",
                        words::opening(&words::a(spec.name)),
                        words::needs(spec.needs)
                    ),
                ));
            }
        }
    }
    let mut rings = scene.rings();
    rings.retain(|ring| ring.holds(at));
    let is_found = match known {
        Known::Dark { .. } | Known::Scouted(_) => false,
        Known::Lit { .. } | Known::Taken(_) => true,
    };
    rows.extend(words::ringed(&rings, is_found).map(Row::Say));
    if let Some(state) = scene.outpost(at) {
        rows.push(outpost_line(scene, at, state));
    }
    rows.extend(kept_by(scene, at));
    for find in scene.finds(at) {
        let kind = find.site.kind.label();
        let finder = scene.who(find.finder.as_ref().map(|finder| CaptainId(finder.user_id)));
        rows.push(match &find.name {
            Some(name) => pair(name.as_str(), finder),
            None => pair(format!("{}, no name yet", words::a(kind)), finder),
        });
    }
    rows.extend(
        scene
            .station(at)
            .iter()
            .flat_map(|known| station(scene, known)),
    );
    for wreck in map.wrecks.iter().filter(|owned| owned.wreck.at == at) {
        let whose = match wreck.owner {
            Some(owner) if owner == scene.me => "Your wreck".to_string(),
            Some(owner) => format!("{}'s wreck", scene.who(Some(owner))),
            None => "An old wreck".to_string(),
        };
        rows.push(say(
            Tone::Good,
            match words::cargo(&wreck.wreck.cargo) {
                Some(cargo) => format!("{whose}: {cargo}. Yours to take once you are here."),
                None => format!("{whose}, empty."),
            },
        ));
    }
    for adrift in map.adrift.iter().filter(|adrift| adrift.at == at) {
        rows.push(say(
            Tone::Bad,
            match adrift.captain == scene.me {
                true => "You are adrift here.".to_string(),
                false => format!(
                    "{} is adrift here, out of fuel.",
                    scene.who(Some(adrift.captain))
                ),
            },
        ));
    }
    for memorial in scene
        .house
        .memorials
        .get(&at)
        .map_or(&[][..], Vec::as_slice)
    {
        rows.push(say(
            Tone::Faint,
            match memorial.captain {
                Some(captain) if captain == scene.me => {
                    format!("{} of your crew died here.", memorial.name.0)
                }
                Some(_) | None => format!(
                    "{} of {}'s crew died here.",
                    memorial.name.0,
                    scene.whom(memorial.captain)
                ),
            },
        ));
    }
    rows
}

fn dark(scene: &Scene<'_>, at: Coord, forecast: Danger, exact: bool) -> Vec<Row> {
    let tier = encounter::tier(&scene.map().world, at);
    // The source is a tier of its own, and that is for whoever has seen it.
    let needs = match encounter::belt(at) {
        Belt::Deep => Level(3),
        Belt::Near | Belt::Mid | Belt::Far => encounter::scan_needs(tier),
    };
    let have = stowage::scanner(scene.ship());
    let mut rows = vec![
        Row::Pair(
            said(
                match forecast {
                    Danger::Quiet => Tone::Good,
                    Danger::Rough => Tone::Plain,
                    Danger::Storm => Tone::Bad,
                },
                format!("Forecast: {}", forecast.label()),
            ),
            said(
                Tone::Faint,
                match exact {
                    true => "for certain",
                    false => "may be a step out",
                },
            ),
        ),
        say(Tone::Plain, words::danger_means(forecast)),
        Row::Pair(
            said(Tone::Faint, format!("to scan it: scanner {}", needs.0)),
            said(
                match have >= needs {
                    true => Tone::Good,
                    false => Tone::Bad,
                },
                format!("yours {}", have.0),
            ),
        ),
    ];
    rows.extend(encounter::shelter_ahead(at, forecast).map(bend));
    rows
}

/// A lit sector the dark is on: until when, what holding it takes and pays.
fn dim(scene: &Scene<'_>, at: Coord, shade: Shade) -> Vec<Row> {
    if scene.is_closed() {
        return vec![say(Tone::Plain, "The dark was on it at the end.")];
    }
    let mut rows = vec![match front::is_at_stake(scene, at) {
        true => say(
            Tone::Bad,
            format!(
                "The dark is on it: gone in {} unless somebody holds it.",
                time_left(scene.clock.now, scene.next_night())
            ),
        ),
        false => say(
            Tone::Plain,
            "The dark is on it, and a base near it keeps it from being lost.",
        ),
    }];
    let pays = hunt::pays(shade.foe, scene.ship());
    rows.push(say(Tone::Good, format!("A win pays {} salvage.", pays.0)));
    if jumps(scene.at(), at) > 0 {
        rows.push(say(
            Tone::Faint,
            "Fly there and press w, or send an expedition.",
        ));
    }
    rows.extend(foe_rows(shade.foe));
    rows.extend(shade.condition.map(bend));
    rows
}

/// A sector that was lit and is dark again.
fn taken(scene: &Scene<'_>, at: Coord, shade: Shade) -> Vec<Row> {
    if scene.is_closed() {
        return vec![say(Tone::Plain, "It was lit, and the dark kept it.")];
    }
    let mut rows = vec![
        say(Tone::Bad, "It was lit. The dark took it."),
        say(Tone::Good, "A win pays like a nest."),
    ];
    if jumps(scene.at(), at) > 1 {
        rows.push(say(
            Tone::Faint,
            "Fly there and jump in, or send an expedition.",
        ));
    }
    rows.extend(foe_rows(shade.foe));
    rows.extend(shade.condition.map(bend));
    rows
}

/// A station that is found: what it keeps is for whoever has stood there.
fn station(scene: &Scene<'_>, station: &KnownStation<'_>) -> Vec<Row> {
    let is_shut = !scene.map().chart.is_lit(station.at);
    let shut = is_shut.then(|| {
        say(
            Tone::Bad,
            "The counter is shut until the sector is lit again.",
        )
    });
    let Some(counter) = station.counter else {
        let mut rows = vec![say(Tone::Good, "A station. Somebody keeps a counter here.")];
        rows.extend(shut);
        rows.push(say(
            Tone::Faint,
            "Nobody who has been has told you what is on it. Go and see.",
        ));
        return rows;
    };
    let mut rows = vec![Row::Pair(
        said(Tone::Good, words::opening(&words::a(counter.kind))),
        said(Tone::Faint, "you have been here"),
    )];
    rows.extend(shut);
    for kept in counter.keeps {
        rows.push(Row::Pair(
            said(Tone::Plain, words::item_name(kept.item)),
            said(Tone::Good, format!("{} salvage", kept.price.0)),
        ));
        let does = words::item_does(kept.item);
        rows.extend(does.into_iter().map(|words| say(Tone::Faint, words)));
    }
    rows.extend(keeper_says(counter.keeper));
    rows
}

pub(super) fn keeper_says(lines: &[&str]) -> Vec<Row> {
    lines
        .iter()
        .map(|line| say(Tone::Plain, format!("\"{line}\"")))
        .collect()
}

/// Everybody who won the sector from the dark, once for each way.
fn kept_by(scene: &Scene<'_>, at: Coord) -> Vec<Row> {
    let names = |how: Kept| {
        let mut names: Vec<String> = Vec::new();
        for keeper in scene.keepers(at).iter().filter(|keeper| keeper.how == how) {
            let name = scene.whom(keeper.captain).to_string();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    };
    [(Kept::Held, "Held"), (Kept::TookBack, "Taken back")]
        .into_iter()
        .map(|(how, words)| (names(how), words))
        .filter(|(names, _)| !names.is_empty())
        .map(|(names, words)| say(Tone::Good, format!("{words} by {}.", words::listed(&names))))
        .collect()
}

fn scouted(holds: Holds) -> Vec<Row> {
    let mut rows = match holds.encounter {
        Encounter::Nest(foe) => foe_rows(foe),
        Encounter::Event(event) => vec![
            say(Tone::Plain, format!("{}.", event.spec().title)),
            say(
                Tone::Faint,
                "Something waits here. No fight before you choose.",
            ),
        ],
        Encounter::Still => vec![say(
            Tone::Good,
            "Nothing but the site. Whoever jumps in lights it.",
        )],
        Encounter::OldSignal => vec![
            say(Tone::Bad, "The source. The Old Signal is here."),
            say(Tone::Faint, "Nobody takes it alone. See the house page."),
        ],
    };
    rows.extend(holds.condition.map(bend));
    if let Some(lock) = holds.lock {
        rows.push(say(
            Tone::Plain,
            format!(
                "{} too: it {}.",
                words::opening(&words::a(lock.spec().name)),
                words::needs(lock.spec().needs)
            ),
        ));
    }
    rows
}

/// What bends a fight, and whether that is good news.
pub(super) fn bend(condition: ConditionId) -> Row {
    let spec = condition.spec();
    let tone = match spec.rule {
        ConditionRule::DrowsyFoe { .. } => Tone::Good,
        ConditionRule::HalfSight
        | ConditionRule::NoDodging
        | ConditionRule::MorePower(_)
        | ConditionRule::SlowerShields(_)
        | ConditionRule::FasterStatic(_)
        | ConditionRule::FasterGuns(_)
        | ConditionRule::SlowerMending(_)
        | ConditionRule::FallingStatic(_) => Tone::Bad,
    };
    say(
        tone,
        format!("{}: {}", words::opening(spec.name), spec.blurb),
    )
}

/// An enemy to plan against: what it takes, what it fires, what protects it.
pub(super) fn foe_rows(foe: FoeId) -> Vec<Row> {
    let spec = foe.spec();
    let systems = &spec.systems;
    let mut rows = vec![
        Row::Pair(
            said(Tone::Bad, words::opening(spec.name)),
            said(
                Tone::Faint,
                match spec.nature {
                    Nature::Glyph => "a glyph".to_string(),
                    Nature::DeadShip { motes } => {
                        format!("a dead ship, {}", count(motes.into(), "mote", "motes"))
                    }
                },
            ),
        ),
        pair(
            format!("hull {}", spec.hull.0),
            format!(
                "shields {} engines {}",
                systems.shields.0, systems.engines.0
            ),
        ),
    ];
    rows.extend(
        spec.guns
            .iter()
            .map(|gun| pair(gun.spec().name, words::gun_in_brief(gun.spec().action))),
    );
    rows.extend(spec.parts.iter().map(|part| {
        say(
            Tone::Plain,
            format!("carries {}", words::a(part.spec().name)),
        )
    }));
    rows
}

fn outpost_line(scene: &Scene<'_>, at: Coord, state: OutpostState) -> Row {
    let left = outpost::to_go(scene.map(), at, state).map_or(0, |left| left.0);
    match state {
        OutpostState::Rising { .. } => {
            say(Tone::Plain, format!("Being built: {left} salvage to go."))
        }
        OutpostState::Fallen { .. } => say(
            Tone::Bad,
            format!("Fallen to the dark: {left} salvage to raise it again."),
        ),
        OutpostState::Standing { level, .. } => say(
            Tone::Good,
            format!("A {} stands here.", words::level_name(level)),
        ),
    }
}

/// What the strip over every page says about a trip and the way home.
pub(super) fn way_words(scene: &Scene<'_>) -> Option<Said> {
    let Place::Out(voyage) = scene.place() else {
        return None;
    };
    let way = scene.way_home(voyage.at)?;
    let tank = scene.ship().tank.0;
    let tone = match (way.jumps <= tank, way.lit) {
        (false, _) => Tone::Bad,
        (true, true) => Tone::Good,
        (true, false) => Tone::Plain,
    };
    Some(said(
        tone,
        format!(
            "{} to {}",
            count(way.jumps.into(), "jump", "jumps"),
            words::base_name(way.base)
        ),
    ))
}
