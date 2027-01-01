//! What the clock does, whoever is watching: each thing once, however many
//! replicas look, and the fights a house wins together.

use chrono::{DateTime, Duration, NaiveTime, Utc};
use late_core::models::atlas::{
    AtlasCaptain, AtlasDeed, AtlasFind, AtlasFindParams, AtlasSector, AtlasSiege, AtlasSiegeParams,
    AtlasSurvey, AtlasWorld, AtlasWorldState,
};
use late_core::models::user::User;
use tokio::time::Instant;
use uuid::Uuid;

use super::act::{self, Asked};
use super::command::{CaptainCommand, CaptainDone, CaptainError, CaptainRefusal};
use super::fixture::{House, a_nest, ended, house, post_cost, sector_with, sky};
use super::lease::LeaseId;
use super::queue::PATIENCE;
use super::rows;
use super::settle::{Settled, settle};
use crate::app::atlas::base::model::OutpostState;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::{Falls, Fuel, Light, RollSeed, Salvage, Survey};
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::house::model::{Deed, OldSignal, Sectors, Voice, WorldPhase};
use crate::app::atlas::house::{night, siege};
use crate::app::atlas::records::{Keeper, Kept, spot};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::unit::{CaptainId, ExpeditionId, SiegeId, Wins};
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::voyage::expedition;
use crate::app::atlas::voyage::model::{
    Encounter, ExpeditionEnd, Facing, HelmOrder, HelmRefusal, Told,
};
use crate::app::atlas::world::{Coord, Distance, HOME, SiteSlot};

fn outpost_ground() -> Coord {
    Coord::new(i32::from(HOME.x()) + 7, HOME.y().into()).expect("on the map")
}

impl House {
    /// What two replicas do on the same tick, and one a little later.
    async fn tick(&self, now: DateTime<Utc>) {
        let (one, two) = tokio::join!(self.svc.settle_house_at(now), self.svc.settle_house_at(now));
        one.expect("one settle");
        two.expect("the other");
        self.svc
            .settle_house_at(now + Duration::seconds(10))
            .await
            .expect("a third");
    }

    /// The deeds of the log that are of one kind, the oldest first.
    async fn deeds(&self, now: DateTime<Utc>, wanted: impl Fn(&Deed) -> bool) -> Vec<Deed> {
        let house = self.house(now).await;
        let deeds = house.log.iter().rev().map(|line| line.deed.clone());
        deeds.filter(wanted).collect()
    }

    /// A siege of the outpost at `at` that takes `needs` wins.
    async fn besiege(&self, at: Coord, needs: i16, now: DateTime<Utc>) -> SiegeId {
        let id = SiegeId(Uuid::now_v7());
        let mut client = self.test_db.db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        let world = AtlasWorld::lock_open(&tx)
            .await
            .expect("lock")
            .expect("a world");
        let params = AtlasSiegeParams {
            id: id.0,
            world_id: world.id,
            at: spot(at),
            foe: rows::stored(&FoeId::Lurk).expect("a foe"),
            needs,
            opened_at: now,
            closes_at: now + Duration::hours(48),
        };
        let opened = AtlasSiege::open_in_tx(&tx, &params, now).await;
        assert!(opened.expect("open a siege"));
        tx.commit().await.expect("commit");
        id
    }

    /// One wave fought by `user`, from the base it comes at.
    async fn defend(
        &self,
        user: &User,
        at: Coord,
        siege: SiegeId,
        now: DateTime<Utc>,
    ) -> Result<Told, CaptainRefusal> {
        self.edit(user, now, |captain| {
            captain.whereabouts = Whereabouts::Docked { at };
        })
        .await;
        let lease = self.helm(user, now).await;
        self.order(user, lease, HelmOrder::Defend { siege }, now)
            .await?;
        self.win(user, lease, now).await
    }

    /// Win the fight they are in.
    async fn win(
        &self,
        user: &User,
        lease: LeaseId,
        now: DateTime<Utc>,
    ) -> Result<Told, CaptainRefusal> {
        let captain = self.captain(user, now).await.captain;
        match self
            .ask(user, lease, ended(&captain, FightEnd::Won), now)
            .await?
        {
            CaptainDone::Helm { told, .. } => Ok(told),
            other => panic!("expected the end of a fight, got {other:?}"),
        }
    }

    /// Put the Old Signal where a test needs it.
    async fn set_signal(&self, signal: &OldSignal) {
        let mut client = self.test_db.db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        let world = AtlasWorld::lock_open(&tx)
            .await
            .expect("lock")
            .expect("a world");
        let state = AtlasWorldState::find(&*tx, world.id).await.expect("state");
        let to = rows::stored(signal).expect("a signal");
        let moved =
            AtlasWorldState::move_signal_in_tx(&tx, world.id, state.signal.as_ref(), &to).await;
        assert!(moved.expect("move it"));
        tx.commit().await.expect("commit");
    }
}

async fn send_out(house: &House, user: &User, target: Coord) -> (ExpeditionId, DateTime<Utc>) {
    let lease = house.helm(user, house.start).await;
    let id = ExpeditionId(Uuid::now_v7());
    let order = HelmOrder::SendOut { id, target };
    match house.order(user, lease, order, house.start).await {
        Ok(Told::SentOut { lands_at }) => (id, lands_at),
        other => panic!("expected it to leave, got {other:?}"),
    }
}

#[tokio::test]
async fn an_expedition_lands_once_and_the_first_one_down_is_the_finder() {
    let house = house().await;
    let target = sector_with(2, |holds| holds == Encounter::Still);
    let (_, lands_at) = send_out(&house, &house.kira, target).await;
    send_out(&house, &house.ola, target).await;
    let bank = house.captain(&house.kira, house.start).await.captain.bank;

    let early = house.house(lands_at - Duration::seconds(1)).await;
    assert_eq!(early.out.len(), 2);
    assert!(!early.map.chart.is_lit(target));
    house.tick(lands_at).await;

    let lit = house
        .deeds(lands_at, |deed| matches!(deed, Deed::Lit { .. }))
        .await;
    assert_eq!(lit, [Deed::Lit { at: target }]);
    let seen = house.house(lands_at).await;
    assert!(seen.out.is_empty());
    let line = seen.log.iter().find(|line| line.deed == lit[0]);
    let line = line.expect("in the log");
    assert_eq!(
        (line.captain, line.at),
        (Some(CaptainId(house.kira.id)), lands_at)
    );
    for user in [&house.kira, &house.ola] {
        let state = house.captain(user, lands_at).await;
        assert_eq!(state.reports.len(), 1);
        assert_eq!(state.captain.whereabouts, Whereabouts::Docked { at: HOME });
    }
    let kira = house.captain(&house.kira, lands_at).await;
    assert_eq!(
        kira.captain.bank,
        Salvage(bank.0 + kira.reports[0].brought.salvage.0),
        "banked once"
    );
}

