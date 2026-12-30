use super::conditions::ConditionId;
use super::crew_names::CREW_NAMES;
use super::events::EventId;
use super::foes::FoeId;
use super::guns::GunId;
use super::hulls::{FIRST_SHIP, HullId};
use super::locks::LockId;
use super::model::{
    ConditionRule, Effect, EventFoe, EventOutcome, FoeSpec, GunAction, Habit, Hit, Knack, Market,
    Nature, PartEffect, PartFrom, Rank, Requirement, Tier,
};
use super::parts::PartId;
use super::signal::{HEART_FOE, VoiceId};
use super::stations::{self, Ground, StationId};
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::ship::blueprint::{
    ArtSize, Blueprint, FOE_ART, HULL_ART, RoomId, RoomUse, System, Tile,
};
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::unit::{Beats, Level, Power, Spikes};

/// The systems a hull has a room for, all of them.
const SYSTEMS: [System; 5] = [
    System::Guns,
    System::Shields,
    System::Engines,
    System::Scanner,
    System::Medbay,
];

/// The widest a line of an event is, so it fits a card on an 80 column page.
const LINE_COLUMNS: usize = 76;
const LABEL_COLUMNS: usize = 44;
const TITLE_COLUMNS: usize = 32;

/// Whether what is inside the rooms is the screen's to draw.
#[derive(Clone, Copy, PartialEq)]
enum Floors {
    Blank,
    Drawn,
}

#[test]
fn every_hull_and_foe_is_drawn_so_a_fight_can_be_had_in_it() {
    let hulls = HullId::ALL.map(|id| {
        let hull = id.spec();
        flaws(hull.name, &hull.blueprint, HULL_ART, Floors::Blank)
    });
    let foes = FoeId::ALL.map(|id| {
        let foe = id.spec();
        let floors = match foe.nature {
            Nature::Glyph => Floors::Drawn,
            Nature::DeadShip { .. } => Floors::Blank,
        };
        let mut flaws = flaws(foe.name, &foe.body, FOE_ART, floors);
        flaws.extend(missing_rooms(foe));
        flaws
    });
    let flaws: Vec<String> = hulls.into_iter().chain(foes).flatten().collect();
    assert_eq!(flaws, Vec::<String>::new());
}

/// A foe has a level in exactly the systems its body has a part for.
fn missing_rooms(foe: &FoeSpec) -> Vec<String> {
    [
        (System::Guns, foe.systems.guns),
        (System::Shields, foe.systems.shields),
        (System::Engines, foe.systems.engines),
        (System::Scanner, foe.systems.scanner),
        (System::Medbay, foe.systems.medbay),
    ]
    .into_iter()
    .filter(|(system, level)| {
        let has_room = foe
            .body
            .rooms
            .iter()
            .any(|room| room.holds == RoomUse::System(*system));
        has_room != (*level > Level(0))
    })
    .map(|(system, level)| format!("{}: {system:?} is {level:?}", foe.name))
    .collect()
}

