//! Every command against a real database: what it does when a rule lets it,
//! and that a refusal, or somebody else's captain, changes nothing.

use chrono::Duration;
use late_core::models::atlas::ATLAS_CHANGED_CHANNEL;
use late_core::models::user::User;
use tokio::time::Instant;

use super::command::{CaptainCommand, CaptainDone, CaptainError, CaptainRefusal};
use super::fixture::{a_nest, a_station, ended, fight, house, post_cost, sector_with, sky, voyage};
use super::lease::Checkpoint;
use super::queue::PATIENCE;
use crate::app::atlas::base::model::{DockOrder, DockRefusal, OutpostRefusal, OutpostState};
use crate::app::atlas::expedition::{BadGround, Fuel, Salvage};
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::house::model::{Deed, WorldPhase};
use crate::app::atlas::name::SiteName;
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::unit::{CaptainId, ExpeditionId, HullPoints};
use crate::app::atlas::voyage::model::{
    Encounter, ExpeditionEnd, HelmOrder, HelmRefusal, Situation, Told, VoyageEnd,
};
use crate::app::atlas::voyage::rumour;
use crate::app::atlas::world::{Coord, HOME, SiteSlot};
use uuid::Uuid;

fn id(user: &User) -> CaptainId {
    CaptainId(user.id)
}

#[tokio::test]
async fn a_trip_lights_a_sector_names_it_and_banks_what_it_found() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let lease = house.helm(kira, now).await;
    // Home's own neighbours are still; this one has something to name.
    let at = HOME
        .neighbours()
        .find(|at| sky().sector(*at).site(SiteSlot::Main).is_some())
        .expect("a site beside home");
    let before = house.captain(kira, now).await.captain;

    let told = house
        .order(kira, lease, HelmOrder::Launch { from: HOME }, now)
        .await;
    assert_eq!(told, Ok(Told::Launched));
    let told = house
        .order(kira, lease, HelmOrder::Jump { to: at }, now)
        .await;
    assert_eq!(
        told,
        Ok(Told::Arrived {
            met: Some(Encounter::Still)
        })
    );
    let out = house.captain(kira, now).await.captain;
    assert_eq!(voyage(&out).at, at);
    let aboard = voyage(&out).cargo.salvage;

    let name = |typed: &str| CaptainCommand::Name {
        at,
        slot: SiteSlot::Main,
        name: SiteName::parse(typed).expect("a name"),
    };
    let ola = &house.ola;
    assert_eq!(
        house.ask_under(ola, None, name("Mine Now"), now).await,
        Err(CaptainRefusal::NotTheFinder)
    );
    // No helm is needed to name a thing.
    house
        .ask_under(kira, None, name("Old Lantern"), now)
        .await
        .expect("the finder names it");
    assert_eq!(
        house.ask_under(kira, None, name("Changed"), now).await,
        Err(CaptainRefusal::AlreadyNamed)
    );

    house
        .order(kira, lease, HelmOrder::Jump { to: HOME }, now)
        .await
        .expect("home again");
    let told = house.order(kira, lease, HelmOrder::Dock, now).await;
    assert!(matches!(
        told,
        Ok(Told::Ended(VoyageEnd::Docked { at: HOME, .. }))
    ));
    let after = house.captain(kira, now).await.captain;
    assert_eq!(after.whereabouts, Whereabouts::Docked { at: HOME });
    assert_eq!(after.bank, Salvage(before.bank.0 + aboard.0));

    let seen = house.house(now).await;
    assert!(seen.map.chart.is_lit(at));
    assert!(seen.out.is_empty());
    let find = &seen.finds[&at][0];
    assert_eq!(
        find.finder.as_ref().map(|finder| finder.user_id),
        Some(kira.id)
    );
    assert_eq!(
        find.name.as_ref().map(SiteName::as_str),
        Some("Old Lantern")
    );
    assert_eq!(seen.captains[&id(kira)], "kira");
    let deeds: Vec<_> = seen
        .log
        .iter()
        .rev()
        .map(|line| (line.captain, line.deed.clone()))
        .collect();
    assert_eq!(
        deeds,
        [
            (None, Deed::WorldOpened),
            (Some(id(kira)), Deed::Lit { at }),
            (
                Some(id(kira)),
                Deed::Found {
                    at,
                    slot: SiteSlot::Main
                }
            ),
            (
                Some(id(kira)),
                Deed::Named {
                    at,
                    slot: SiteSlot::Main
                }
            ),
        ]
    );
}