#[tokio::test]
async fn a_tow_and_the_autopilot_bring_a_ship_home_once() {
    let house = house().await;
    let (kira, ola, now) = (&house.kira, &house.ola, house.start);
    let still = HOME.neighbours().next().expect("a neighbour");
    house.light_in_peace(still, now).await;
    let (hers, theirs) = (house.helm(kira, now).await, house.helm(ola, now).await);
    house
        .edit(kira, now, |captain| captain.ship.tank = Fuel(1))
        .await;
    for (user, lease) in [(kira, hers), (ola, theirs)] {
        let launch = HelmOrder::Launch { from: HOME };
        house.order(user, lease, launch, now).await.expect("launch");
        house
            .edit(user, now, |captain| {
                if let Whereabouts::Voyage(voyage) = &mut captain.whereabouts {
                    voyage.cargo.salvage = Salvage(20);
                }
            })
            .await;
        let jump = HelmOrder::Jump { to: still };
        house.order(user, lease, jump, now).await.expect("jump");
    }
    let bank = house.captain(kira, now).await.captain.bank;
    house
        .order(ola, theirs, HelmOrder::HandOver, now)
        .await
        .expect("hand over");
    let out = house.captain(kira, now).await.captain;
    let Whereabouts::Adrift(adrift) = &out.whereabouts else {
        panic!("expected her adrift, got {:?}", out.whereabouts);
    };

    house.tick(adrift.tow_at).await;
    let towed = house.captain(kira, adrift.tow_at).await.captain;
    assert_eq!(towed.whereabouts, Whereabouts::Docked { at: HOME });
    assert_eq!(towed.bank, Salvage(bank.0 + 10), "half pays for the tow");
    let flown = house.captain(ola, adrift.tow_at).await.captain;
    assert_eq!(flown.whereabouts, Whereabouts::Docked { at: HOME });
    assert_eq!(flown.bank, Salvage(bank.0 + 20), "all of it");
}

/// Nobody is stuck at a base the dark cut off: the way home costs the time.
#[tokio::test]
async fn a_ship_at_a_cut_off_base_is_towed_home_for_nothing() {
    let house = house().await;
    let (kira, now, at) = (&house.kira, house.start, outpost_ground());
    house.build(&house.ola, at, now).await;
    let lease = house.helm(kira, now).await;
    let tow = HelmOrder::TowHome;
    assert_eq!(
        house.order(kira, lease, tow, now).await,
        Err(CaptainRefusal::Helm(HelmRefusal::RoadHome))
    );
    house
        .edit(kira, now, |captain| {
            captain.whereabouts = Whereabouts::Docked { at };
        })
        .await;
    let before = house.captain(kira, now).await.captain;
    let told = house.order(kira, lease, tow, now).await;
    let Ok(Told::Towed { lands_at }) = told else {
        panic!("expected a tow, got {told:?}");
    };
    assert!(lands_at > now);

    house.tick(lands_at).await;
    let after = house.captain(kira, lands_at).await.captain;
    assert_eq!(after.whereabouts, Whereabouts::Docked { at: HOME });
    assert_eq!((after.bank, after.ship), (before.bank, before.ship));
}

#[tokio::test]
async fn a_siege_opens_once_whoever_looks() {
    let house = house().await;
    // One outpost alone is left in peace.
    let west = Coord::new(i32::from(HOME.x()) - 7, HOME.y().into()).expect("on the map");
    for at in [outpost_ground(), west] {
        house.build(&house.kira, at, house.start).await;
    }
    let map = house.house(house.start).await;
    let mut now = house.start;
    while siege::due(&map.map, SiegeId(Uuid::nil()), 1, now, RollSeed(1)).is_none() {
        now += Duration::minutes(1);
        assert!(now < house.start + Duration::days(60), "no siege comes");
    }
    house.tick(now).await;
    let seen = house.house(now).await;
    let [siege] = seen.map.sieges.as_slice() else {
        panic!("expected one siege, got {:?}", seen.map.sieges);
    };
    assert_eq!(siege.opened_at, now);
    let opened = house
        .deeds(now, |deed| matches!(deed, Deed::SiegeOpened { .. }))
        .await;
    assert_eq!(opened.len(), 1);

    // Won within the moment it came in, it is not followed by another.
    house
        .defend(&house.kira, siege.at, siege.id, now)
        .await
        .expect("one win is all it takes");
    house.tick(now).await;
    assert!(house.house(now).await.map.sieges.is_empty());
}

#[tokio::test]
async fn a_siege_is_held_by_different_captains_and_not_by_one_twice() {
    let house = house().await;
    let (kira, ola, now, at) = (&house.kira, &house.ola, house.start, outpost_ground());
    house.build(kira, at, now).await;
    let siege = house.besiege(at, 2, now).await;

    house.defend(kira, at, siege, now).await.expect("one win");
    assert_eq!(
        house.defend(kira, at, siege, now).await,
        Err(CaptainRefusal::Helm(HelmRefusal::AlreadyWon))
    );
    {
        // Whatever a rule believed, the rows count her once.
        let mut client = house.test_db.db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        let world = AtlasWorld::lock_open(&tx)
            .await
            .expect("lock")
            .expect("a world");
        let again = AtlasSiege::win_in_tx(&tx, world.id, siege.0, kira.id, now).await;
        assert!(!again.expect("count it"));
    }
    let going = house.house(now).await;
    assert_eq!(going.map.sieges[0].won_by, [CaptainId(kira.id)]);
    assert_eq!(going.map.sieges[0].needs, Wins(2));

    let bank = house.captain(kira, now).await.captain.bank;
    house.defend(ola, at, siege, now).await.expect("the other");
    let held = house.house(now).await;
    assert!(held.map.sieges.is_empty());
    assert_eq!(held.defenders[&at], [CaptainId(kira.id), CaptainId(ola.id)]);
    assert_eq!(held.log[0].deed, Deed::SiegeHeld { siege, at });
    assert!(house.captain(kira, now).await.captain.bank > bank, "paid");

    // And it is over: its window closing takes nothing.
    let paid = house.captain(kira, now).await.captain.bank;
    let later = now + Duration::hours(49);
    house.svc.settle_house_at(later).await.expect("settle");
    assert_eq!(house.captain(kira, later).await.captain.bank, paid);
    assert!(matches!(
        house.house(later).await.map.outposts[0].state,
        OutpostState::Standing { .. }
    ));
}

