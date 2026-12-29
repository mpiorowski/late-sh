use super::conditions::ConditionId;
use super::crew_names::CREW_NAMES;
use super::events::EventId;
use super::foes::FoeId;
use super::guns::GunId;
use super::hulls::{FIRST_SHIP, HullId};
use super::locks::LockId;
use super::model::{
    ConditionRule, Effect, EventFoe, EventOutcome, FoeSpec, GunAction, Hit, Market, Nature,
    PartEffect, Rank, Requirement, Tier,
};
use super::parts::PartId;
use super::signal::{HEART_FOE, VoiceId};
use crate::app::atlas::ship::blueprint::{
    ArtSize, Blueprint, FOE_ART, HULL_ART, RoomId, RoomUse, System, Tile,
};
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
    let kinds: [Vec<&str>; 6] = [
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
        | Effect::Reveal(_) => false,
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

/// What a gun gives, more being better, for comparing two of one family.
/// Families are not compared: they are for different things.
fn strengths(gun: GunId) -> (&'static str, Vec<i32>) {
    let spec = gun.spec();
    let of = |hit: Hit| {
        vec![
            i32::from(hit.hull.0),
            i32::from(hit.room.0),
            i32::from(hit.crew.0),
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
    let ships: Vec<GunId> = GunId::ALL
        .into_iter()
        .filter(|gun| match gun.spec().market {
            Market::Ships { .. } => true,
            Market::Bodies => false,
        })
        .collect();
    for one in &ships {
        for other in &ships {
            let ((family, ones), (others_family, others)) = (strengths(*one), strengths(*other));
            if one == other || family != others_family {
                continue;
            }
            let better = ones.iter().zip(&others).all(|(one, other)| one >= other);
            assert!(!better, "nobody would fit {other:?} over {one:?}");
        }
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