#[tokio::test]
async fn every_rule_that_says_no_is_told_apart_and_changes_nothing() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let lease = house.helm(kira, now).await;
    let before = house.captain(kira, now).await.captain;
    let far = Coord::new(60, 4).expect("on the map");

    let asked = [
        (
            CaptainCommand::Helm(HelmOrder::Jump { to: far }),
            CaptainRefusal::Helm(HelmRefusal::NotOut),
        ),
        (
            CaptainCommand::PassFuel {
                to: id(&house.ola),
                fuel: Fuel(1),
            },
            CaptainRefusal::Helm(HelmRefusal::NobodyAdrift),
        ),
        (
            CaptainCommand::Dock(DockOrder::Repair),
            CaptainRefusal::Dock(DockRefusal::NothingToDo),
        ),
        (
            CaptainCommand::StartOutpost {
                at: far,
                salvage: Salvage(1),
            },
            CaptainRefusal::Outpost(OutpostRefusal::BadGround(BadGround::Dark)),
        ),
        (
            CaptainCommand::GiveOutpost {
                at: far,
                salvage: Salvage(1),
            },
            CaptainRefusal::Outpost(OutpostRefusal::NoOutpost),
        ),
        (
            CaptainCommand::Name {
                at: far,
                slot: SiteSlot::Main,
                name: SiteName::parse("Nowhere").expect("a name"),
            },
            CaptainRefusal::NotFound,
        ),
        (
            CaptainCommand::ReadReport {
                id: ExpeditionId(Uuid::now_v7()),
            },
            CaptainRefusal::NoReport,
        ),
    ];
    for (command, refusal) in asked {
        assert_eq!(
            house.ask(kira, lease, command.clone(), now).await,
            Err(refusal),
            "{command:?}"
        );
    }
    let moves = [
        CaptainCommand::Helm(HelmOrder::Launch { from: HOME }),
        CaptainCommand::PassFuel {
            to: id(&house.ola),
            fuel: Fuel(1),
        },
        CaptainCommand::Dock(DockOrder::Refuel),
    ];
    for command in moves {
        assert_eq!(
            house.ask_under(kira, None, command.clone(), now).await,
            Err(CaptainRefusal::NotAtTheHelm),
            "{command:?}"
        );
    }
    assert_eq!(house.captain(kira, now).await.captain, before);
    assert_eq!(
        house.house(now).await.log.len(),
        1,
        "only that a world opened"
    );
}

#[tokio::test]
async fn nobody_moves_a_ship_that_is_not_theirs() {
    let house = house().await;
    let (kira, ola, now) = (&house.kira, &house.ola, house.start);
    let hers = house.helm(kira, now).await;
    house.helm(ola, now).await;
    house
        .into_fight(kira, hers, a_nest(), Salvage(0), now)
        .await;
    let before = house.captain(kira, now).await;

    // Somebody else, with the very lease of her helm.
    assert_eq!(
        house
            .order(ola, hers, HelmOrder::Launch { from: HOME }, now)
            .await,
        Err(CaptainRefusal::NotAtTheHelm)
    );
    let won = ended(&before.captain, FightEnd::Won);
    assert_eq!(
        house.ask(ola, hers, won, now).await,
        Err(CaptainRefusal::NotAtTheHelm)
    );
    let stored = house
        .svc
        .checkpoint_at(ola.id, house.under(hers), fight(&before.captain), now)
        .await;
    assert_eq!(stored.expect("checkpoint"), Checkpoint::HelmLost);
    house
        .svc
        .leave_helm_at(ola.id, house.under(hers), None)
        .await
        .expect("leave");
    assert_eq!(house.captain(kira, now).await, before);
}