#[tokio::test]
async fn an_outpost_nobody_held_falls_once_and_its_ships_are_at_home() {
    let house = house().await;
    let (kira, ola, now, at) = (&house.kira, &house.ola, house.start, outpost_ground());
    house.build(kira, at, now).await;
    house
        .edit(ola, now, |captain| {
            captain.whereabouts = Whereabouts::Docked { at };
        })
        .await;
    // Out by hand on the outpost, with nothing left in the tank.
    house.stand_at(kira, at, now).await;
    house
        .edit(kira, now, |captain| captain.ship.tank = Fuel(0))
        .await;
    let siege = house.besiege(at, 1, now).await;
    let closed = now + Duration::hours(48);
    house.tick(closed).await;

    let seen = house.house(closed).await;
    assert_eq!(
        seen.map.outposts[0].state,
        OutpostState::Fallen { paid: Salvage(0) }
    );
    assert!(seen.map.sieges.is_empty() && seen.map.chart.is_lit(at));
    let lost = house
        .deeds(closed, |deed| matches!(deed, Deed::SiegeLost { .. }))
        .await;
    assert_eq!(lost, [Deed::SiegeLost { siege, at }]);
    let stranded = house.captain(kira, closed).await.captain.whereabouts;
    let Whereabouts::Adrift(adrift) = &stranded else {
        panic!("expected kira adrift, got {stranded:?}");
    };
    assert_eq!((adrift.voyage.at, adrift.since), (at, closed));
    assert_eq!(
        house.captain(ola, closed).await.captain.whereabouts,
        Whereabouts::Docked { at: HOME }
    );

    // Paid for again, it stands again.
    let salvage = post_cost(&house.house(closed).await.map, at);
    house
        .edit(kira, closed, |captain| captain.bank = salvage)
        .await;
    let give = CaptainCommand::GiveOutpost { at, salvage };
    house
        .ask_under(kira, None, give, closed)
        .await
        .expect("give");
    assert!(matches!(
        house.house(closed).await.map.outposts[0].state,
        OutpostState::Standing { .. }
    ));
}

#[tokio::test]
async fn a_voice_grows_back_once_and_the_heart_shuts() {
    let house = house().await;
    let now = house.start;
    let until = now + Duration::hours(1);
    let sings = Voice::Sings {
        needs: Wins(1),
        won_by: Vec::new(),
        last_win: None,
    };
    house
        .set_signal(&OldSignal::Singing {
            voices: [Voice::Silent { until }, sings.clone(), sings.clone(), sings],
        })
        .await;
    house.tick(until - Duration::minutes(1)).await;
    let returned = |deed: &Deed| matches!(deed, Deed::VoiceReturned { .. });
    assert!(house.deeds(now, returned).await.is_empty());
    house.tick(until).await;
    assert_eq!(
        house.deeds(until, returned).await,
        [Deed::VoiceReturned {
            voice: VoiceId::Hum
        }]
    );

    house
        .set_signal(&OldSignal::Open {
            until: until + Duration::hours(1),
            needs: Wins(2),
            won_by: Vec::new(),
        })
        .await;
    let shut = until + Duration::hours(1);
    house.tick(shut).await;
    let shuts = |deed: &Deed| *deed == Deed::HeartShut;
    assert_eq!(house.deeds(shut, shuts).await.len(), 1);
    assert!(matches!(
        house.house(shut).await.map.signal,
        OldSignal::Singing { .. }
    ));
}

/// Past the wall with nothing in the way, the nearest first, and none that
/// [`House::take_bearings`] lights.
fn quiet_deep() -> impl Iterator<Item = Coord> {
    let sky = sky();
    let mut all: Vec<Coord> = Coord::all()
        .filter(|at| at.is_deep() && at.y() > HOME.y())
        .filter(|at| encounter::holds(&sky, *at).encounter == Encounter::Still)
        .collect();
    all.sort_by_key(|at| (at.distance(HOME), *at));
    all.into_iter()
}

/// Send a ship with all the fuel it takes. When it lands.
async fn send_deep(house: &House, user: &User, target: Coord, now: DateTime<Utc>) -> DateTime<Utc> {
    let fuel = |captain: &mut Captain| captain.ship.tank = Fuel(60);
    house.edit(user, now, fuel).await;
    let lease = house.helm(user, now).await;
    let id = ExpeditionId(Uuid::now_v7());
    let order = HelmOrder::SendOut { id, target };
    match house.order(user, lease, order, now).await {
        Ok(Told::SentOut { lands_at }) => lands_at,
        other => panic!("expected it to leave, got {other:?}"),
    }
}

/// Of the day the ship was there, and one for all who were there that day. The
/// map counts the same ones when it is read again.
#[tokio::test]
async fn a_bearing_is_of_the_day_a_ship_landed_and_there_is_one_a_day() {
    let house = house().await;
    let ground: Vec<Coord> = quiet_deep().take(3).collect();
    let lands_at = send_deep(&house, &house.kira, ground[0], house.start).await;
    send_deep(&house, &house.ola, ground[1], house.start).await;
    let late = house.start + Duration::days(3);
    house.tick(late).await;
    let taken = async |now| {
        let seen = house.house(now).await;
        let mut taken = Vec::new();
        for line in seen.log.iter().rev() {
            if let Deed::BearingTaken { at, nth } = line.deed {
                taken.push((line.at, line.captain, at, nth.get()));
            }
        }
        assert_eq!(usize::from(seen.map.bearings.taken()), taken.len());
        taken
    };
    // Both were due at the same moment, so either was the first.
    let first = taken(late).await;
    let (kira, ola) = (CaptainId(house.kira.id), CaptainId(house.ola.id));
    let hers = [(lands_at, Some(kira), ground[0], 1)];
    let theirs = [(lands_at, Some(ola), ground[1], 1)];
    assert!(first == hers || first == theirs, "{first:?}");

    let lands_at = send_deep(&house, &house.kira, ground[2], late).await;
    house.tick(lands_at).await;
    let both = taken(lands_at).await;
    assert_eq!(both[0], first[0]);
    assert_eq!(both[1..], [(lands_at, Some(kira), ground[2], 2)]);
}

