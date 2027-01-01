use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use super::model::{Deed, OldSignal, Voice};
use super::signal::{Stand, beaten, falls_to_next, settle, stands, untouched};
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::unit::{CaptainId, Wins};
use crate::app::atlas::voyage::model::Facing;

/// Two wins a voice and three for the heart.
const ACTIVE: u32 = 12;

fn captain(n: u128) -> CaptainId {
    CaptainId(Uuid::from_u128(n))
}

fn day(n: i64) -> DateTime<Utc> {
    DateTime::<Utc>::UNIX_EPOCH + Duration::days(n)
}

fn silence(signal: OldSignal, voice: VoiceId, at: DateTime<Utc>) -> (OldSignal, Vec<Deed>) {
    let (signal, none) = beaten(&signal, captain(1), Facing::Voice(voice), ACTIVE, at);
    assert_eq!(none, []);
    beaten(&signal, captain(2), Facing::Voice(voice), ACTIVE, at)
}

fn opened(at: DateTime<Utc>) -> OldSignal {
    VoiceId::ALL
        .into_iter()
        .fold(untouched(ACTIVE), |signal, voice| {
            silence(signal, voice, at).0
        })
}

#[test]
fn a_voice_falls_to_different_captains_and_not_to_one() {
    let hum = Facing::Voice(VoiceId::Hum);
    let (once, _) = beaten(&untouched(ACTIVE), captain(1), hum, ACTIVE, day(0));
    assert_eq!(
        beaten(&once, captain(1), hum, ACTIVE, day(0)),
        (once.clone(), vec![]),
        "the same captain again"
    );
    assert_eq!(stands(&once, captain(1), hum, ACTIVE, day(0)), Stand::Won);
    assert_eq!(stands(&once, captain(2), hum, ACTIVE, day(0)), Stand::Sings);

    let (silent, deeds) = beaten(&once, captain(2), hum, ACTIVE, day(0));
    assert_eq!(
        deeds,
        [Deed::VoiceSilenced {
            voice: VoiceId::Hum
        }]
    );
    let OldSignal::Singing { voices } = &silent else {
        panic!("three voices still sing: {silent:?}");
    };
    assert_eq!(voices[0], Voice::Silent { until: day(7) });
    assert_eq!(stands(&silent, captain(3), hum, ACTIVE, day(0)), Stand::Not);
}

#[test]
fn a_voice_left_alone_grows_back() {
    let hum = Facing::Voice(VoiceId::Hum);
    let (hurt, _) = beaten(&untouched(ACTIVE), captain(1), hum, ACTIVE, day(0));
    assert_eq!(settle(&hurt, ACTIVE, day(13)), (hurt.clone(), vec![]));
    assert_eq!(
        settle(&hurt, ACTIVE, day(14)),
        (untouched(ACTIVE), vec![]),
        "its wins are forgotten"
    );

    let (silent, _) = silence(untouched(ACTIVE), VoiceId::Hum, day(0));
    assert_eq!(settle(&silent, ACTIVE, day(6)), (silent.clone(), vec![]));
    assert_eq!(
        settle(&silent, ACTIVE, day(7)),
        (
            untouched(ACTIVE),
            vec![Deed::VoiceReturned {
                voice: VoiceId::Hum
            }]
        )
    );
}

#[test]
fn the_heart_opens_when_all_are_silent_and_shuts_again() {
    let open = OldSignal::Open {
        until: day(3),
        needs: Wins(3),
        won_by: vec![],
    };
    assert_eq!(opened(day(0)), open);
    assert_eq!(settle(&open, ACTIVE, day(2)), (open.clone(), vec![]));
    assert_eq!(
        settle(&open, ACTIVE, day(3)),
        (untouched(ACTIVE), vec![Deed::HeartShut])
    );
}