#[tokio::test]
async fn two_orders_at_once_are_one_after_the_other() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let lease = house.helm(kira, now).await;
    let launch = HelmOrder::Launch { from: HOME };
    let (one, two) = tokio::join!(
        house.order(kira, lease, launch, now),
        house.order(kira, lease, launch, now)
    );
    let refused: Vec<_> = [one, two].into_iter().filter_map(Result::err).collect();
    assert_eq!(refused, [CaptainRefusal::Helm(HelmRefusal::NotDocked)]);
}

#[tokio::test]
async fn work_at_a_dock_is_paid_from_the_bank() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let lease = house.helm(kira, now).await;
    house
        .edit(kira, now, |captain| {
            captain.bank = Salvage(500);
            captain.ship.hull = HullPoints(3);
        })
        .await;
    let before = house.captain(kira, now).await.captain;
    for order in [DockOrder::Repair, DockOrder::UpgradeReactor] {
        assert_eq!(
            house
                .ask(kira, lease, CaptainCommand::Dock(order), now)
                .await,
            Ok(CaptainDone::Dock(order))
        );
    }
    let after = house.captain(kira, now).await.captain;
    assert_eq!(after.ship.hull, before.ship.design.spec().hull);
    assert_eq!(after.ship.reactor.get(), before.ship.reactor.get() + 1);
    assert!(after.bank < before.bank);
    assert!(after.today.free_repair_used);
}

/// The player had no answer to the first one and asked again.
#[tokio::test]
async fn an_order_that_comes_after_a_later_one_does_nothing() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let lease = house.helm(kira, now).await;
    house
        .edit(kira, now, |captain| captain.bank = Salvage(500))
        .await;
    let upgrade = CaptainCommand::Dock(DockOrder::UpgradeReactor);
    let (first, again) = (house.under(lease), house.under(lease));
    let done = house.ask_under(kira, Some(again), upgrade.clone(), now);
    done.await.expect("the second try");
    let paid_once = house.captain(kira, now).await.captain;

    let until = Instant::now() + PATIENCE;
    let late = house
        .svc
        .command_at(kira.id, Some(first), upgrade, until, now)
        .await;
    assert!(matches!(late, Err(CaptainError::Failed(_))), "{late:?}");
    assert_eq!(house.captain(kira, now).await.captain, paid_once);
}

/// One that hung and wakes just before the one the player sent in its place
/// is ahead of it in line, so it goes by the clock as well: a thing asked for
/// once is bought once. The end of a fight counts however late it comes.
#[tokio::test]
async fn an_order_nobody_waits_for_any_more_is_not_done() {
    let house = house().await;
    let (kira, ola, now) = (&house.kira, &house.ola, house.start);
    let (at, station) = a_station();
    let item = station.spec().keeps[0].item;
    house.light([at], now).await;
    let hers = house.helm(kira, now).await;
    house.stand_at(kira, at, now).await;
    house
        .edit(kira, now, |captain| captain.bank = Salvage(500))
        .await;
    let before = house.captain(kira, now).await.captain;
    let late = async |user_id, lease, command| {
        let under = Some(house.under(lease));
        house
            .svc
            .command_at(user_id, under, command, Instant::now(), now)
            .await
    };
    let buy = HelmOrder::Buy { item };
    for command in [
        CaptainCommand::Helm(buy),
        CaptainCommand::Dock(DockOrder::Refuel),
        CaptainCommand::PassFuel {
            to: id(ola),
            fuel: Fuel(1),
        },
    ] {
        let told = late(kira.id, hers, command).await;
        assert!(matches!(told, Err(CaptainError::Failed(_))), "{told:?}");
    }
    assert_eq!(house.captain(kira, now).await.captain, before);
    house.order(kira, hers, buy, now).await.expect("bought");
    let after = house.captain(kira, now).await.captain;
    assert_eq!(voyage(&after).cargo.items, [item]);

    let theirs = house.helm(ola, now).await;
    let captain = house
        .into_fight(ola, theirs, a_nest(), Salvage(0), now)
        .await;
    let won = late(ola.id, theirs, ended(&captain, FightEnd::Won)).await;
    assert!(won.is_ok(), "{won:?}");
}