/// Two orders a moment apart, one on either side of midnight, and the later one
/// has the lock first. The day before had its chance, and what the next read of
/// the map counts is what the log tells of.
#[tokio::test]
async fn a_day_that_comes_in_after_the_next_one_gives_no_bearing() {
    let house = house().await;
    let (kira, ola) = (&house.kira, &house.ola);
    let after = midnight(house.start, 1);
    let before = after - Duration::seconds(1);
    let ground: Vec<Coord> = quiet_deep().take(2).collect();
    let hers = house.helm(kira, before).await;
    house
        .beside(kira, hers, ground[0], Salvage(0), before)
        .await;
    let theirs = house.helm(ola, before).await;
    house
        .beside(ola, theirs, ground[1], Salvage(0), before)
        .await;

    for (user, lease, to, now) in [
        (kira, hers, ground[0], after),
        (ola, theirs, ground[1], before),
    ] {
        let jump = HelmOrder::Jump { to };
        house.order(user, lease, jump, now).await.expect("jump");
    }

    let seen = house.house(after).await;
    assert!(ground.iter().all(|at| seen.map.chart.is_lit(*at)));
    let is_bearing = |deed: &Deed| matches!(deed, Deed::BearingTaken { .. });
    let taken: Vec<_> = seen
        .log
        .iter()
        .filter(|line| is_bearing(&line.deed))
        .collect();
    let [line] = taken[..] else {
        panic!("expected one bearing, got {taken:?}");
    };
    assert_eq!((line.captain, line.at), (Some(CaptainId(kira.id)), after));
    assert_eq!(seen.map.bearings.taken(), 1);
}

#[tokio::test]
async fn the_last_bearing_makes_the_fix_and_the_source_can_be_found() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let source = sector_with(1, |holds| holds == Encounter::OldSignal);
    house.take_bearings(49, now).await;
    let lease = house.helm(kira, now).await;
    house.beside(kira, lease, source, Salvage(0), now).await;
    let fuel = |captain: &mut Captain| captain.ship.tank = Fuel(60);
    house.edit(kira, now, fuel).await;
    let jump = HelmOrder::Jump { to: source };
    assert_eq!(house.order(kira, lease, jump, now).await, Ok(Told::Static));
    let before = house.house(now).await;
    assert_eq!(before.map.chart.survey(source), Survey::Dark);
    assert_eq!(
        (before.map.bearings.taken(), before.map.bearings.is_fix()),
        (49, false)
    );

    let at = quiet_deep().next().expect("a quiet one");
    let lands_at = send_deep(&house, &house.ola, at, now).await;
    house.tick(lands_at).await;
    let scouted = Deed::Scouted { at: source };
    let of_it =
        |deed: &Deed| matches!(deed, Deed::BearingTaken { .. } | Deed::FixMade) || *deed == scouted;
    let deeds = house.deeds(lands_at, of_it).await;
    let [
        ..,
        Deed::BearingTaken { at: on, nth },
        Deed::FixMade,
        Deed::Scouted { .. },
    ] = deeds[..]
    else {
        panic!("expected the last one, the fix and the source, got {deeds:?}");
    };
    assert_eq!((on, nth.get()), (at, 50));
    let fixed = house.house(lands_at).await;
    assert!(fixed.map.bearings.is_fix());
    assert_eq!(fixed.map.chart.survey(source), Survey::Scouted);

    house
        .edit(kira, lands_at, |captain| {
            if let Whereabouts::Voyage(voyage) = &mut captain.whereabouts {
                voyage.at = voyage.came_from;
            }
        })
        .await;
    let lease = house.helm(kira, lands_at).await;
    let told = house.order(kira, lease, jump, lands_at).await;
    assert!(matches!(told, Ok(Told::Arrived { .. })), "{told:?}");
}

/// A house with nothing left to light past the wall has its fix at once, and
/// the next read of the map knows it with one bearing of fifty.
#[tokio::test]
async fn the_last_ground_past_the_wall_makes_the_fix_too() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let source = sector_with(1, |holds| holds == Encounter::OldSignal);
    let last = quiet_deep().next().expect("a quiet one");
    let rest = Coord::all().filter(|at| at.is_deep() && *at != source && *at != last);
    house.light(rest, now).await;
    assert!(!house.house(now).await.map.bearings.is_fix());

    let lands_at = send_deep(&house, kira, last, now).await;
    house.tick(lands_at).await;
    let scouted = Deed::Scouted { at: source };
    let of_it =
        |deed: &Deed| matches!(deed, Deed::BearingTaken { .. } | Deed::FixMade) || *deed == scouted;
    let deeds = house.deeds(lands_at, of_it).await;
    let [
        Deed::BearingTaken { at, nth },
        Deed::FixMade,
        Deed::Scouted { .. },
    ] = deeds[..]
    else {
        panic!("expected a bearing, the fix and the source, got {deeds:?}");
    };
    assert_eq!((at, nth.get()), (last, 1));
    let bearings = house.house(lands_at).await.map.bearings;
    assert_eq!((bearings.taken(), bearings.is_fix()), (1, true));
}

#[tokio::test]
async fn the_heart_falls_to_two_captains_and_the_next_world_opens_once() {
    let house = house().await;
    let (kira, ola, now) = (&house.kira, &house.ola, house.start);
    let source = sector_with(1, |holds| holds == Encounter::OldSignal);
    house.take_bearings(50, now).await;
    // Two wins for the heart, whether kira and ola count yet or not.
    house.crowd(5, now).await;
    house
        .set_signal(&OldSignal::Open {
            until: now + Duration::hours(72),
            needs: Wins(2),
            won_by: Vec::new(),
        })
        .await;
    let first = house.house(now).await.map.world.clone();
    let face = HelmOrder::Face(Facing::Heart);
    for user in [kira, ola] {
        let lease = house.helm(user, now).await;
        house.beside(user, lease, source, Salvage(0), now).await;
        let jump = HelmOrder::Jump { to: source };
        house.order(user, lease, jump, now).await.expect("arrive");
        house.order(user, lease, face, now).await.expect("face it");
        house.win(user, lease, now).await.expect("win");
        if user.id == kira.id {
            assert_eq!(
                house.order(kira, lease, face, now).await,
                Err(CaptainRefusal::Helm(HelmRefusal::AlreadyWon))
            );
        }
    }

    let over = house.house(now).await;
    let WorldPhase::Closed { at, next_at } = over.map.phase else {
        panic!("expected the world over, got {:?}", over.map.phase);
    };
    assert_eq!(at, now);
    assert_eq!(over.map.signal, OldSignal::Fallen { at: now });
    let page: Vec<_> = over.last_page.iter().map(|tally| tally.captain).collect();
    assert!(page.contains(&CaptainId(kira.id)) && page.contains(&CaptainId(ola.id)));

    // Nobody flies on; a ship that is out still comes home.
    let lease = house.helm(kira, now).await;
    let on = HelmOrder::Jump {
        to: source.neighbours().next().expect("a neighbour"),
    };
    assert_eq!(
        house.order(kira, lease, on, now).await,
        Err(CaptainRefusal::Helm(HelmRefusal::WorldClosed))
    );
    let told = house.order(kira, lease, HelmOrder::HandOver, now).await;
    let Ok(Told::HandedOver { lands_at }) = told else {
        panic!("expected it on its way home, got {told:?}");
    };
    if lands_at < next_at {
        house.tick(lands_at).await;
        assert_eq!(
            house.captain(kira, lands_at).await.captain.whereabouts,
            Whereabouts::Docked { at: HOME }
        );
    }
    let early = house.house(next_at - Duration::minutes(1)).await;
    assert_eq!(early.map.world, first);

    house.tick(next_at).await;
    let next = house.house(next_at).await;
    assert_ne!(next.map.world, first);
    assert_eq!(next.map.phase, WorldPhase::Open);
    let log: Vec<_> = next.log.iter().map(|line| &line.deed).collect();
    assert_eq!(log, [&Deed::WorldOpened]);
    let carried = house.captain(kira, next_at).await;
    assert_eq!(
        (carried.captain.marks, carried.captain.whereabouts),
        (1, Whereabouts::Docked { at: HOME })
    );
    assert_eq!(carried.helm, None, "the old helm is of the old world");
}