/// Everything `ship/blueprint.rs` asks of a drawing that this one has not
/// got.
fn flaws(name: &str, drawn: &Blueprint, most: ArtSize, floors: Floors) -> Vec<String> {
    let art: Vec<Vec<char>> = drawn.art.iter().map(|row| row.chars().collect()).collect();
    let columns = art.iter().map(Vec::len).max().unwrap_or(0);
    let glyph = |tile: Tile| {
        art.get(usize::from(tile.y))
            .and_then(|row| row.get(usize::from(tile.x)))
            .copied()
            .unwrap_or(' ')
    };
    let mut flaws = Vec::new();
    if columns > usize::from(most.columns) || art.len() > usize::from(most.rows) {
        flaws.push(format!("{name}: {columns} by {} is too big", art.len()));
    }
    for (i, room) in drawn.rooms.iter().enumerate() {
        for tile in room.floor.tiles() {
            if usize::from(tile.x) >= columns || usize::from(tile.y) >= art.len() {
                flaws.push(format!(
                    "{name}: {} leaves the drawing at {tile:?}",
                    room.name
                ));
            }
            if floors == Floors::Blank && glyph(tile) != ' ' {
                flaws.push(format!("{name}: {} has art in it at {tile:?}", room.name));
            }
        }
        for other in &drawn.rooms[i + 1..] {
            if room.floor.tiles().any(|tile| other.floor.contains(tile)) {
                flaws.push(format!("{name}: {} is over {}", room.name, other.name));
            }
            if room.holds == other.holds && room.holds != RoomUse::Plain {
                flaws.push(format!("{name}: two rooms are {:?}", room.holds));
            }
        }
    }
    for door in drawn.doors {
        let (one, two) = (beside(drawn, door.joins.0), beside(drawn, door.joins.1));
        if !one(door.at) || !two(door.at) {
            flaws.push(format!("{name}: the door at {:?} misses a room", door.at));
        }
        if floors == Floors::Blank && glyph(door.at) != ' ' {
            flaws.push(format!("{name}: the door at {:?} is a wall", door.at));
        }
    }
    let mut reached = vec![RoomId(0)];
    let mut next = 0;
    while let Some(from) = reached.get(next).copied() {
        next += 1;
        for door in drawn.doors {
            for (here, there) in [door.joins, (door.joins.1, door.joins.0)] {
                if here == from && !reached.contains(&there) {
                    reached.push(there);
                }
            }
        }
    }
    if reached.len() != drawn.rooms.len() {
        flaws.push(format!("{name}: only {reached:?} can be walked to"));
    }
    flaws
}

/// Whether a tile is right next to the room's floor, not across a corner.
fn beside(drawn: &Blueprint, room: RoomId) -> impl Fn(Tile) -> bool {
    let floor = drawn.rooms[usize::from(room.0)].floor;
    move |at| {
        floor
            .tiles()
            .any(|tile| tile.x.abs_diff(at.x) + tile.y.abs_diff(at.y) == 1)
    }
}

/// Characters a drawing may use: printable ASCII, box drawing and blocks,
/// one cell wide in every terminal the game is played in. Shapes and
/// symbols are two in some, and a drawing with one in it is torn there.
fn one_cell(ch: char) -> bool {
    matches!(ch, ' '..='~' | '\u{2500}'..='\u{259f}')
}

#[test]
fn every_drawing_is_made_of_characters_one_cell_wide() {
    let hulls = HullId::ALL.map(|id| (id.spec().name, &id.spec().blueprint));
    let foes = FoeId::ALL.map(|id| (id.spec().name, &id.spec().body));
    for (name, drawn) in hulls.into_iter().chain(foes) {
        for ch in drawn.art.iter().flat_map(|row| row.chars()) {
            assert!(one_cell(ch), "{name} is drawn with {ch:?}");
        }
    }
}

fn outcomes_words(outcomes: &[EventOutcome]) -> impl Iterator<Item = (&'static str, usize)> {
    outcomes.iter().map(|outcome| (outcome.text, usize::MAX))
}

/// Everything the tables put in front of a player, with the most columns it
/// may take where it cannot wrap.
fn words() -> Vec<(&'static str, usize)> {
    let mut words = Vec::new();
    for id in HullId::ALL {
        let hull = id.spec();
        words.extend([(hull.name, usize::MAX), (hull.blurb, LINE_COLUMNS)]);
        words.extend(hull.blueprint.rooms.iter().map(|room| (room.name, 12)));
    }
    for id in FoeId::ALL {
        let foe = id.spec();
        words.extend([(foe.name, usize::MAX), (foe.blurb, LINE_COLUMNS)]);
        words.extend(foe.body.rooms.iter().map(|room| (room.name, 12)));
        words.extend(foe.rhythm.iter().map(|phase| (phase.name, 18)));
    }
    for id in GunId::ALL {
        words.extend([(id.spec().name, 16), (id.spec().blurb, LINE_COLUMNS)]);
    }
    for id in PartId::ALL {
        words.extend([(id.spec().name, 16), (id.spec().blurb, LINE_COLUMNS)]);
    }
    for id in ConditionId::ALL {
        words.extend([(id.spec().name, 16), (id.spec().blurb, LINE_COLUMNS)]);
    }
    for id in LockId::ALL {
        let lock = id.spec();
        words.extend([
            (lock.name, TITLE_COLUMNS),
            (lock.wants, LABEL_COLUMNS),
            (lock.opened, usize::MAX),
        ]);
    }
    for id in EventId::ALL {
        let event = id.spec();
        words.push((event.title, TITLE_COLUMNS));
        words.extend(event.text.iter().map(|line| (*line, LINE_COLUMNS)));
        for choice in event.bold {
            words.push((choice.label, LABEL_COLUMNS));
            words.extend(outcomes_words(choice.outcomes));
        }
        words.push((event.safe.label, LABEL_COLUMNS));
        words.extend(outcomes_words(event.safe.outcomes));
    }
    for id in StationId::ALL {
        let station = id.spec();
        words.extend([(station.kind, 16), (station.looks, TITLE_COLUMNS)]);
        words.extend(station.keeper.iter().map(|line| (*line, LINE_COLUMNS)));
    }
    words.extend(CREW_NAMES.iter().map(|name| (*name, 10)));
    words.extend(VoiceId::ALL.map(|voice| (voice.name(), 16)));
    words
}

