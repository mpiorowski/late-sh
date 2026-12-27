//! Who is shown what of one shared map.

use late_core::models::user::User;

use super::expedition::Reach;
use super::state::FindName;
use super::svc::{AtlasCommand, Split};
use super::svc_test::{House, house_with, sector};
use super::view::{Sight, sector_cards};
use super::world::{Coord, Danger, SiteSlot};

/// Launch with everything but the last point in the tank.
async fn send(house: &House, who: &User, target: Coord, points: u8, hours: i64) {
    let command = AtlasCommand::Launch {
        target,
        split: Split {
            fuel: points - 1,
            scanner: 0,
            hold: 1,
        },
    };
    house
        .act(who, command, house.hour(hours))
        .await
        .expect("launch");
}

/// The snapshot is the same for both. The near player gets nothing of what
/// is past the wall, not a find, a building site or a captain; the deep one
/// gets all of it.
#[tokio::test]
async fn only_deep_reach_is_shown_what_is_past_the_wall() {
    let house = house_with(&["ola"]).await;
    let (kira, ola) = (&house.kira, &house.ola);
    let near = sector(2, Danger::Quiet);
    let deep = sector(15, Danger::Quiet);
    // The whole way to a full ship, and an outpost started.
    house.fund(ola, 421).await;
    for _ in 0..10 {
        house
            .act(ola, AtlasCommand::Upgrade, house.start)
            .await
            .expect("upgrade");
    }
    send(&house, ola, deep, 16, 0).await;
    send(&house, kira, near, 6, 0).await;
    house.map(house.hour(72)).await;
    let gift = super::svc::Gift::new(super::expedition::Salvage(1)).expect("some salvage");
    house
        .act(
            ola,
            AtlasCommand::StartOutpost { at: deep, gift },
            house.hour(72),
        )
        .await
        .expect("start an outpost");
    send(&house, ola, deep, 16, 72).await;
    let map = house.map(house.hour(73)).await;

    let seen = Sight::of(&map, kira.id, Reach::Near);
    assert_eq!(seen.finds.keys().collect::<Vec<_>>(), [&near]);
    assert!(seen.rising.is_empty());
    assert!(seen.others.is_empty());
    assert!(sector_cards(&map, kira.id, Reach::Near, deep).is_empty());

    let seen = Sight::of(&map, kira.id, Reach::Deep);
    assert_eq!(seen.finds.len(), 2);
    assert_eq!(seen.rising[0].at, deep);
    assert_eq!(seen.others[0].captain.as_deref(), Some("ola"));

    // A find with no name is its finder's to name and nobody else's.
    let name = |player| {
        sector_cards(&map, player, Reach::Deep, deep)[0]
            .name
            .clone()
    };
    assert_eq!(name(ola.id), FindName::Yours(SiteSlot::Main));
    assert_eq!(name(kira.id), FindName::Unnamed);
    // Nor is their own ship one of the others.
    assert!(Sight::of(&map, ola.id, Reach::Deep).others.is_empty());
}