#[tokio::test]
async fn a_captain_that_cannot_be_read_holds_up_nobody_else() {
    let house = house().await;
    let target = a_nest();
    let (_, lands_at) = send_out(&house, &house.kira, target).await;
    send_out(&house, &house.ola, target).await;
    {
        let mut client = house.test_db.db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        let world = AtlasWorld::lock_open(&tx)
            .await
            .expect("lock")
            .expect("a world");
        let me = CaptainId(house.kira.id);
        let row = AtlasCaptain::find_by_user(&*tx, world.id, me.0)
            .await
            .expect("read")
            .expect("a captain");
        let captain = rows::captain(row).expect("hers parses").captain;
        let mut params = rows::captain_params(world.id, me, &captain).expect("stored");
        params.state["ship"]["design"] = "dreadnought".into();
        AtlasCaptain::store_in_tx(&tx, &params)
            .await
            .expect("store");
        tx.commit().await.expect("commit");
    }
    house.tick(lands_at).await;
    assert_eq!(house.captain(&house.ola, lands_at).await.reports.len(), 1);
    let hers = house.svc.load_captain_at(house.kira.id, lands_at).await;
    let error = format!("{:?}", hers.expect_err("refused loudly"));
    assert!(error.contains(&house.kira.id.to_string()), "{error}");
}

#[tokio::test]
async fn an_account_that_is_deleted_leaves_its_light_and_its_wreck() {
    let house = house().await;
    let (kira, now, nest) = (&house.kira, house.start, a_nest());
    let lease = house.helm(kira, now).await;
    let captain = house.into_fight(kira, lease, nest, Salvage(20), now).await;
    let lost = ended(&captain, FightEnd::HullLost);
    house.ask(kira, lease, lost, now).await.expect("lost");
    {
        let client = house.test_db.db.get().await.expect("db client");
        User::delete_by_id(&client, kira.id).await.expect("delete");
    }
    let seen = house.house(now).await;
    assert_eq!(seen.map.wrecks.len(), 1);
    assert_eq!(seen.map.wrecks[0].owner, None);
    assert!(seen.captains.is_empty());
    assert!(seen.log.iter().all(|line| line.captain.is_none()));
}

/// What a captain does goes by the world as the clock has left it, so if
/// that could not be brought up to date nothing is done.
#[tokio::test]
async fn a_house_that_cannot_be_settled_lets_nobody_act_but_lands_its_ships() {
    let house = house().await;
    let (_, lands_at) = send_out(&house, &house.kira, a_nest()).await;
    {
        let mut client = house.test_db.db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        let world = AtlasWorld::lock_open(&tx)
            .await
            .expect("lock")
            .expect("a world");
        // A siege of nothing, which is no business of a ship's.
        let params = AtlasSiegeParams {
            id: Uuid::now_v7(),
            world_id: world.id,
            at: spot(outpost_ground()),
            foe: rows::stored(&FoeId::Lurk).expect("a foe"),
            needs: 1,
            opened_at: house.start,
            closes_at: lands_at,
        };
        AtlasSiege::open_in_tx(&tx, &params, house.start)
            .await
            .expect("open a siege");
        tx.commit().await.expect("commit");
    }
    let settled = house.svc.settle_house_at(lands_at).await;
    assert!(settled.is_err(), "{settled:?}");
    let client = house.test_db.db.get().await.expect("db client");
    let world = AtlasWorld::find_open(&**client)
        .await
        .expect("read")
        .expect("a world");
    let me = house.kira.id;
    let hers = AtlasCaptain::find_by_user(&**client, world.id, me).await;
    let hers = rows::captain(hers.expect("read").expect("a captain"))
        .expect("it parses")
        .captain;
    assert_eq!(hers.whereabouts, Whereabouts::Docked { at: HOME });
}

#[tokio::test]
async fn a_win_outlives_the_account_it_was_won_with() {
    let house = house().await;
    let (kira, ola, now, at) = (&house.kira, &house.ola, house.start, outpost_ground());
    house.build(kira, at, now).await;
    let siege = house.besiege(at, 2, now).await;
    house.defend(kira, at, siege, now).await.expect("one win");
    {
        let client = house.test_db.db.get().await.expect("db client");
        User::delete_by_id(&client, kira.id).await.expect("delete");
    }
    house.defend(ola, at, siege, now).await.expect("the other");
    let held = house.house(now).await;
    assert_eq!(held.log[0].deed, Deed::SiegeHeld { siege, at });
    assert_eq!(held.defenders[&at], [CaptainId(ola.id)]);
}

/// The next world opens between the look at the clock and the lock.
#[tokio::test]
async fn a_gift_that_finds_the_next_world_is_answered_by_its_rules() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    house.captain(kira, now).await;
    house.end_world(now).await;
    house.svc.settle_house_at(now).await.expect("the next one");

    let mut client = house.test_db.db.get().await.expect("db client");
    let asked = Asked {
        me: CaptainId(kira.id),
        under: None,
        until: Instant::now() + PATIENCE,
        clock: house.svc.clock(now),
    };
    let start = CaptainCommand::StartOutpost {
        at: outpost_ground(),
        salvage: Salvage(20),
    };
    let told = act::run(&mut client, asked, start).await;
    assert!(
        matches!(told, Err(CaptainError::Refused(CaptainRefusal::Outpost(_)))),
        "{told:?}"
    );
}

/// The midnight `days` after the day of `now`.
fn midnight(now: DateTime<Utc>, days: i64) -> DateTime<Utc> {
    (now.date_naive() + Duration::days(days))
        .and_time(NaiveTime::MIN)
        .and_utc()
}

/// Everything from `HOME` out to `away`, but for `but`.
fn disc(away: u8, but: Coord) -> impl Iterator<Item = Coord> {
    Coord::all().filter(move |at| at.distance(HOME) <= Distance(away) && *at != but)
}