/// Plain ASCII, so nothing in a sentence is wide and no dash is a long one.
#[test]
fn every_word_a_player_reads_is_plain_and_fits() {
    for (text, most) in words() {
        assert!(text.chars().all(|ch| matches!(ch, ' '..='~')), "{text:?}");
        assert!(!text.is_empty() && text.len() <= most, "{text:?}");
    }
}

#[test]
fn nothing_shares_a_name_with_another_of_its_kind() {
    let kinds: [Vec<&str>; 7] = [
        StationId::ALL.map(|id| id.spec().kind).to_vec(),
        HullId::ALL.map(|id| id.spec().name).to_vec(),
        FoeId::ALL.map(|id| id.spec().name).to_vec(),
        GunId::ALL.map(|id| id.spec().name).to_vec(),
        PartId::ALL.map(|id| id.spec().name).to_vec(),
        EventId::ALL.map(|id| id.spec().title).to_vec(),
        CREW_NAMES.to_vec(),
    ];
    for names in kinds {
        for (i, name) in names.iter().enumerate() {
            assert!(!names[i + 1..].contains(name), "two are called {name}");
        }
    }
}

/// Gone over by the rules of `content/model.rs`: the safe choice hurts
/// nobody, somebody without a single part still has something to decide, and
/// a fight is the last thing that happens.
#[test]
fn every_event_can_be_refused_and_every_event_can_be_risked() {
    for id in EventId::ALL {
        let event = id.spec();
        assert!(event.tier < Tier::Source, "{id:?} is never met");
        assert!(
            event.bold.iter().any(|choice| choice.needs.is_none()),
            "{id:?} gives a bare ship nothing to choose"
        );
        assert!((1..=3).contains(&event.bold.len()), "{id:?}");
        for outcome in event.safe.outcomes {
            for effect in outcome.effects {
                assert!(!harms(*effect), "{id:?}: the safe choice does {effect:?}");
            }
        }
        let bold = event.bold.iter().map(|choice| choice.outcomes);
        for outcomes in bold.chain([event.safe.outcomes]) {
            assert!(!outcomes.is_empty(), "{id:?} has a choice with no end");
            for outcome in outcomes {
                assert!(outcome.weight > 0, "{id:?}: {}", outcome.text);
                let fights = outcome.effects.iter().rev().skip(1).any(|effect| {
                    matches!(effect, Effect::Fight(EventFoe::Kind(_) | EventFoe::Local))
                });
                assert!(!fights, "{id:?} goes on after a fight: {}", outcome.text);
                for effect in outcome.effects {
                    if let Effect::Fight(EventFoe::Kind(foe)) = effect {
                        assert_eq!(foe.spec().tier, event.tier, "{id:?} sends {foe:?}");
                    }
                }
            }
        }
    }
}

