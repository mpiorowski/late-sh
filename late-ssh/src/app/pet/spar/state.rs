//! Rug bouts: pet sumo, pure and deterministic.
//!
//! Two pets stand on a rug and push. One number says how the bout is going:
//! where they meet (`rug`), from the center (0) to an edge (`RUG_EDGE`).
//! Pushed over your own edge and you are off the rug; still on it after
//! `MAX_BEATS`, whoever holds more rug has it. Nobody gets hurt.
//!
//! The whole rule set:
//! - Each beat both pets pick a stance at once. Shove beats sidestep,
//!   sidestep beats brace, brace beats shove; the winner pushes one step,
//!   two when it also took the beat before. The second step of a roll
//!   stops at the edge: a pet goes off from its edge, by a beat of its own.
//! - A pet picks the stance its style favors half the time. A style is its
//!   owner's one decision, and it can be read and countered.
//! - On the first beat both pick the same stance, a pet fed today takes it
//!   from one that was not.
//! - Once a bout, a pet about to go over its edge may hold on: one chance
//!   in a hundred per bond day, up to `SAVE_PERCENT_CAP`.
//! - The holder of a rug defends it from one step up.
//!
//! No stage or treat kind makes a pet stronger: a baby fed today
//! meets an elder fed today as an equal.

use chrono::{DateTime, Utc};
use late_core::models::pet::{Form, PetSpecies, SparStyle, TreatKind};
use late_core::models::pet_spar::SparCorner;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How far the meeting point is from the center when a pet goes off the rug.
pub const RUG_EDGE: i8 = 3;
/// Beats before a bout is settled on who holds more rug.
pub const MAX_BEATS: usize = 12;
/// Seconds a card stands before its first beat: the room picks corners.
pub const WEIGH_IN_SECS: i64 = 20;
/// Seconds per beat while a bout plays out live on its card.
pub const BEAT_SECS: i64 = 3;
/// Minimum seconds between two spars: the longest a bout can run, so the
/// lounge shows one bout at a time and no result is known before its card
/// has shown it.
pub const BOUT_SECS: i64 = WEIGH_IN_SECS + BEAT_SECS * MAX_BEATS as i64 + 5;
/// Seconds a pet rests after a spar its owner started.
pub const REST_SECS: i64 = 3 * 60 * 60;

/// How often, in a hundred beats, a pet picks its favored stance. The other
/// two share the rest evenly.
const FAVOURED_PERCENT: u32 = 50;
/// The most steps one push moves: a pet on a roll pushes harder, to here.
const MOMENTUM_CAP: u8 = 2;
/// The most an edge save's chance grows to, one percent per bond day.
const SAVE_PERCENT_CAP: i32 = 25;

/// Snapshot of one pet at the moment a spar began, stored inside `replay` so
/// past cards always render the exact pet that fought.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fighter {
    pub user_id: Uuid,
    pub username: String,
    pub name: String,
    pub species: PetSpecies,
    pub form: Form,
    /// What it ate today, if anything: a fed pet takes the first tied beat.
    pub treat: Option<TreatKind>,
    pub bond_days: i32,
    pub style: SparStyle,
}

impl Fighter {
    pub fn fed(&self) -> bool {
        self.treat.is_some()
    }
}

/// What a pet does in one beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stance {
    Shove,
    Brace,
    Sidestep,
}

impl Stance {
    pub const ALL: [Stance; 3] = [Stance::Shove, Stance::Brace, Stance::Sidestep];

    /// The one stance this one beats.
    pub fn beats(self) -> Stance {
        match self {
            Stance::Shove => Stance::Sidestep,
            Stance::Sidestep => Stance::Brace,
            Stance::Brace => Stance::Shove,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Stance::Shove => "shove",
            Stance::Brace => "brace",
            Stance::Sidestep => "sidestep",
        }
    }
}

/// The stance a style picks half the time.
pub fn favored(style: SparStyle) -> Stance {
    match style {
        SparStyle::Scrappy => Stance::Shove,
        SparStyle::Stubborn => Stance::Brace,
        SparStyle::Sly => Stance::Sidestep,
    }
}

