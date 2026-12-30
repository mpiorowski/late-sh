//! The Old Signal's state: voices that fall and grow back, and the heart.
//! Pure.
//!
//! Fighting it is `voyage::flight::act` with `HelmOrder::Face`, and a win is
//! a `Deed::VoiceBeaten` or `Deed::HeartBeaten`, which the service hands to
//! [`beaten`]. A voice keeps the wins against it until it falls silent, unless
//! nobody wins against it for two weeks. That it forgets them has no deed, so
//! whoever calls [`settle`] stores the signal whenever it differs.

use chrono::{DateTime, Duration, Utc};

use super::siege::wins;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::house::model::{Deed, OldSignal, Voice};
use crate::app::atlas::unit::{CaptainId, Wins};
use crate::app::atlas::voyage::model::Facing;

/// One win against a voice for this many active captains.
const CAPTAINS_A_VOICE_WIN: u32 = 6;
const MOST_VOICE_WINS: u32 = 10;
/// And against the heart.
const CAPTAINS_A_HEART_WIN: u32 = 4;
const MOST_HEART_WINS: u32 = 15;
/// A voice left alone this long is whole again: long enough for a house to
/// gather its wins against one it seldom beats.
const LEFT_ALONE: Duration = Duration::days(14);
/// How long a voice stays down: the time the house has for the others.
const SILENT_FOR: Duration = Duration::days(7);
/// How long the heart is open.
const HEART_OPEN_FOR: Duration = Duration::hours(72);

/// As it stands when a world opens.
pub fn untouched(active: u32) -> OldSignal {
    OldSignal::Singing {
        voices: std::array::from_fn(|_| whole(active)),
    }
}

/// `by` has won against a voice or the heart. What that came to, the heart
/// opening or falling included. A win against what is not there to be beaten
/// at `now` (silent, shut, or won against by them before) counts for nothing.
pub fn beaten(
    signal: &OldSignal,
    by: CaptainId,
    what: Facing,
    active: u32,
    now: DateTime<Utc>,
) -> (OldSignal, Vec<Deed>) {
    let unmoved = (signal.clone(), Vec::new());
    let (signal, mut deeds) = settle(signal, active, now);
    match stand(&signal, by, what) {
        Stand::Sings => {}
        Stand::Won | Stand::Not => return unmoved,
    }
    let (after, more) = match (signal, what) {
        (OldSignal::Singing { mut voices }, Facing::Voice(voice)) => {
            match &mut voices[place(voice)] {
                Voice::Sings {
                    won_by, last_win, ..
                } => {
                    won_by.push(by);
                    *last_win = Some(now);
                }
                Voice::Silent { .. } => return unmoved,
            }
            quieten(voices, active, now)
        }
        (
            OldSignal::Open {
                until,
                needs,
                mut won_by,
            },
            Facing::Heart,
        ) => {
            won_by.push(by);
            weaken(until, needs, won_by, now)
        }
        (OldSignal::Singing { .. }, Facing::Heart)
        | (OldSignal::Open { .. }, Facing::Voice(_))
        | (OldSignal::Fallen { .. }, Facing::Voice(_) | Facing::Heart) => return unmoved,
    };
    deeds.extend(more);
    (after, deeds)
}

/// What the clock and the size of the house have done to it by now; no deeds
/// when nothing. What a voice needs follows the house until somebody wins
/// against it, and after that, like the heart's, it only comes down: a house
/// that shrinks is never asked for more than it has, and what is down to the
/// wins it has taken falls.
pub fn settle(signal: &OldSignal, active: u32, now: DateTime<Utc>) -> (OldSignal, Vec<Deed>) {
    match signal {
        OldSignal::Singing { voices } => {
            let mut voices = voices.clone();
            let mut deeds = Vec::new();
            for (id, voice) in VoiceId::ALL.into_iter().zip(&mut voices) {
                match voice {
                    Voice::Silent { until } if *until <= now => {
                        *voice = whole(active);
                        deeds.push(Deed::VoiceReturned { voice: id });
                    }
                    Voice::Silent { .. } => {}
                    Voice::Sings { last_win: None, .. } => *voice = whole(active),
                    Voice::Sings {
                        last_win: Some(last),
                        ..
                    } if *last + LEFT_ALONE <= now => *voice = whole(active),
                    Voice::Sings { needs, .. } => {
                        *needs = wins(active, CAPTAINS_A_VOICE_WIN, MOST_VOICE_WINS).min(*needs);
                    }
                }
            }
            let (after, more) = quieten(voices, active, now);
            deeds.extend(more);
            (after, deeds)
        }
        OldSignal::Open { until, .. } if *until <= now => {
            (untouched(active), vec![Deed::HeartShut])
        }
        OldSignal::Open {
            until,
            needs,
            won_by,
        } => {
            let needs = wins(active, CAPTAINS_A_HEART_WIN, MOST_HEART_WINS).min(*needs);
            weaken(*until, needs, won_by.clone(), now)
        }
        OldSignal::Fallen { .. } => (signal.clone(), Vec::new()),
    }
}