/// What the dark did, with when.
async fn dark_deeds(house: &House, now: DateTime<Utc>) -> Vec<(DateTime<Utc>, Deed)> {
    let seen = house.house(now).await;
    let lines = seen.log.iter().rev();
    let dark = lines.filter(|line| matches!(line.deed, Deed::WentDim { .. } | Deed::Lost { .. }));
    dark.map(|line| {
        assert_eq!(line.captain, None, "nobody's");
        (line.at, line.deed.clone())
    })
    .collect()
}

/// A sector on its own out past every shelter, with something found in it:
/// all there is for the dark to come for.
fn lone_ground() -> Coord {
    let has_find = |at: &Coord| sky().sector(*at).site(SiteSlot::Main).is_some();
    Coord::all()
        .filter(|at| at.distance(HOME) == Distance(6) && has_find(at))
        .min()
        .expect("a sector with a site")
}

#[tokio::test]
async fn a_night_is_done_once_whoever_looks() {
    let house = house().await;
    house.light(disc(7, HOME), house.start).await;
    house.crowd(3, house.start).await;
    let before = house.house(house.start).await;
    let falls = midnight(house.start, 1);
    house.tick(falls - Duration::seconds(11)).await;
    assert_eq!(dark_deeds(&house, falls - Duration::seconds(1)).await, []);

    house.tick(falls).await;
    let expected = night::fall(&before.map, 3, falls.date_naive());
    let done: Vec<_> = expected.iter().map(|deed| (falls, deed.clone())).collect();
    assert_eq!(dark_deeds(&house, falls).await, done);
    let seen = house.house(falls).await;
    let dim = Coord::all().filter(|at| seen.map.chart.is_dim(*at)).count();
    assert_eq!(dim, 2, "one for two captains, rounded up");

    // Nothing more of it for the rest of the day.
    house.tick(falls + Duration::hours(23)).await;
    assert_eq!(dark_deeds(&house, falls).await, done);
}

/// Each night with its own day behind it. Whoever sent a ship out played that
/// day, and on none after it: that the ship comes in once the house is up
/// again is no play of theirs.
#[tokio::test]
async fn the_nights_of_an_outage_are_done_one_by_one_before_the_ships() {
    let house = house().await;
    let target = sector_with(2, |holds| holds == Encounter::Still);
    house.light(disc(7, target), house.start).await;
    house.crowd(4, house.start).await;
    send_out(&house, &house.kira, target).await;
    let mut map = house.house(house.start).await.map.clone();

    let mut expected = Vec::new();
    for (days, played) in [(1, 5), (2, 0), (3, 0), (4, 0)] {
        let falls = midnight(house.start, days);
        for deed in night::fall(&map, played, falls.date_naive()) {
            if let Deed::WentDim { sectors, .. } = &deed {
                sectors.iter().for_each(|at| map.chart.dim(*at));
            } else if let Deed::Lost { sectors, .. } = &deed {
                sectors.iter().for_each(|at| map.chart.take(*at));
            }
            expected.push((falls, deed));
        }
    }
    assert!(!expected.is_empty());
    let up_again = midnight(house.start, 4) + Duration::hours(9);
    house.tick(up_again).await;

    assert_eq!(dark_deeds(&house, up_again).await, expected);
    let seen = house.house(up_again).await;
    assert!(seen.map.chart.is_lit(target) && seen.out.is_empty());
    map.chart.light(target);
    assert_eq!(seen.map.chart, map.chart);
    let lost = Coord::all().filter(|at| matches!(seen.map.chart.survey(*at), Survey::Taken { .. }));
    assert_eq!(lost.count(), 3, "one for two captains, rounded up");

    // The ship came in today by itself, so tonight nothing goes dim.
    let tonight = midnight(house.start, 5);
    house.tick(tonight).await;
    assert_eq!(dark_deeds(&house, tonight).await, expected);
}

/// Until so many wait for the lock of the atlas.
async fn queued(house: &House, count: i64) {
    let client = house.test_db.db.get().await.expect("db client");
    let waiting = async || -> i64 {
        client
            .query_one(
                "SELECT count(*) FROM pg_locks
                 WHERE locktype = 'advisory' AND NOT granted
                   AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
                &[],
            )
            .await
            .expect("count")
            .get(0)
    };
    let seen = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while waiting().await < count {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    });
    seen.await.expect("they come to the lock");
}

/// Two replicas that both read that no night was done since the first day, one
/// on either side of a midnight. Whoever is second still does the one that
/// the first could not know of, before anything else is done that day.
#[tokio::test]
async fn a_midnight_between_two_replicas_is_not_skipped() {
    let house = house().await;
    house.light(disc(7, HOME), house.start).await;
    house.crowd(3, house.start).await;
    let falls = midnight(house.start, 2);
    let before = falls - Duration::seconds(1);

    let mut holder = house.test_db.db.get().await.expect("db client");
    let mut one = house.test_db.db.get().await.expect("db client");
    let mut other = house.test_db.db.get().await.expect("db client");
    let tx = holder.transaction().await.expect("tx");
    let world = AtlasWorld::lock_open(&tx).await.expect("lock");
    let world_id = world.expect("a world").id;
    // The lock is given in the order it was asked for.
    let (first, second, ()) = tokio::join!(
        settle(&mut one, None, house.svc.clock(before)),
        async {
            queued(&house, 1).await;
            settle(&mut other, None, house.svc.clock(falls)).await
        },
        async {
            queued(&house, 2).await;
            tx.commit().await.expect("let go");
        }
    );
    let days = |settled: Settled| -> Vec<_> {
        let nights = settled.nights.expect("done");
        nights.iter().map(|night| night.day).collect()
    };
    assert_eq!(days(first.expect("settle")), [before.date_naive()]);
    assert_eq!(days(second.expect("settle")), [falls.date_naive()]);

    // Whatever a replica believed, the last one done never moves back.
    let tx = holder.transaction().await.expect("tx");
    let (last, earlier) = (falls.date_naive(), before.date_naive());
    let back = AtlasWorldState::claim_nights_in_tx(&tx, world_id, last, earlier).await;
    assert!(!back.expect("claim"));
}