/// Over the events of a tier, what the bold choices open to every ship pay is
/// about what they cost and what the safe one would have brought together, so
/// neither is right every time. Every one of them can go wrong or has a price.
#[test]
fn a_bold_choice_is_a_bet() {
    for tier in [Tier::Near, Tier::Mid, Tier::Far, Tier::Deep] {
        let (mut won, mut lost, mut bets) = (0, 0, 0);
        let (mut sure, mut safes) = (0, 0);
        for id in EventId::ALL.into_iter().filter(|id| id.spec().tier == tier) {
            let event = id.spec();
            for choice in event.bold.iter().filter(|choice| choice.needs.is_none()) {
                let (pays, costs) = stakes(tier, choice.outcomes);
                assert!(costs > 0, "{id:?}: {} is free", choice.label);
                (won, lost, bets) = (won + pays, lost + costs, bets + 1);
            }
            (sure, safes) = (sure + stakes(tier, event.safe.outcomes).0, safes + 1);
        }
        let (won, lost, sure) = (won / bets, lost / bets, sure / safes);
        let share = 100 * (lost + sure) / won;
        assert!(
            (90..=115).contains(&share),
            "{tier:?}: a bold choice pays {won}, costs {lost}, and the safe one pays {sure}"
        );
    }
}

/// What a choice pays and what it costs, by the odds of its outcomes, in
/// hundredths of a salvage.
fn stakes(tier: Tier, outcomes: &[EventOutcome]) -> (i64, i64) {
    let whole: i64 = outcomes.iter().map(|one| i64::from(one.weight)).sum();
    let (mut pays, mut costs) = (0, 0);
    for outcome in outcomes {
        for effect in outcome.effects {
            let worth = 100 * i64::from(outcome.weight) * worth_on_a_trip(tier, *effect) / 10;
            match harms(*effect) {
                true => costs += worth,
                false => pays += worth,
            }
        }
    }
    (pays / whole, costs / whole)
}

/// What an effect is worth, or costs, to a ship out in `tier`, in tenths of a
/// salvage. A point of hull is worth what it earns when it is spent on a
/// fight there: the salvage of a plain foe for the quarter of a hull it
/// takes. A fight is what a plain ship loses by it over all, won and lost.
/// The rest is by the prices of a store. Judged by hand, not measured.
fn worth_on_a_trip(tier: Tier, effect: Effect) -> i64 {
    struct Rates {
        hull: i64,
        fuel: i64,
        /// Ten points of somebody's health.
        health: i64,
        item: i64,
        hand: i64,
        spike: i64,
        /// A sector's distance further to see.
        reach: i64,
        rumour: i64,
        fight: i64,
        design: i64,
    }
    let rates = match tier {
        Tier::Near => Rates {
            hull: 15,
            fuel: 20,
            health: 15,
            item: 150,
            hand: 100,
            spike: 20,
            reach: 20,
            rumour: 60,
            fight: 40,
            design: 400,
        },
        Tier::Mid => Rates {
            hull: 20,
            fuel: 25,
            health: 20,
            item: 180,
            hand: 120,
            spike: 20,
            reach: 25,
            rumour: 80,
            fight: 70,
            design: 400,
        },
        Tier::Far => Rates {
            hull: 30,
            fuel: 30,
            health: 30,
            item: 220,
            hand: 140,
            spike: 25,
            reach: 30,
            rumour: 80,
            fight: 110,
            design: 400,
        },
        Tier::Deep | Tier::Source => Rates {
            hull: 45,
            fuel: 40,
            health: 40,
            item: 250,
            hand: 140,
            spike: 30,
            reach: 35,
            rumour: 100,
            fight: 180,
            design: 600,
        },
    };
    match effect {
        Effect::Salvage(salvage) | Effect::LoseSalvage(salvage) => 10 * i64::from(salvage.0),
        Effect::Fuel(fuel) | Effect::LoseFuel(fuel) => rates.fuel * i64::from(fuel.0),
        Effect::Spikes(spikes) => rates.spike * i64::from(spikes.0),
        Effect::Item(_) | Effect::AnyItem => rates.item,
        Effect::Design(_) => rates.design,
        Effect::Repair(points) | Effect::Damage(points) => rates.hull * i64::from(points.0),
        Effect::HurtCrew(health) => rates.health * i64::from(health.0) / 10,
        Effect::Recruit(_) => rates.hand,
        Effect::Learn { practice, .. } => 5 * i64::from(practice),
        Effect::Reveal(reach) => rates.reach * i64::from(reach.0),
        Effect::Rumour => rates.rumour,
        Effect::Fight(_) => rates.fight,
    }
}