/// Silence every voice that has taken the wins it needs, and open the heart
/// once none is left.
fn quieten(mut voices: [Voice; 4], active: u32, now: DateTime<Utc>) -> (OldSignal, Vec<Deed>) {
    let mut deeds = Vec::new();
    for (id, voice) in VoiceId::ALL.into_iter().zip(&mut voices) {
        match voice {
            Voice::Sings { needs, won_by, .. } if won_by.len() >= usize::from(needs.0) => {
                *voice = Voice::Silent {
                    until: now + SILENT_FOR,
                };
                deeds.push(Deed::VoiceSilenced { voice: id });
            }
            Voice::Sings { .. } | Voice::Silent { .. } => {}
        }
    }
    let all_silent = voices.iter().all(|voice| match voice {
        Voice::Silent { .. } => true,
        Voice::Sings { .. } => false,
    });
    if !all_silent {
        return (OldSignal::Singing { voices }, deeds);
    }
    let until = now + HEART_OPEN_FOR;
    deeds.push(Deed::HeartOpened { until });
    let heart = OldSignal::Open {
        until,
        needs: wins(active, CAPTAINS_A_HEART_WIN, MOST_HEART_WINS),
        won_by: Vec::new(),
    };
    (heart, deeds)
}

/// The heart with these wins against it: open still, or fallen.
fn weaken(
    until: DateTime<Utc>,
    needs: Wins,
    won_by: Vec<CaptainId>,
    now: DateTime<Utc>,
) -> (OldSignal, Vec<Deed>) {
    match won_by.len() >= usize::from(needs.0) {
        true => (OldSignal::Fallen { at: now }, vec![Deed::HeartFell]),
        false => {
            let open = OldSignal::Open {
                until,
                needs,
                won_by,
            };
            (open, Vec::new())
        }
    }
}

/// Whether `by` may fight `what` at `now`, and if not, whether it is because
/// they have won.
pub(in crate::app::atlas) fn stands(
    signal: &OldSignal,
    by: CaptainId,
    what: Facing,
    active: u32,
    now: DateTime<Utc>,
) -> Stand {
    stand(&settle(signal, active, now).0, by, what)
}

/// [`stands`], of a signal that is settled.
fn stand(signal: &OldSignal, by: CaptainId, what: Facing) -> Stand {
    let won_by = match (signal, what) {
        (OldSignal::Singing { voices }, Facing::Voice(voice)) => match &voices[place(voice)] {
            Voice::Sings { won_by, .. } => won_by,
            Voice::Silent { .. } => return Stand::Not,
        },
        (OldSignal::Open { won_by, .. }, Facing::Heart) => won_by,
        (OldSignal::Singing { .. }, Facing::Heart)
        | (OldSignal::Open { .. }, Facing::Voice(_))
        | (OldSignal::Fallen { .. }, Facing::Voice(_) | Facing::Heart) => return Stand::Not,
    };
    match won_by.contains(&by) {
        true => Stand::Won,
        false => Stand::Sings,
    }
}

/// How something at the source stands to one captain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app::atlas) enum Stand {
    Sings,
    Won,
    /// Silent, shut or fallen.
    Not,
}

/// Whether the next win against the heart is the last one it takes.
pub(in crate::app::atlas) fn falls_to_next(
    signal: &OldSignal,
    active: u32,
    now: DateTime<Utc>,
) -> bool {
    match &settle(signal, active, now).0 {
        OldSignal::Open { needs, won_by, .. } => won_by.len() + 1 >= usize::from(needs.0),
        OldSignal::Singing { .. } | OldSignal::Fallen { .. } => false,
    }
}

/// A voice nobody has touched.
fn whole(active: u32) -> Voice {
    Voice::Sings {
        needs: wins(active, CAPTAINS_A_VOICE_WIN, MOST_VOICE_WINS),
        won_by: Vec::new(),
        last_win: None,
    }
}

/// Its place in `OldSignal::Singing`.
fn place(voice: VoiceId) -> usize {
    match voice {
        VoiceId::Hum => 0,
        VoiceId::Click => 1,
        VoiceId::Whisper => 2,
        VoiceId::Carrier => 3,
    }
}