/// Salvage for an outpost needs no helm, and so has no place in line: it
/// goes by the clock.
#[tokio::test]
async fn salvage_nobody_waits_for_any_more_is_not_paid() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let at = Coord::new(HOME.x().into(), i32::from(HOME.y()) + 6).expect("on the map");
    house.light([at], now).await;
    house
        .edit(kira, now, |captain| captain.bank = Salvage(100))
        .await;
    house.stand_at(kira, at, now).await;
    let salvage = Salvage(10);
    let start = CaptainCommand::StartOutpost { at, salvage };
    let give = CaptainCommand::GiveOutpost { at, salvage };
    let late = async |command| {
        let told = house
            .svc
            .command_at(kira.id, None, command, Instant::now(), now)
            .await;
        assert!(matches!(told, Err(CaptainError::Failed(_))), "{told:?}");
    };
    late(start.clone()).await;
    house.ask_under(kira, None, start, now).await.expect("paid");
    late(give).await;
    assert_eq!(house.captain(kira, now).await.captain.bank, Salvage(90));
}

#[tokio::test]
async fn an_outpost_is_everybodys_and_names_whoever_paid() {
    let house = house().await;
    let (kira, ola, now) = (&house.kira, &house.ola, house.start);
    let at = Coord::new(HOME.x().into(), i32::from(HOME.y()) + 6).expect("on the map");
    let cost = post_cost(&house.house(now).await.map, at);
    house.light([at], now).await;
    for user in [kira, ola] {
        house.edit(user, now, |captain| captain.bank = cost).await;
    }
    let start = CaptainCommand::StartOutpost {
        at,
        salvage: Salvage(40),
    };
    house.stand_at(kira, at, now).await;
    house
        .ask_under(kira, None, start, now)
        .await
        .expect("kira starts it");
    let rising = house.house(now).await;
    assert_eq!(
        rising.map.outposts[0].state,
        OutpostState::Rising { paid: Salvage(40) }
    );
    let give = CaptainCommand::GiveOutpost { at, salvage: cost };
    let done = house.ask_under(ola, None, give, now).await;
    let rest = Salvage(cost.0 - 40);
    assert!(
        matches!(done, Ok(CaptainDone::OutpostPaid { taken, .. }) if taken == rest),
        "{done:?}"
    );

    let seen = house.house(now).await;
    assert!(matches!(
        seen.map.outposts[0].state,
        OutpostState::Standing { .. }
    ));
    let plate: Vec<_> = seen.plates[&at]
        .iter()
        .map(|giver| (giver.player.username.as_str(), giver.salvage))
        .collect();
    // Whoever gave most is first on the plate.
    let mut gave = [("ola", rest), ("kira", Salvage(40))];
    gave.sort_by_key(|(_, salvage)| std::cmp::Reverse(salvage.0));
    assert_eq!(plate, gave);
    assert_eq!(house.captain(ola, now).await.captain.bank, Salvage(40));

    // A base for everybody now, and a level to go.
    let more = CaptainCommand::GiveOutpost {
        at,
        salvage: Salvage(10),
    };
    house
        .ask_under(ola, None, more, now)
        .await
        .expect("towards the next level");
    assert!(matches!(
        house.house(now).await.map.outposts[0].state,
        OutpostState::Standing {
            toward_next: Salvage(10),
            ..
        }
    ));
}