#[test]
fn what_is_behind_a_lock_is_a_gift() {
    for id in LockId::ALL {
        assert!(!id.spec().inside.is_empty(), "{id:?} is empty");
        for effect in id.spec().inside {
            assert!(!harms(*effect), "{id:?} does {effect:?}");
        }
    }
}

fn harms(effect: Effect) -> bool {
    match effect {
        Effect::Damage(_) | Effect::HurtCrew(_) | Effect::Fight(_) => true,
        Effect::LoseSalvage(_) | Effect::LoseFuel(_) => true,
        Effect::Salvage(_)
        | Effect::Fuel(_)
        | Effect::Spikes(_)
        | Effect::Item(_)
        | Effect::AnyItem
        | Effect::Design(_)
        | Effect::Repair(_)
        | Effect::Recruit(_)
        | Effect::Learn { .. }
        | Effect::Reveal(_)
        | Effect::Rumour => false,
    }
}

#[test]
fn every_foe_can_fire_what_it_carries_and_every_tier_has_its_foes() {
    for id in FoeId::ALL {
        let foe = id.spec();
        let holds = |holds| foe.body.rooms.iter().any(|room| room.holds == holds);
        let takes: u8 = foe.guns.iter().map(|gun| gun.spec().power.0).sum();
        assert!(!foe.guns.is_empty(), "{id:?} is unarmed");
        assert!(takes <= foe.systems.guns.0, "{id:?} cannot feed its guns");
        assert!(foe.reactor > Power(takes), "{id:?} is starved");
        let pierces = foe.guns.iter().any(|gun| spends_spikes(*gun));
        assert_eq!(pierces, foe.spikes > Spikes(0), "{id:?} and its spikes");
        match foe.nature {
            Nature::Glyph => assert!(!holds(RoomUse::Helm), "{id:?} has a helm"),
            Nature::DeadShip { motes } => {
                assert!(holds(RoomUse::Helm) && motes > 0, "{id:?} is adrift");
                assert!(!holds(RoomUse::Heart), "{id:?} has a heart");
            }
        }
    }
    for tier in [Tier::Near, Tier::Mid, Tier::Far, Tier::Deep] {
        for rank in [Rank::Plain, Rank::Strong] {
            let met = |id: &FoeId| id.spec().tier == tier && id.spec().rank == rank;
            assert!(FoeId::ALL.iter().any(met), "no {rank:?} foe is {tier:?}");
        }
    }
    let source = VoiceId::ALL
        .map(VoiceId::foe)
        .into_iter()
        .chain([HEART_FOE]);
    let source: Vec<FoeId> = source.collect();
    for id in FoeId::ALL {
        let at_source = id.spec().tier == Tier::Source;
        assert_eq!(at_source, source.contains(&id), "{id:?}");
    }
}

/// A captain is told what a foe carries before the fight.
#[test]
fn no_foe_carries_a_part_that_does_nothing_for_it() {
    for id in FoeId::ALL {
        for part in id.spec().parts {
            let effect = part.spec().effect;
            assert!(helps(id.spec(), effect), "{id:?} has no use for {part:?}");
        }
    }
}