/// The style that reads `style` and beats it more often than not.
pub fn counter_of(style: SparStyle) -> SparStyle {
    match style {
        SparStyle::Scrappy => SparStyle::Stubborn,
        SparStyle::Stubborn => SparStyle::Sly,
        SparStyle::Sly => SparStyle::Scrappy,
    }
}

/// The style `style` reads and beats more often than not.
pub fn read_by(style: SparStyle) -> SparStyle {
    match style {
        SparStyle::Scrappy => SparStyle::Sly,
        SparStyle::Stubborn => SparStyle::Scrappy,
        SparStyle::Sly => SparStyle::Stubborn,
    }
}

/// How one beat came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BeatResult {
    /// The same stance twice and nobody moved.
    Locked,
    /// `by` took the beat and pushed the other `steps` back.
    Push { by: SparCorner, steps: u8 },
    /// `by` had the other going over the edge, and it held on.
    Saved { by: SparCorner },
    /// `by` pushed the other off the rug.
    Off { by: SparCorner },
}

/// One resolved beat of a bout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SparBeat {
    pub turn: u8,
    pub challenger: Stance,
    pub defender: Stance,
    pub result: BeatResult,
    /// Where the pets meet after this beat: positive is the defender pushed
    /// back, negative the challenger. `RUG_EDGE` either way is off the rug.
    pub rug: i8,
    pub line: String,
}

/// Where the pets meet before the first beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// The center of the rug.
    Center,
    /// The defender holds this rug and starts one step up.
    HoldersRug,
}

/// How a bout ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Finish {
    /// The winner pushed the other off the rug.
    Off(SparCorner),
    /// Both still on the rug after `MAX_BEATS`: the winner held more of it.
    Footing(SparCorner),
    /// Both still on the rug, dead center.
    Draw,
}

impl Finish {
    pub fn winner(self) -> Option<SparCorner> {
        match self {
            Finish::Off(corner) | Finish::Footing(corner) => Some(corner),
            Finish::Draw => None,
        }
    }
}

/// Where a card is on its clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Before the first beat, while the room picks corners.
    WeighIn { secs_left: i64 },
    /// `shown` beats have played, the last of them on screen now.
    Live { shown: usize },
    /// Every beat has played and the result stands.
    Settled,
}

impl Phase {
    /// The phase as a chat card shows it: the weigh-in counted down in
    /// steps of five seconds, so the rows redraw four times and not twenty.
    pub fn coarse(self) -> Phase {
        match self {
            Phase::WeighIn { secs_left } => Phase::WeighIn {
                secs_left: (secs_left + 4) / 5 * 5,
            },
            Phase::Live { shown } => Phase::Live { shown },
            Phase::Settled => Phase::Settled,
        }
    }
}

/// Complete deterministic replay persisted on `pet_spars.replay`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SparReplay {
    pub challenger: Fighter,
    pub defender: Fighter,
    /// Where the pets met before the first beat.
    pub opening: i8,
    pub beats: Vec<SparBeat>,
    pub finish: Finish,
    pub summary: String,
}

impl SparReplay {
    /// Where a card posted at `created` is at `now`: the weigh-in, then one
    /// beat every `BEAT_SECS` with the last one held as long as the rest,
    /// then settled.
    pub fn phase(&self, created: DateTime<Utc>, now: DateTime<Utc>) -> Phase {
        let elapsed = (now - created).num_seconds().max(0);
        if elapsed < WEIGH_IN_SECS {
            return Phase::WeighIn {
                secs_left: WEIGH_IN_SECS - elapsed,
            };
        }
        let shown = ((elapsed - WEIGH_IN_SECS) / BEAT_SECS) as usize + 1;
        if shown > self.beats.len() {
            Phase::Settled
        } else {
            Phase::Live { shown }
        }
    }

    /// Seconds after its card is posted that a bout shows how it ended.
    pub fn settles_after(&self) -> i64 {
        WEIGH_IN_SECS + BEAT_SECS * self.beats.len() as i64
    }

    /// Where the pets meet after `shown` beats.
    pub fn rug_at(&self, shown: usize) -> i8 {
        match shown.checked_sub(1).and_then(|i| self.beats.get(i)) {
            Some(beat) => beat.rug,
            None => self.opening,
        }
    }