#[tokio::test]
async fn a_wreck_is_recovered_once_half_of_it_for_whoever_lost_it() {
    let house = house().await;
    let (kira, ola, now, nest) = (&house.kira, &house.ola, house.start, a_nest());
    let hers = house.helm(kira, now).await;
    let captain = house.into_fight(kira, hers, nest, Salvage(20), now).await;
    let bank = captain.bank;
    let lost = house
        .ask(kira, hers, ended(&captain, FightEnd::HullLost), now)
        .await;
    assert!(matches!(
        lost,
        Ok(CaptainDone::Helm {
            told: Told::Fought {
                ended: Some(VoyageEnd::Wrecked { .. }),
                ..
            },
            ..
        })
    ));
    let wrecked = house.captain(kira, now).await.captain;
    assert_eq!(wrecked.whereabouts, Whereabouts::Docked { at: HOME });
    assert_eq!((wrecked.ship.hull, wrecked.bank), (HullPoints(10), bank));
    let seen = house.house(now).await;
    let [wreck] = seen.map.wrecks.as_slice() else {
        panic!("expected one wreck, got {:?}", seen.map.wrecks);
    };
    assert_eq!(
        (wreck.owner, wreck.wreck.at, wreck.wreck.cargo.salvage),
        (Some(id(kira)), nest, Salvage(20))
    );

    // The nest that did it is still there, and ola beats it.
    let theirs = house.helm(ola, now).await;
    let captain = house.into_fight(ola, theirs, nest, Salvage(0), now).await;
    house
        .ask(ola, theirs, ended(&captain, FightEnd::Won), now)
        .await
        .expect("ola wins");
    assert!(house.house(now).await.map.wrecks.is_empty());
    assert_eq!(
        house.captain(kira, now).await.captain.bank,
        Salvage(bank.0 + 10)
    );
    assert!(voyage(&house.captain(ola, now).await.captain).cargo.salvage >= Salvage(10));
}

#[tokio::test]
async fn fuel_passed_on_sets_a_ship_adrift_going_again() {
    let house = house().await;
    let (kira, ola, now) = (&house.kira, &house.ola, house.start);
    let (hers, theirs) = (house.helm(kira, now).await, house.helm(ola, now).await);
    let at = HOME.neighbours().next().expect("a neighbour");
    house.light_in_peace(at, now).await;
    house
        .edit(kira, now, |captain| captain.ship.tank = Fuel(1))
        .await;
    for (user, lease) in [(kira, hers), (ola, theirs)] {
        for order in [HelmOrder::Launch { from: HOME }, HelmOrder::Jump { to: at }] {
            house
                .order(user, lease, order, now)
                .await
                .expect("out they go");
        }
    }
    let adrift = house.house(now).await;
    assert_eq!(adrift.map.adrift.len(), 1);
    assert_eq!(adrift.map.adrift[0].captain, id(kira));

    let pass = CaptainCommand::PassFuel {
        to: id(kira),
        fuel: Fuel(1),
    };
    let tank = house.captain(ola, now).await.captain.ship.tank;
    let done = house.ask(ola, theirs, pass.clone(), now).await;
    assert_eq!(
        done,
        Ok(CaptainDone::Helm {
            told: Told::FuelPassed { fuel: Fuel(1) },
            heard: vec![],
        })
    );
    assert_eq!(
        house.ask(ola, theirs, pass, now).await,
        Err(CaptainRefusal::Helm(HelmRefusal::NobodyAdrift))
    );
    let going = house.captain(kira, now).await.captain;
    assert_eq!(
        (voyage(&going).at, &voyage(&going).now, going.ship.tank),
        (at, &Situation::Clear, Fuel(1))
    );
    assert_eq!(
        house.captain(ola, now).await.captain.ship.tank,
        Fuel(tank.0 - 1)
    );
    assert!(house.house(now).await.map.adrift.is_empty());
}