/// Whether a fight goes any other way for a foe with this effect.
fn helps(foe: &FoeSpec, effect: PartEffect) -> bool {
    let has = |system| {
        let mut rooms = foe.body.rooms.iter();
        rooms.any(|room| room.holds == RoomUse::System(system))
    };
    match effect {
        // There is no storm at the source.
        PartEffect::HalvesCondition => foe.tier != Tier::Source,
        PartEffect::FreeScanner(_) => foe.guns.iter().any(|gun| is_aimed(*gun)),
        PartEffect::KeepsStaticOut(system) => has(system),
        PartEffect::EnginesAtOnce => has(System::Engines),
        PartEffect::SpareLayers(_)
        | PartEffect::FasterGuns(_)
        | PartEffect::SlowerStatic(_)
        | PartEffect::GunsKeepCharge
        | PartEffect::StopsLines
        | PartEffect::StaticPowers(_) => true,
        // A body mends without hands, and has nobody to lose.
        PartEffect::FasterRepair(_) | PartEffect::LayersForCrew => match foe.nature {
            Nature::Glyph => false,
            Nature::DeadShip { motes } => motes > 0,
        },
        PartEffect::FasterDrive(_) => match foe.habit {
            Habit::Runs { .. } => true,
            Habit::Hunts(_) | Habit::Smothers | Habit::Boards | Habit::Hungry => false,
        },
        // Nobody boards a foe, and the rest is for the map.
        PartEffect::ChokesBoarders(_)
        | PartEffect::Key
        | PartEffect::CarriesWrecks
        | PartEffect::MoreSalvage(_)
        | PartEffect::SlipsPast(_)
        | PartEffect::BiggerTank(_) => false,
    }
}

/// Whether a gun is aimed at a room, which takes a scanner.
fn is_aimed(gun: GunId) -> bool {
    match gun.spec().action {
        GunAction::Scatter { .. } => false,
        GunAction::Pulse { .. }
        | GunAction::Spike { .. }
        | GunAction::Cutter { .. }
        | GunAction::Jammer { .. }
        | GunAction::Brood { .. } => true,
    }
}

fn spends_spikes(gun: GunId) -> bool {
    match gun.spec().action {
        GunAction::Spike { .. } => true,
        GunAction::Pulse { .. }
        | GunAction::Cutter { .. }
        | GunAction::Jammer { .. }
        | GunAction::Scatter { .. }
        | GunAction::Brood { .. } => false,
    }
}

#[test]
fn every_hull_has_a_room_for_everything_and_the_first_ship_fits_in_its_own() {
    for id in HullId::ALL {
        let rooms = id.spec().blueprint.rooms;
        let holds = |holds| rooms.iter().any(|room| room.holds == holds);
        for system in SYSTEMS {
            assert!(holds(RoomUse::System(system)), "{id:?} has no {system:?}");
        }
        assert!(holds(RoomUse::Helm) && !holds(RoomUse::Heart), "{id:?}");
    }
    let hull = FIRST_SHIP.design.spec();
    let takes: u8 = FIRST_SHIP.guns.iter().map(|gun| gun.spec().power.0).sum();
    assert!(FIRST_SHIP.guns.len() <= usize::from(hull.gun_slots));
    assert!(FIRST_SHIP.parts.len() <= usize::from(hull.part_slots));
    assert!(FIRST_SHIP.crew.len() <= usize::from(hull.crew_limit));
    assert!(FIRST_SHIP.spikes <= hull.spikes);
    assert!(Level(takes) <= FIRST_SHIP.systems.guns);
}

/// Who a gun is fired at: a glyph has no crew to hurt.
#[derive(Clone, Copy)]
enum FiredAt {
    Crewed,
    Glyph,
}

/// What a gun gives, more being better, for comparing two of one family.
/// Families are not compared: they are for different things.
fn strengths(gun: GunId, at: FiredAt) -> (&'static str, Vec<i32>) {
    let spec = gun.spec();
    let of = |hit: Hit| {
        vec![
            i32::from(hit.hull.0),
            i32::from(hit.room.0),
            match at {
                FiredAt::Crewed => i32::from(hit.crew.0),
                FiredAt::Glyph => 0,
            },
            i32::from(hit.leaves_static.0),
        ]
    };
    let (family, mut gives) = match spec.action {
        GunAction::Pulse { shots, hit } => ("pulse", [of(hit), vec![shots.into()]].concat()),
        GunAction::Spike { hit } => ("spike", of(hit)),
        GunAction::Cutter { hit, weakened } => {
            ("cutter", [of(hit), vec![-i32::from(weakened.0)]].concat())
        }
        GunAction::Jammer { power, lasts } => ("jammer", vec![power.0.into(), lasts.0 as i32]),
        GunAction::Scatter { shots, hit } => ("scatter", [of(hit), vec![shots.into()]].concat()),
        GunAction::Brood { motes } => ("brood", vec![motes.into()]),
    };
    gives.push(-i32::from(spec.power.0));
    gives.push(-(spec.charge.0 as i32));
    (family, gives)
}