    pub fn fighter(&self, corner: SparCorner) -> &Fighter {
        match corner {
            SparCorner::Challenger => &self.challenger,
            SparCorner::Defender => &self.defender,
        }
    }

    /// The winner's snapshot, if the bout did not draw.
    pub fn winning_fighter(&self) -> Option<&Fighter> {
        self.finish.winner().map(|corner| self.fighter(corner))
    }
}

/// Tiny deterministic xorshift64* PRNG so `simulate` is pure and repeatable.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_1DD1)
    }

    fn below(&mut self, bound: usize) -> usize {
        ((self.next_u64() >> 32) as usize) % bound
    }

    fn chance(&mut self, percent: u32) -> bool {
        (self.below(100) as u32) < percent
    }
}

/// The stance a pet of `style` picks this beat.
fn pick_stance(rng: &mut Rng, style: SparStyle) -> Stance {
    let favorite = favored(style);
    if rng.chance(FAVOURED_PERCENT) {
        return favorite;
    }
    let others: Vec<Stance> = Stance::ALL
        .into_iter()
        .filter(|stance| *stance != favorite)
        .collect();
    others[rng.below(others.len())]
}

/// Which corner takes a beat, and whether it was a tie the fed pet took.
enum Taken {
    Nobody,
    By { corner: SparCorner, pep: bool },
}

fn index(corner: SparCorner) -> usize {
    match corner {
        SparCorner::Challenger => 0,
        SparCorner::Defender => 1,
    }
}

/// Simulate one full bout deterministically from `seed`.
pub fn simulate(seed: u64, challenger: Fighter, defender: Fighter, opening: Opening) -> SparReplay {
    let mut rng = Rng::new(seed);
    let opening: i8 = match opening {
        Opening::Center => 0,
        Opening::HoldersRug => -1,
    };
    let mut rug = opening;
    // Beats in a row each corner has taken, and whether it has held on at
    // its edge already.
    let mut roll = [0u8; 2];
    let mut saved = [false; 2];
    let mut pep_spent = false;
    let mut pushed_off = None;

    let mut beats = Vec::with_capacity(MAX_BEATS);
    for turn in 1..=MAX_BEATS as u8 {
        let stance_a = pick_stance(&mut rng, challenger.style);
        let stance_d = pick_stance(&mut rng, defender.style);

        let taken = if stance_a.beats() == stance_d {
            Taken::By {
                corner: SparCorner::Challenger,
                pep: false,
            }
        } else if stance_d.beats() == stance_a {
            Taken::By {
                corner: SparCorner::Defender,
                pep: false,
            }
        } else {
            match (pep_spent, challenger.fed(), defender.fed()) {
                (false, true, false) => Taken::By {
                    corner: SparCorner::Challenger,
                    pep: true,
                },
                (false, false, true) => Taken::By {
                    corner: SparCorner::Defender,
                    pep: true,
                },
                (true, _, _) | (false, true, true) | (false, false, false) => Taken::Nobody,
            }
        };

        let (result, line) = match taken {
            Taken::Nobody => {
                roll = [0, 0];
                (BeatResult::Locked, locked_line(stance_a))
            }
            Taken::By { corner: by, pep } => {
                pep_spent |= pep;
                let other = by.other();
                roll[index(by)] += 1;
                roll[index(other)] = 0;
                let toward: i8 = match by {
                    SparCorner::Challenger => 1,
                    SparCorner::Defender => -1,
                };
                // A roll's second step stops at the edge: only a pet
                // already there goes off.
                let on_a_roll = roll[index(by)].min(MOMENTUM_CAP);
                let at_the_edge = (rug + toward).abs() >= RUG_EDGE;
                let steps = match (rug + toward * on_a_roll as i8).abs() >= RUG_EDGE {
                    true if !at_the_edge => 1,
                    true | false => on_a_roll,
                };
                let next = rug + toward * steps as i8;
                let (winner, loser) = match by {
                    SparCorner::Challenger => (&challenger, &defender),
                    SparCorner::Defender => (&defender, &challenger),
                };
                let winner_stance = match by {
                    SparCorner::Challenger => stance_a,
                    SparCorner::Defender => stance_d,
                };
                let took = take_line(winner, loser, winner_stance, pep);
                if next.abs() < RUG_EDGE {
                    rug = next;
                    let tail = match steps {
                        1 => String::new(),
                        _ => format!(", on a roll: {steps} steps"),
                    };
                    (BeatResult::Push { by, steps }, format!("{took}{tail}"))
                } else if !saved[index(other)]
                    && rng.chance(loser.bond_days.clamp(0, SAVE_PERCENT_CAP) as u32)
                {
                    saved[index(other)] = true;
                    roll = [0, 0];
                    rug = toward * (RUG_EDGE - 1);
                    let hold = hold_phrase(&mut rng);
                    (
                        BeatResult::Saved { by },
                        format!("{took}: {} {hold} at the edge!", loser.name),
                    )
                } else {
                    rug = toward * RUG_EDGE;
                    pushed_off = Some(by);
                    (
                        BeatResult::Off { by },
                        format!("{took}: {} tumbles off the rug!", loser.name),
                    )
                }
            }
        };

        beats.push(SparBeat {
            turn,
            challenger: stance_a,
            defender: stance_d,
            result,
            rug,
            line,
        });
        if pushed_off.is_some() {
            break;
        }
    }

    let finish = match (pushed_off, rug.signum()) {
        (Some(by), _) => Finish::Off(by),
        (None, 1) => Finish::Footing(SparCorner::Challenger),
        (None, -1) => Finish::Footing(SparCorner::Defender),
        (None, _) => Finish::Draw,
    };
    let summary = summary_line(&challenger, &defender, finish, beats.len());

    SparReplay {
        challenger,
        defender,
        opening,
        beats,
        finish,
        summary,
    }
}