/// Who has been to a station and what they heard there is stored with the
/// captain, and what they buy is paid for and in the hold. The house is told
/// of none of it.
#[tokio::test]
async fn a_captain_who_comes_to_a_station_hears_of_another_and_can_buy() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let (at, station) = a_station();
    let kept = station.spec().keeps[0];
    house.light_in_peace(at, now).await;
    let lease = house.helm(kira, now).await;
    house.beside(kira, lease, at, Salvage(0), now).await;
    let buy = HelmOrder::Buy { item: kept.item };
    assert_eq!(
        house.order(kira, lease, buy, now).await,
        Err(CaptainRefusal::Helm(HelmRefusal::NoStation))
    );
    let bank = Salvage(kept.price.0 + 5);
    house.edit(kira, now, |captain| captain.bank = bank).await;
    let log = house.house(now).await.log.clone();

    let jump = CaptainCommand::Helm(HelmOrder::Jump { to: at });
    let done = house.ask(kira, lease, jump, now).await;
    let Ok(CaptainDone::Helm { told, heard }) = done else {
        panic!("expected her there, got {done:?}");
    };
    assert_eq!(told, Told::Arrived { met: None });
    let there = house.captain(kira, now).await.captain;
    assert_eq!(there.been, [station]);
    let seen = house.house(now).await;
    assert_eq!(heard.len(), 1);
    assert_eq!(rumour::rings(&seen.map, &there), heard);

    let price = kept.price;
    assert_eq!(
        house.order(kira, lease, buy, now).await,
        Ok(Told::Bought {
            item: kept.item,
            price
        })
    );
    let after = house.captain(kira, now).await.captain;
    assert_eq!(after.bank, Salvage(5));
    assert_eq!(voyage(&after).cargo.items, [kept.item]);
    assert_eq!(
        house.order(kira, lease, buy, now).await,
        Err(CaptainRefusal::Helm(HelmRefusal::NotEnoughSalvage {
            cost: price,
            have: Salvage(5)
        }))
    );
    assert_eq!(house.house(now).await.log, log);
}

#[tokio::test]
async fn a_report_is_read_once_and_only_by_its_captain() {
    let house = house().await;
    let (kira, ola) = (&house.kira, &house.ola);
    let lease = house.helm(kira, house.start).await;
    let target = sector_with(2, |holds| holds == Encounter::Still);
    let expedition = ExpeditionId(Uuid::now_v7());
    let told = house
        .order(
            kira,
            lease,
            HelmOrder::SendOut {
                id: expedition,
                target,
            },
            house.start,
        )
        .await;
    let Ok(Told::SentOut { lands_at }) = told else {
        panic!("expected it to leave, got {told:?}");
    };
    let state = house.captain(kira, lands_at).await;
    let [report] = state.reports.as_slice() else {
        panic!("expected one report, got {:?}", state.reports);
    };
    assert_eq!(
        (report.flown.id, report.end),
        (expedition, ExpeditionEnd::Still)
    );

    let read = CaptainCommand::ReadReport { id: expedition };
    assert_eq!(
        house.ask_under(ola, None, read.clone(), lands_at).await,
        Err(CaptainRefusal::NoReport)
    );
    assert_eq!(
        house.ask_under(kira, None, read.clone(), lands_at).await,
        Ok(CaptainDone::ReportRead(Box::new(report.clone())))
    );
    assert_eq!(
        house.ask_under(kira, None, read, lands_at).await,
        Err(CaptainRefusal::NoReport)
    );
    assert!(house.captain(kira, lands_at).await.reports.is_empty());
    assert_eq!(house.house(lands_at).await.map.phase, WorldPhase::Open);
}

