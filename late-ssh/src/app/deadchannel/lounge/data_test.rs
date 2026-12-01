use late_core::models::deadchannel_spawn::{Spawn, SpawnHit, SpawnKind, SpawnOutcome};
use uuid::Uuid;

use super::slain_line;
use crate::app::deadchannel::lounge::state::{hits_needed, lifetime_secs};

fn slain(kind: SpawnKind, hitters: &[&str]) -> Spawn {
    Spawn {
        id: Uuid::now_v7(),
        kind,
        hits_needed: hits_needed(kind),
        hits: hitters
            .iter()
            .map(|name| SpawnHit {
                user_id: Uuid::now_v7(),
                username: name.to_string(),
                at_ms: 0,
            })
            .collect(),
        spawned_at_ms: 1_000,
        expires_at_ms: 1_000 + lifetime_secs(kind) * 1_000,
        ended_at_ms: Some(2_000),
        outcome: Some(SpawnOutcome::Slain),
    }
}

/// The hitters did it themselves, so the wire names them without
/// ringing them.
#[test]
fn a_spawn_put_down_names_the_hitters_without_mentioning_them() {
    assert_eq!(
        slain_line(&slain(SpawnKind::Howler, &["tom", "dax", "mira"])),
        "tom, dax and mira put down a howler in the lounge. a crystal each."
    );
    assert_eq!(
        slain_line(&slain(SpawnKind::Flicker, &["tom"])),
        "tom put down a flicker in the lounge."
    );
}