fn locked_line(stance: Stance) -> String {
    match stance {
        Stance::Shove => "both shove: locked head to head",
        Stance::Brace => "both brace: a long stare",
        Stance::Sidestep => "both sidestep: they circle",
    }
    .to_string()
}

/// How `winner` took a beat with `stance`. `pep`: both picked `stance`, and
/// the fed pet had it.
fn take_line(winner: &Fighter, loser: &Fighter, stance: Stance, pep: bool) -> String {
    if pep {
        return format!(
            "both {}: {}, fed today, wins it",
            stance.label(),
            winner.name
        );
    }
    match stance {
        Stance::Shove => format!(
            "{} catches {} mid-sidestep and shoves",
            winner.name, loser.name
        ),
        Stance::Sidestep => format!("{} slips around {}'s brace", winner.name, loser.name),
        Stance::Brace => format!("{}'s shove bounces off {}'s brace", loser.name, winner.name),
    }
}

/// The ways a pet holds on at the edge.
const HOLDS: [&str; 4] = [
    "digs in and holds",
    "scrabbles back",
    "plants its feet",
    "hangs on by a claw",
];

/// How a pet holds on at the edge. It takes exactly one roll, which the
/// beats after it are drawn from, so the wording never changes a bout.
fn hold_phrase(rng: &mut Rng) -> &'static str {
    HOLDS[rng.next_u64() as usize % HOLDS.len()]
}

fn summary_line(challenger: &Fighter, defender: &Fighter, finish: Finish, beats: usize) -> String {
    let pair = |corner: SparCorner| match corner {
        SparCorner::Challenger => (challenger, defender),
        SparCorner::Defender => (defender, challenger),
    };
    match finish {
        Finish::Off(corner) => {
            let (winner, loser) = pair(corner);
            format!(
                "{} ({}) pushed {} ({}) off the rug in {beats} beats",
                winner.name, winner.username, loser.name, loser.username
            )
        }
        Finish::Footing(corner) => {
            let (winner, loser) = pair(corner);
            format!(
                "{} ({}) held more rug than {} ({}) after {beats} beats",
                winner.name, winner.username, loser.name, loser.username
            )
        }
        Finish::Draw => format!(
            "{} and {} ended dead center after {beats} beats",
            challenger.name, defender.name
        ),
    }
}

#[cfg(test)]
#[path = "state_test.rs"]
mod state_test;