#[test]
fn no_gun_is_simply_better_than_another_of_its_family() {
    let mut ships: Vec<GunId> = Vec::new();
    let mut kept: Vec<GunId> = Vec::new();
    for gun in GunId::ALL {
        match gun.spec().market {
            Market::Ships { .. } => ships.push(gun),
            Market::Stations => kept.push(gun),
            Market::Bodies => {}
        }
    }
    let is_better = |one: GunId, other: GunId, at: FiredAt| {
        let ((family, ones), (others_family, others)) = (strengths(one, at), strengths(other, at));
        family == others_family && ones.iter().zip(&others).all(|(one, other)| one >= other)
    };
    for other in ships.iter().copied() {
        for one in ships.iter().copied().filter(|one| *one != other) {
            let better = is_better(one, other, FiredAt::Crewed);
            assert!(!better, "nobody would fit {other:?} over {one:?}");
        }
        // What a station keeps is paid for its knack, and hits with less.
        for one in kept.iter().copied() {
            let better = is_better(one, other, FiredAt::Glyph);
            assert!(!better, "{one:?} is {other:?} and a knack for nothing");
        }
    }
}

/// How full a gun is is a part of what it takes to fill.
#[test]
fn every_gun_takes_time_to_charge() {
    for gun in GunId::ALL {
        assert!(gun.spec().charge > Beats(0), "{gun:?}");
    }
}

/// A key that opens nothing is a part nobody wants.
#[test]
fn every_key_has_a_lock() {
    for part in PartId::ALL {
        if part.spec().effect == PartEffect::Key {
            let opens = |lock: &LockId| lock.spec().needs == Requirement::Part(part);
            assert!(LockId::ALL.iter().any(opens), "{part:?} opens nothing");
        }
    }
}

/// What the rules of a fight take for granted of every vessel: a line can be
/// drawn from one room to another, and the guns fit in the bits of a number.
/// Static falls every so many beats, and never every none.
#[test]
fn every_vessel_has_rooms_enough_and_no_more_guns_than_a_fight_counts() {
    for id in ConditionId::ALL {
        match id.spec().rule {
            ConditionRule::FallingStatic(every) => assert!(every > Beats(0), "{id:?}"),
            ConditionRule::HalfSight
            | ConditionRule::NoDodging
            | ConditionRule::MorePower(_)
            | ConditionRule::SlowerShields(_)
            | ConditionRule::FasterStatic(_)
            | ConditionRule::FasterGuns(_)
            | ConditionRule::SlowerMending(_)
            | ConditionRule::DrowsyFoe { .. } => {}
        }
    }
    let vessels = HullId::ALL
        .into_iter()
        .map(|id| {
            let spec = id.spec();
            (
                spec.name,
                spec.blueprint.rooms.len(),
                usize::from(spec.gun_slots),
            )
        })
        .chain(FoeId::ALL.into_iter().map(|id| {
            let spec = id.spec();
            (spec.name, spec.body.rooms.len(), spec.guns.len())
        }));
    for (name, rooms, guns) in vessels {
        assert!(
            rooms >= 2 && guns < 32,
            "{name}: {rooms} rooms, {guns} guns"
        );
    }
}

/// Everything the tables mark as a station's.
fn signature_things() -> Vec<Item> {
    let guns = GunId::ALL
        .into_iter()
        .filter(|gun| gun.spec().market == Market::Stations)
        .map(Item::Gun);
    let parts = PartId::ALL
        .into_iter()
        .filter(|part| part.spec().from == PartFrom::Stations)
        .map(Item::Part);
    guns.chain(parts).collect()
}