/// All the nights of an outage are one thing: the first goes with the second.
#[tokio::test]
async fn an_outage_is_caught_up_on_whole_or_not_at_all() {
    let house = house().await;
    let at = lone_ground();
    house.light([at], house.start).await;
    house.crowd(1, house.start).await;
    let (first, second) = (midnight(house.start, 1), midnight(house.start, 2));
    house
        .spoil(
            "ALTER TABLE atlas_sectors
             ADD CONSTRAINT no_loss CHECK (dark IS DISTINCT FROM 'taken')",
        )
        .await;
    let error = house.svc.settle_house_at(second).await;
    let error = format!("{:?}", error.expect_err("it cannot be"));
    assert!(error.contains("night"), "{error}");
    {
        let client = house.test_db.db.get().await.expect("db client");
        let world = AtlasWorld::find_open(&**client).await.expect("read");
        let world_id = world.expect("a world").id;
        let state = AtlasWorldState::find(&**client, world_id).await;
        assert_eq!(state.expect("state").night, house.start.date_naive());
        let sectors = AtlasSector::list(&**client, world_id).await.expect("read");
        let surveys: Vec<_> = sectors.iter().map(|sector| sector.survey).collect();
        assert_eq!(surveys, [AtlasSurvey::Lit { falls: 0 }]);
        let log = AtlasDeed::list(&**client, world_id).await.expect("read");
        let log = log.iter().map(|line| rows::parsed::<Deed>(&line.deed));
        let log: Vec<_> = log.map(|deed| deed.expect("a deed")).collect();
        assert_eq!(log, [Deed::WorldOpened]);
    }

    house
        .spoil("ALTER TABLE atlas_sectors DROP CONSTRAINT no_loss")
        .await;
    house.tick(second).await;
    let (past, sectors) = (HOME, Sectors::try_from(vec![at]).expect("one"));
    let dim = Deed::WentDim {
        past,
        sectors: sectors.clone(),
    };
    let lost = Deed::Lost { past, sectors };
    assert_eq!(
        dark_deeds(&house, second).await,
        [(first, dim), (second, lost)]
    );
}

/// Each night has the day before it and no more, also when it is done late.
/// A command does the nights that are due before it is play, so the play is
/// noted here without one.
#[tokio::test]
async fn play_after_midnight_is_not_of_the_nights_before() {
    let house = house().await;
    house.light(disc(7, HOME), house.start).await;
    let falls = midnight(house.start, 2);
    for user in [&house.kira, &house.ola] {
        house.captain(user, house.start).await;
        let mut client = house.test_db.db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        let world = AtlasWorld::lock_open(&tx).await.expect("lock");
        let (world_id, at) = (world.expect("a world").id, falls + Duration::seconds(15));
        let noted = AtlasCaptain::note_flown_in_tx(&tx, world_id, user.id, at).await;
        noted.expect("note");
        tx.commit().await.expect("commit");
    }
    let late = falls + Duration::seconds(20);
    house.tick(late).await;
    assert_eq!(dark_deeds(&house, late).await, []);

    let next = house.house(midnight(house.start, 3)).await;
    let dim = Coord::all().filter(|at| next.map.chart.is_dim(*at)).count();
    assert_eq!(dim, 1, "one for the two of them");
}

/// Whoever played the last day of the world before is of the house, and has
/// lit nothing in this one for the dark to answer.
#[tokio::test]
async fn the_first_night_of_a_world_goes_by_who_played_in_it() {
    let house = house().await;
    house.crowd(6, house.start).await;
    let opened = house.start + Duration::hours(1);
    house.finish_world(house.start, opened).await;
    house.tick(opened).await;
    house.light(disc(7, HOME), opened).await;
    let lease = house.helm(&house.kira, opened).await;
    let launch = HelmOrder::Launch { from: HOME };
    let told = house.order(&house.kira, lease, launch, opened).await;
    told.expect("launch");

    let seen = house.house(midnight(house.start, 1)).await;
    let dim = Coord::all().filter(|at| seen.map.chart.is_dim(*at)).count();
    assert_eq!((dim, seen.map.active), (1, 7));
}

/// An expedition of kira's to `at` that ends as `wanted`. Whether the
/// autopilot wins is down to its luck, so one that does is looked for.
async fn sent_to_win(
    house: &House,
    at: Coord,
    wanted: impl Fn(ExpeditionEnd) -> bool,
    now: DateTime<Utc>,
) -> DateTime<Utc> {
    let (kira, me) = (&house.kira, CaptainId(house.kira.id));
    let lease = house.helm(kira, now).await;
    let id = ExpeditionId(Uuid::now_v7());
    let order = HelmOrder::SendOut { id, target: at };
    let told = house.order(kira, lease, order, now).await;
    let Ok(Told::SentOut { lands_at }) = told else {
        panic!("expected it to leave, got {told:?}");
    };
    let map = &house.house(now).await.map.clone();
    let out = house.captain(kira, now).await.captain;
    let with = |luck| {
        let mut captain = out.clone();
        if let Whereabouts::Expedition(flown) = &mut captain.whereabouts {
            flown.luck = RollSeed(luck);
        }
        captain
    };
    let luck = (0..300).find(|luck| {
        let landed = expedition::land(&mut with(*luck), me, map, lands_at);
        wanted(landed.expect("it is due").0.end)
    });
    let lucky = with(luck.expect("it wins one of so many"));
    house.edit(kira, now, |captain| *captain = lucky).await;
    house.tick(lands_at).await;
    let landed = house.captain(kira, lands_at).await;
    let report = landed.reports.last().expect("a report");
    assert_eq!(report.flown.id, id);
    assert!(wanted(report.end), "{:?}", report.end);
    lands_at
}

#[tokio::test]
async fn an_expedition_holds_a_dim_sector_and_takes_a_lost_one_back() {
    let house = house().await;
    let kira = &house.kira;
    // Just past the shelter of home.
    let at = Coord::new(i32::from(HOME.x()) + 5, HOME.y().into()).expect("on the map");
    house.light([at], house.start).await;
    house.crowd(1, house.start).await;
    let ship = house.captain(kira, house.start).await.captain.ship;

    let day = midnight(house.start, 1) + Duration::hours(9);
    assert!(house.house(day).await.map.chart.is_dim(at));
    let is_held = |end| matches!(end, ExpeditionEnd::Held { .. });
    let held_at = sent_to_win(&house, at, is_held, day).await;
    let steady = |fell| Survey::Lit {
        light: Light::Steady,
        fell,
        one_found: false,
        two_found: false,
    };
    let seen = house.house(held_at).await;
    assert_eq!(seen.map.chart.survey(at), steady(None));

    // Nobody comes for it the next time.
    let day = midnight(house.start, 3) + Duration::hours(9);
    let survey = house.house(day).await.map.chart.survey(at);
    assert!(matches!(survey, Survey::Taken { .. }), "{survey:?}");
    house.edit(kira, day, |captain| captain.ship = ship).await;
    let is_back = |end| matches!(end, ExpeditionEnd::TookBack { .. });
    let back_at = sent_to_win(&house, at, is_back, day).await;
    let seen = house.house(back_at).await;
    assert_eq!(seen.map.chart.survey(at), steady(Falls::new(1)));
    let keeper = |how, at| Keeper {
        how,
        captain: Some(CaptainId(kira.id)),
        at,
    };
    assert_eq!(
        seen.keepers[&at],
        [keeper(Kept::Held, held_at), keeper(Kept::TookBack, back_at)]
    );
}