#[test]
fn the_heart_falls_to_the_last_captain_it_takes() {
    let mut signal = opened(day(0));
    for n in 1..=2 {
        assert!(!falls_to_next(&signal, ACTIVE, day(1)));
        let (after, deeds) = beaten(&signal, captain(n), Facing::Heart, ACTIVE, day(1));
        assert_eq!(deeds, []);
        signal = after;
    }
    assert!(falls_to_next(&signal, ACTIVE, day(1)));
    let fallen = OldSignal::Fallen { at: day(1) };
    assert_eq!(
        beaten(&signal, captain(3), Facing::Heart, ACTIVE, day(1)),
        (fallen.clone(), vec![Deed::HeartFell])
    );
    assert_eq!(settle(&fallen, ACTIVE, day(9)), (fallen, vec![]));
}

fn needs(signal: &OldSignal) -> [Option<Wins>; 4] {
    match signal {
        OldSignal::Singing { voices } => voices.each_ref().map(|voice| match voice {
            Voice::Sings { needs, .. } => Some(*needs),
            Voice::Silent { .. } => None,
        }),
        OldSignal::Open { .. } | OldSignal::Fallen { .. } => [None; 4],
    }
}

/// What it takes is the house's as it is now, until somebody has won, and
/// never more than the house as it is now.
#[test]
fn what_a_voice_needs_follows_the_house() {
    let hum = Facing::Voice(VoiceId::Hum);
    let whole = untouched(ACTIVE);
    for (active, wins) in [(0, 1), (12, 2), (40, 7), (60, 10)] {
        let (now, deeds) = settle(&whole, active, day(1));
        assert_eq!(
            (needs(&now), deeds),
            ([Some(Wins(wins)); 4], vec![]),
            "{active}"
        );
    }

    let (hurt, _) = beaten(&whole, captain(1), hum, 40, day(0));
    let (grown, _) = settle(&hurt, 60, day(1));
    assert_eq!(needs(&grown)[0], Some(Wins(7)), "one win in, it holds");
    let (shrunk, _) = settle(&hurt, 12, day(1));
    assert_eq!(needs(&shrunk)[0], Some(Wins(2)));
    // Down to what it has taken already: it falls.
    let (silent, deeds) = settle(&hurt, 6, day(1));
    let voice = VoiceId::Hum;
    assert_eq!(deeds, [Deed::VoiceSilenced { voice }]);
    assert_eq!(needs(&silent)[0], None);

    let (heart, _) = beaten(&opened(day(0)), captain(1), Facing::Heart, ACTIVE, day(1));
    let (heart, deeds) = settle(&heart, 8, day(1));
    assert_eq!(deeds, []);
    assert!(falls_to_next(&heart, 8, day(1)), "two of a house of eight");
    let fallen = OldSignal::Fallen { at: day(1) };
    assert_eq!(settle(&heart, 4, day(1)), (fallen, vec![Deed::HeartFell]));
}

/// A deadline is one at the moment of the fight, whoever has settled what
/// since.
#[test]
fn a_win_after_the_time_is_up_is_none() {
    let mut heart = opened(day(0));
    for n in 1..=2 {
        heart = beaten(&heart, captain(n), Facing::Heart, ACTIVE, day(1)).0;
    }
    let late = |what| stands(&heart, captain(3), what, ACTIVE, day(3));
    assert_eq!(late(Facing::Heart), Stand::Not);
    assert_eq!(
        late(Facing::Voice(VoiceId::Hum)),
        Stand::Sings,
        "they are back"
    );
    assert!(!falls_to_next(&heart, ACTIVE, day(3)));
    assert_eq!(
        beaten(&heart, captain(3), Facing::Heart, ACTIVE, day(3)),
        (heart.clone(), vec![])
    );

    let hum = Facing::Voice(VoiceId::Hum);
    let (hurt, _) = beaten(&untouched(ACTIVE), captain(1), hum, ACTIVE, day(0));
    assert_eq!(
        stands(&hurt, captain(1), hum, ACTIVE, day(14)),
        Stand::Sings,
        "it has forgotten them"
    );
    let (again, deeds) = beaten(&hurt, captain(2), hum, ACTIVE, day(14));
    assert_eq!(deeds, []);
    let (first, _) = beaten(&untouched(ACTIVE), captain(2), hum, ACTIVE, day(14));
    assert_eq!(again, first, "the first win of a new count");
}
