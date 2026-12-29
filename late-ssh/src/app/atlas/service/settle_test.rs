//! What the clock does, whoever is watching: each thing once, however many
//! replicas look, and the fights a house wins together.

use chrono::{DateTime, Duration, Utc};
use late_core::models::atlas::{
    AtlasCaptain, AtlasSiege, AtlasSiegeParams, AtlasWorld, AtlasWorldState,
};
use late_core::models::user::User;
use tokio::time::Instant;
use uuid::Uuid;

use super::act::{self, Asked};
use super::command::{CaptainCommand, CaptainDone, CaptainError, CaptainRefusal};
use super::fixture::{House, a_nest, ended, house, post_cost, sector_with};
use super::lease::LeaseId;
use super::queue::PATIENCE;
use super::rows;
use crate::app::atlas::base::model::OutpostState;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::{Fuel, RollSeed, Salvage};
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::house::model::{Deed, OldSignal, Voice, WorldPhase};
use crate::app::atlas::house::siege;
use crate::app::atlas::records::spot;
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::unit::{CaptainId, ExpeditionId, SiegeId, Wins};
use crate::app::atlas::voyage::model::{Encounter, Facing, HelmOrder, HelmRefusal, Told};
use crate::app::atlas::world::{Coord, HOME};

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
            CaptainDone::Helm(told) => Ok(told),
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

#[tokio::test]
async fn the_heart_falls_to_two_captains_and_the_next_world_opens_once() {
    let house = house().await;
    let (kira, ola, now) = (&house.kira, &house.ola, house.start);
    let source = sector_with(1, |holds| holds == Encounter::OldSignal);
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