#[tokio::test]
async fn a_dim_sector_is_held_by_the_first_of_two_who_win_it() {
    let house = house().await;
    let (kira, ola, at) = (&house.kira, &house.ola, lone_ground());
    house.light([at], house.start).await;
    house.crowd(1, house.start).await;
    let now = midnight(house.start, 1) + Duration::hours(9);
    assert!(house.house(now).await.map.chart.is_dim(at));

    let mut helms = Vec::new();
    for user in [kira, ola] {
        let lease = house.helm(user, now).await;
        house.stand_at(user, at, now).await;
        let hold = house.order(user, lease, HelmOrder::Hold, now).await;
        assert!(matches!(hold, Ok(Told::Faced { .. })), "{hold:?}");
        helms.push(lease);
    }
    house.win(kira, helms[0], now).await.expect("win");
    house.win(ola, helms[1], now).await.expect("win");

    let is_held = |deed: &Deed| matches!(deed, Deed::Held { .. });
    assert_eq!(house.deeds(now, is_held).await, [Deed::Held { at }]);
    let seen = house.house(now).await;
    let held = Keeper {
        how: Kept::Held,
        captain: Some(CaptainId(kira.id)),
        at: now,
    };
    assert_eq!(seen.keepers[&at], [held]);
    assert_eq!(seen.captains[&CaptainId(kira.id)], "kira");
    assert!(seen.map.chart.is_lit(at) && !seen.map.chart.is_dim(at));

    // Whatever a rule believed, the row is held once.
    let mut client = house.test_db.db.get().await.expect("db client");
    let tx = client.transaction().await.expect("tx");
    let world = AtlasWorld::lock_open(&tx).await.expect("lock");
    let world = world.expect("a world").id;
    let again = AtlasSector::hold_in_tx(&tx, world, spot(at)).await;
    assert!(!again.expect("hold it"));
    let back = AtlasSector::take_back_in_tx(&tx, world, spot(at)).await;
    assert!(!back.expect("take it back"));
}

#[tokio::test]
async fn a_sector_lost_and_taken_back_keeps_its_find_and_its_name() {
    let house = house().await;
    let (kira, ola, at) = (&house.kira, &house.ola, lone_ground());
    {
        // Lit by its find alone: there is no row for the dark to move.
        let mut client = house.test_db.db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        let world = AtlasWorld::lock_open(&tx).await.expect("lock");
        let world_id = world.expect("a world").id;
        let params = AtlasFindParams {
            world_id,
            finder_id: ola.id,
            at: spot(at),
            slot: 0,
            found_at: house.start,
        };
        let claimed = AtlasFind::claim_in_tx(&tx, params).await;
        assert!(claimed.expect("claim"));
        let named =
            AtlasFind::name_by_user(&*tx, world_id, ola.id, spot(at), 0, "Cold Lantern").await;
        assert!(named.expect("name"));
        tx.commit().await.expect("commit");
    }
    house.crowd(1, house.start).await;
    let before = house.house(house.start).await;
    let lit = |light, fell| Survey::Lit {
        light,
        fell,
        one_found: false,
        two_found: false,
    };
    assert_eq!(before.map.chart.survey(at), lit(Light::Steady, None));
    let first = house.house(midnight(house.start, 1)).await;
    assert_eq!(first.map.chart.survey(at), lit(Light::Dim, None));

    let once = Falls::new(1);
    let now = midnight(house.start, 2);
    let lost = house.house(now).await;
    assert_eq!(
        lost.map.chart.survey(at),
        Survey::Taken {
            fell: once.expect("once"),
            one_found: false,
            two_found: false
        }
    );
    assert_eq!(lost.finds, before.finds);

    let lease = house.helm(kira, now).await;
    house.into_fight(kira, lease, at, Salvage(0), now).await;
    house.win(kira, lease, now).await.expect("win");
    let back = house.house(now).await;
    assert_eq!(back.map.chart.survey(at), lit(Light::Steady, once));
    assert_eq!(back.finds, before.finds);
    let took_back = Keeper {
        how: Kept::TookBack,
        captain: Some(CaptainId(kira.id)),
        at: now,
    };
    assert_eq!(back.keepers[&at], [took_back]);
    let is_lit = |deed: &Deed| matches!(deed, Deed::Lit { .. } | Deed::Found { .. });
    assert_eq!(house.deeds(now, is_lit).await, []);
}

#[tokio::test]
async fn the_dark_moves_nothing_in_a_finished_world() {
    let house = house().await;
    house.light(disc(7, HOME), house.start).await;
    house.crowd(4, house.start).await;
    let first = midnight(house.start, 1);
    house.tick(first).await;
    let done = dark_deeds(&house, first).await;
    let next_at = first + Duration::days(3);
    house.finish_world(first, next_at).await;
    let over = house.house(first).await;

    let last = next_at - Duration::seconds(11);
    house.tick(last).await;
    let seen = house.house(last).await;
    assert_eq!(dark_deeds(&house, last).await, done);
    assert_eq!(seen.map.chart, over.map.chart);

    // And the next one starts with no night behind it.
    house.tick(next_at).await;
    assert_eq!(dark_deeds(&house, next_at).await, []);
}

/// A night falls on the map as it was at midnight, so nobody comes in ahead
/// of one that is still to be done.
#[tokio::test]
async fn a_night_that_fails_is_done_later_as_if_it_had_not() {
    let house = house().await;
    let (at, target) = (lone_ground(), a_nest());
    house.light([at], house.start).await;
    house.crowd(1, house.start).await;
    let (_, lands_at) = send_out(&house, &house.kira, target).await;
    let falls = midnight(house.start, 1).max(lands_at);
    house
        .spoil("ALTER TABLE atlas_sectors ADD CONSTRAINT no_dark CHECK (dark IS NULL)")
        .await;
    for _ in 0..2 {
        let error = house.svc.settle_house_at(falls).await;
        let error = format!("{:?}", error.expect_err("it cannot be"));
        assert!(error.contains("night"), "{error}");
    }
    house
        .spoil("ALTER TABLE atlas_sectors DROP CONSTRAINT no_dark")
        .await;
    house.tick(falls).await;
    let expected = Deed::WentDim {
        past: HOME,
        sectors: vec![at].try_into().expect("one"),
    };
    let falls_at = midnight(house.start, 1);
    assert_eq!(dark_deeds(&house, falls).await, [(falls_at, expected)]);
    assert!(house.house(falls).await.out.is_empty());
}