/// A captain at a dock is on nobody's map, so nothing they do there makes
/// the whole house read it again; leaving does.
#[tokio::test]
async fn the_house_hears_of_a_ship_that_leaves_and_not_of_one_at_a_dock() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let lease = house.helm(kira, now).await;
    let yard = HOME.neighbours().next().expect("a neighbour");
    let config = house.test_db.db.config();
    let (listener, mut connection) = tokio_postgres::Config::new()
        .host(&config.host)
        .port(config.port)
        .user(&config.user)
        .password(&config.password)
        .dbname(&config.dbname)
        .connect(tokio_postgres::NoTls)
        .await
        .expect("a listener");
    let (heard_tx, mut heard) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(Ok(message)) = std::future::poll_fn(|cx| connection.poll_message(cx)).await {
            if let tokio_postgres::AsyncMessage::Notification(notice) = message {
                let _ = heard_tx.send(notice.channel().to_owned());
            }
        }
    });
    let listen = format!("LISTEN {ATLAS_CHANGED_CHANNEL}");
    listener.batch_execute(&listen).await.expect("listen");

    // Notices come in the order of the commits: the first one heard is of
    // the last thing done.
    house
        .edit(kira, now, |captain| {
            captain.whereabouts = Whereabouts::Docked { at: yard };
        })
        .await;
    listener
        .batch_execute("LISTEN atlas_mark")
        .await
        .expect("listen");
    listener
        .execute("SELECT pg_notify('atlas_mark', '')", &[])
        .await
        .expect("a mark");
    assert_eq!(heard.recv().await.as_deref(), Some("atlas_mark"));

    house
        .edit(kira, now, |captain| {
            captain.whereabouts = Whereabouts::Docked { at: HOME };
        })
        .await;
    let launch = HelmOrder::Launch { from: HOME };
    house.order(kira, lease, launch, now).await.expect("launch");
    assert_eq!(heard.recv().await.as_deref(), Some(ATLAS_CHANGED_CHANNEL));
}

/// Ships are still brought home once a world is over, and that is no play:
/// neither the night of the next one nor the size of the house goes by it.
#[tokio::test]
async fn an_order_in_a_finished_world_is_not_play() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let lease = house.helm(kira, now).await;
    let near = HOME.neighbours().next().expect("a neighbour");
    house.stand_at(kira, near, now).await;
    house.finish_world(now, now + Duration::days(3)).await;
    let told = house.order(kira, lease, HelmOrder::HandOver, now).await;
    assert!(matches!(told, Ok(Told::HandedOver { .. })), "{told:?}");
    assert_eq!(house.house(now).await.map.active, 0);
}

/// An order to the ship is play, and so is salvage for an outpost. A look
/// around and work at a dock are not.
#[tokio::test]
async fn who_counts_as_active_has_played() {
    let house = house().await;
    let (kira, ola, now) = (&house.kira, &house.ola, house.start);
    let lease = house.helm(kira, now).await;
    house.captain(ola, now).await;
    house
        .edit(kira, now, |captain| captain.ship.hull = HullPoints(3))
        .await;
    let repair = CaptainCommand::Dock(DockOrder::Repair);
    house.ask(kira, lease, repair, now).await.expect("repaired");
    assert_eq!(house.house(now).await.map.active, 0);

    let launch = HelmOrder::Launch { from: HOME };
    house.order(kira, lease, launch, now).await.expect("launch");
    assert_eq!(house.house(now).await.map.active, 1, "kira launched");
    let at = Coord::new(HOME.x().into(), i32::from(HOME.y()) + 6).expect("on the map");
    house.build(ola, at, now).await;
    assert_eq!(
        house.house(now).await.map.active,
        2,
        "ola gave to an outpost"
    );

    // An order that lights nothing keeps kira among them.
    let later = now + Duration::days(5);
    let quiet = HOME.neighbours().next().expect("a neighbour");
    house.light([quiet], later).await;
    let jump = HelmOrder::Jump { to: quiet };
    house.order(kira, lease, jump, later).await.expect("jump");
    let week_on = now + Duration::days(8);
    assert_eq!(house.house(week_on).await.map.active, 1, "ola is gone");
}