#[test]
fn every_signature_thing_is_kept_by_one_kind_of_station_and_nothing_else_is() {
    let kept: Vec<Item> = StationId::ALL
        .into_iter()
        .flat_map(|id| id.spec().keeps)
        .map(|kept| kept.item)
        .collect();
    let things = signature_things();
    for thing in &things {
        let at = kept.iter().filter(|item| *item == thing).count();
        assert_eq!(at, 1, "{thing:?}");
        assert!(stations::price(*thing) > Some(Salvage(0)), "{thing:?}");
    }
    assert_eq!(kept.len(), things.len(), "{kept:?}");
    for id in StationId::ALL {
        assert!((1..=2).contains(&id.spec().keeps.len()), "{id:?}");
        assert!(!id.spec().keeper.is_empty(), "{id:?} says nothing");
    }
}

/// A signature gun that bends nothing is only another gun, and one of the
/// stores that bends something is one everybody has.
#[test]
fn a_gun_bends_a_rule_exactly_when_a_station_keeps_it() {
    for gun in GunId::ALL {
        let spec = gun.spec();
        let kept = spec.market == Market::Stations;
        assert_eq!(kept, spec.knack != Knack::Plain, "{gun:?}");
    }
}

/// Where the seven of a world stand, from the source inward: `world.rs` has
/// the same.
const STANDS: [Ground; 7] = [
    Ground::NearSource,
    Ground::Deep,
    Ground::Deep,
    Ground::Deep,
    Ground::BeforeWall,
    Ground::BeforeWall,
    Ground::Shallows,
];

/// The seven of a world: three that answer a voice each, on any grounds they
/// may stand on but not all past the wall, and then from the source inward
/// four that answer none. Whichever voice has no answer, wherever the three
/// stand and whatever was picked before, there is a kind left for each.
#[test]
fn a_world_is_never_short_of_a_kind_of_station() {
    for left_out in VoiceId::ALL {
        let answers: Vec<StationId> = StationId::ALL
            .into_iter()
            .filter(|id| id.spec().answers.is_some_and(|voice| voice != left_out))
            .collect();
        assert_eq!(answers.len(), 3, "without {left_out:?}: {answers:?}");
        let seatings = seatings(&answers);
        assert!(!seatings.is_empty(), "no place for {answers:?}");
        for seated in seatings {
            let left: Vec<Ground> = (0..STANDS.len())
                .filter(|stand| !seated.contains(stand))
                .map(|stand| STANDS[stand])
                .collect();
            pick_on(&left, &mut Vec::new());
        }
    }
}

/// Every way to seat these, each on a place in [`STANDS`], with one of them
/// before the wall.
fn seatings(kinds: &[StationId]) -> Vec<Vec<usize>> {
    let mut seatings: Vec<Vec<usize>> = vec![Vec::new()];
    for kind in kinds {
        seatings = seatings
            .iter()
            .flat_map(|seated| {
                (0..STANDS.len())
                    .filter(move |stand| kind.spec().stands.contains(&STANDS[*stand]))
                    .filter(move |stand| !seated.contains(stand))
                    .map(move |stand| [seated.as_slice(), &[stand]].concat())
            })
            .collect();
    }
    seatings.retain(|seated| {
        seated.iter().any(|stand| match STANDS[*stand] {
            Ground::Shallows | Ground::BeforeWall => true,
            Ground::Deep | Ground::NearSource => false,
        })
    });
    seatings
}

/// Every way to go on from what is picked, of the kinds that answer nothing.
fn pick_on(grounds: &[Ground], picked: &mut Vec<StationId>) {
    let Some((ground, rest)) = grounds.split_first() else {
        return;
    };
    let open: Vec<StationId> = StationId::ALL
        .into_iter()
        .filter(|id| id.spec().answers.is_none() && id.spec().stands.contains(ground))
        .filter(|id| !picked.contains(id))
        .collect();
    assert!(!open.is_empty(), "nothing for {ground:?} after {picked:?}");
    for id in open {
        picked.push(id);
        pick_on(rest, picked);
        picked.pop();
    }
}

#[test]
fn every_voice_has_an_answer_somewhere() {
    for voice in VoiceId::ALL {
        let answers = |id: &StationId| id.spec().answers == Some(voice);
        assert!(StationId::ALL.iter().any(answers), "{voice:?}");
    }
}
