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
//! - A pet's style is the first treat it ate today (`style_of`): a stance
//!   it picks `FAVOURED_PERCENT` times in a hundred. A pet not fed today
//!   has no style and picks evenly. A style is earned by a win and held
//!   until the day ends, whatever else the pet eats: it can be read and
//!   countered.
//! - On the first beat both pick the same stance, the pet with more pep
//!   takes it (`Fighter::pep`): a treat today is one up, restlessness one
//!   down, so a pet fed today takes it from one that was not and a settled
//!   pet from a restless one, and a fed restless pet meets an unfed
//!   settled one as an equal.
//! - Once a bout, a pet about to go over its edge may hold on: one chance
//!   in a hundred per bond day, up to `SAVE_PERCENT_CAP`.
//! - The holder of a rug defends it from one step up.
//! - The room backs a pet during the weigh-in. A beat both pets pick the
//!   same stance on goes to a pet its corner cheers through it:
//!   `CHEER_PERCENT` chances in a hundred per backer, up to
//!   `CHEER_PERCENT_CAP`.
//!
//! A bout is posted as a `Bill`, who meets whom, and rolled when its
//! weigh-in ends, with the corners as they stand then.
//!
//! No stage makes a pet stronger, and no treat does by itself: its stance
//! beats one and loses to one. A baby fed today meets an elder fed today
//! as an equal.

use std::cmp::Ordering;

use chrono::{DateTime, Utc};
use late_core::models::pet::{Form, PetSpecies, TreatKind};
use late_core::models::pet_spar::{SparCorner, SparStake};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How far the meeting point is from the center when a pet goes off the rug.
pub const RUG_EDGE: i8 = 3;
/// Beats before a bout is settled on who holds more rug.
pub const MAX_BEATS: usize = 12;
/// Seconds a card stands before its first beat: the room picks corners.
pub const WEIGH_IN_SECS: i64 = 25;
/// Seconds per beat while a bout plays out live on its card.
pub const BEAT_SECS: i64 = 3;
/// Seconds from a card being posted to the latest it can show its result.
pub const LONGEST_BOUT_SECS: i64 = WEIGH_IN_SECS + BEAT_SECS * MAX_BEATS as i64;
/// Minimum seconds between two spars: the longest a bout can run and a
/// moment more, so the lounge shows one bout at a time and no result is
/// known before its card has shown it.
pub const BOUT_SECS: i64 = LONGEST_BOUT_SECS + 5;
/// Seconds a pet rests after a spar its owner started.
pub const REST_SECS: i64 = 3 * 60 * 60;

/// How often, in a hundred beats, a pet with a style picks its favored
/// stance. The other two share the rest evenly. At 55 a style beats the
/// one it reads about 63 bouts in 100 against 32.
const FAVOURED_PERCENT: u32 = 55;
/// The most steps one push moves: a pet on a roll pushes harder, to here.
const MOMENTUM_CAP: u8 = 2;
/// The most an edge save's chance grows to, one percent per bond day.
const SAVE_PERCENT_CAP: i32 = 25;
/// How often, in a hundred tied beats, one backer cheers its pet through.
/// It comes to about two more bouts won in a hundred.
pub const CHEER_PERCENT: u8 = 4;
/// The most a corner is worth, however many stand in it: five backers, and
/// seven to eleven more bouts won in a hundred.
pub const CHEER_PERCENT_CAP: u8 = 20;

/// Snapshot of one pet at the moment a spar began, stored inside `replay` so
/// past cards always render the exact pet that fought.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fighter {
    pub user_id: Uuid,
    pub username: String,
    pub name: String,
    pub species: PetSpecies,
    pub form: Form,
    /// The first treat it ate today, if any: its style for the day, and a fed
    /// pet takes the first tied beat.
    pub treat: Option<TreatKind>,
    pub bond_days: i32,
    /// Nobody played with it in `RESTLESS_DAYS` days together when the bout
    /// was posted. A bout stored before restlessness counted had none.
    #[serde(default)]
    pub restless: bool,
}

impl Fighter {
    pub fn fed(&self) -> bool {
        self.treat.is_some()
    }

    /// What it brings to the first tied beat: one up for a treat today,
    /// one down for restlessness. The higher takes it.
    fn pep(&self) -> i8 {
        i8::from(self.fed()) - i8::from(self.restless)
    }

    /// Its style: the stance its treat has it favor today, none unfed.
    pub fn style(&self) -> Option<Stance> {
        self.treat.map(style_of)
    }
}

/// A bout as it is posted: who meets whom, and the seed its bell rolls it
/// from. Stored on `pet_spars.replay` until the bell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bill {
    pub challenger: Fighter,
    pub defender: Fighter,
    pub seed: u64,
}

/// What each corner is worth to its pet: how often, in a hundred tied
/// beats, its backers cheer it through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Crowd {
    pub challenger: u8,
    pub defender: u8,
}

/// What a corner of `backers` is worth to its pet: how often, in a hundred
/// tied beats, they cheer it through.
pub fn cheer_percent(backers: usize) -> u8 {
    (backers.saturating_mul(CHEER_PERCENT as usize)).min(CHEER_PERCENT_CAP as usize) as u8
}

impl Crowd {
    /// The crowd of this many backers in each corner.
    pub fn of(challenger_backers: usize, defender_backers: usize) -> Self {
        Self {
            challenger: cheer_percent(challenger_backers),
            defender: cheer_percent(defender_backers),
        }
    }

    pub fn percent(self, corner: SparCorner) -> u8 {
        match corner {
            SparCorner::Challenger => self.challenger,
            SparCorner::Defender => self.defender,
        }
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

/// The chips a stake on a pet costs: a backer's pick of a side, and a
/// challenger's shot at the holder's rug.
pub const STAKE_CHIPS: i64 = 1_000;
/// How many times a stake is paid when its pet wins.
pub const PAYOUT_TIMES: i64 = 2;
/// What the rug's holder is paid for seeing off a challenger who staked.
/// Well under the stake, so losing to a friend on purpose costs more than
/// it moves.
pub const DEFENSE_CHIPS: i64 = 250;

/// What a `stake` on `corner` pays back once the bout is over: `PAYOUT_TIMES`
/// over for the winner's corner, the stake itself on a draw, nothing for
/// the loser's.
pub fn pays(stake: i64, corner: SparCorner, winner: Option<SparCorner>) -> i64 {
    match winner {
        None => stake,
        Some(winner) => match winner == corner {
            true => stake * PAYOUT_TIMES,
            false => 0,
        },
    }
}

/// Who a challenger's stake on a shot at the rug pays, and what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitlePay {
    /// The challenger took the rug.
    Challenger(i64),
    /// The holder kept it: the stake is gone, and this is their cut.
    Holder(i64),
}

/// What a challenger's `stake` on a shot at the holder's rug comes to once
/// the bout is over: `PAYOUT_TIMES` over for a challenger who takes the
/// rug, and for a holder who keeps it, by a win or a draw, `DEFENSE_CHIPS`.
pub fn title_pays(stake: i64, winner: Option<SparCorner>) -> TitlePay {
    match winner {
        Some(SparCorner::Challenger) => TitlePay::Challenger(stake * PAYOUT_TIMES),
        Some(SparCorner::Defender) | None => TitlePay::Holder(DEFENSE_CHIPS),
    }
}

/// Chances in a hundred that a pet with `bond_days` holds on at its edge.
pub fn save_percent(bond_days: i32) -> u32 {
    bond_days.clamp(0, SAVE_PERCENT_CAP) as u32
}

/// The style of a pet on the day it ate a treat of `kind`: the stance it
/// picks more often than the other two. It reads, and beats more often
/// than not, a pet whose style is the stance its own beats. The three
/// treats most often earned each have a stance of their own, so any style
/// is a puzzle board, a score run or a door away.
pub fn style_of(kind: TreatKind) -> Stance {
    match kind {
        TreatKind::Door | TreatKind::Table => Stance::Shove,
        TreatKind::Puzzle => Stance::Brace,
        TreatKind::Arcade | TreatKind::Match => Stance::Sidestep,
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

impl BeatResult {
    /// Who took the beat, if anybody.
    pub fn by(self) -> Option<SparCorner> {
        match self {
            BeatResult::Locked => None,
            BeatResult::Push { by, .. } | BeatResult::Saved { by } | BeatResult::Off { by } => {
                Some(by)
            }
        }
    }
}

/// One resolved beat of a bout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SparBeat {
    pub turn: u8,
    pub challenger: Stance,
    pub defender: Stance,
    pub result: BeatResult,
    /// The corner of the pet that took this beat cheered it through a tie.
    /// A beat stored before corners counted was not.
    #[serde(default)]
    pub cheered: bool,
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

impl Opening {
    /// Where a spar fought for `stake` opens.
    pub fn of(stake: SparStake) -> Self {
        match stake {
            SparStake::Title => Opening::HoldersRug,
            SparStake::Friendly | SparStake::Claim => Opening::Center,
        }
    }

    /// Where the pets meet, as `SparBeat::rug` counts it.
    pub fn rug(self) -> i8 {
        match self {
            Opening::Center => 0,
            Opening::HoldersRug => -1,
        }
    }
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

/// A bout as its card holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bout {
    /// Posted and not rolled: the room is picking sides.
    Billed(Bill),
    /// Rolled at its bell.
    Rolled(SparReplay),
}

impl Bout {
    pub fn fighter(&self, corner: SparCorner) -> &Fighter {
        match (self, corner) {
            (Bout::Billed(bill), SparCorner::Challenger) => &bill.challenger,
            (Bout::Billed(bill), SparCorner::Defender) => &bill.defender,
            (Bout::Rolled(replay), corner) => replay.fighter(corner),
        }
    }

    /// What a card posted at `created` shows at `now`. A bout whose bell
    /// has not rolled it yet is still at its weigh-in, whatever the clock
    /// says.
    pub fn scene(&self, created: DateTime<Utc>, now: DateTime<Utc>) -> Scene<'_> {
        match self {
            Bout::Billed(_) => Scene::WeighIn {
                secs_left: (WEIGH_IN_SECS - (now - created).num_seconds()).clamp(0, WEIGH_IN_SECS),
            },
            Bout::Rolled(replay) => match replay.phase(created, now) {
                Phase::WeighIn { secs_left } => Scene::WeighIn { secs_left },
                Phase::Live { shown } => Scene::Live { replay, shown },
                Phase::Settled => Scene::Settled { replay },
            },
        }
    }
}

/// What a card shows at a moment: where it is on its clock, with the rolled
/// bout from the first beat on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene<'a> {
    WeighIn {
        secs_left: i64,
    },
    Live {
        replay: &'a SparReplay,
        shown: usize,
    },
    Settled {
        replay: &'a SparReplay,
    },
}

impl<'a> Scene<'a> {
    pub fn phase(self) -> Phase {
        match self {
            Scene::WeighIn { secs_left } => Phase::WeighIn { secs_left },
            Scene::Live { shown, .. } => Phase::Live { shown },
            Scene::Settled { .. } => Phase::Settled,
        }
    }

    /// The scene as a chat card draws it: the weigh-in counted down in
    /// steps of five seconds, so the rows redraw six times and not thirty.
    pub fn coarse(self) -> Scene<'a> {
        match self {
            Scene::WeighIn { secs_left } => Scene::WeighIn {
                secs_left: (secs_left + 4) / 5 * 5,
            },
            Scene::Live { .. } | Scene::Settled { .. } => self,
        }
    }

    /// How many beats are on screen.
    pub fn shown(self) -> usize {
        match self {
            Scene::WeighIn { .. } => 0,
            Scene::Live { shown, .. } => shown,
            Scene::Settled { replay } => replay.beats.len(),
        }
    }

    /// The beat on screen, once there is one.
    pub fn beat(self) -> Option<&'a SparBeat> {
        match self {
            Scene::WeighIn { .. } => None,
            Scene::Live { replay, shown } => replay.beats.get(shown - 1),
            Scene::Settled { replay } => replay.beats.last(),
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
    /// What each corner was worth at the bell. A bout stored before corners
    /// counted has none, and none counted in it.
    #[serde(default)]
    pub crowd: Crowd,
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

    pub fn fighter(&self, corner: SparCorner) -> &Fighter {
        match corner {
            SparCorner::Challenger => &self.challenger,
            SparCorner::Defender => &self.defender,
        }
    }

    /// How many beats `corner`'s backers cheered its pet through.
    pub fn cheered_beats(&self, corner: SparCorner) -> usize {
        self.beats
            .iter()
            .filter(|beat| beat.cheered && beat.result.by() == Some(corner))
            .count()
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

/// The stance a pet of `style` picks this beat: any of them, evenly, for a
/// pet with none.
fn pick_stance(rng: &mut Rng, style: Option<Stance>) -> Stance {
    let Some(favorite) = style else {
        return Stance::ALL[rng.below(Stance::ALL.len())];
    };
    if rng.chance(FAVOURED_PERCENT) {
        return favorite;
    }
    let others: Vec<Stance> = Stance::ALL
        .into_iter()
        .filter(|stance| *stance != favorite)
        .collect();
    others[rng.below(others.len())]
}

/// Which corner takes a beat, and how.
enum Taken {
    Nobody,
    By { corner: SparCorner, how: Took },
}

/// How a pet took a beat.
#[derive(Clone, Copy)]
enum Took {
    /// Its stance beat the other's.
    Outright,
    /// Both picked one stance, and the pet with more pep had it.
    Pep,
    /// Both picked one stance, and its corner cheered it through.
    Cheered,
}

/// Who a tied beat goes to when a corner cheers its pet through it. It
/// takes one roll, and none in a bout nobody backs: such a bout is the one
/// its seed gives with no crowd at all.
fn cheered(rng: &mut Rng, crowd: Crowd) -> Taken {
    let (challenger, defender) = (crowd.challenger as usize, crowd.defender as usize);
    if challenger + defender == 0 {
        return Taken::Nobody;
    }
    let roll = rng.below(100);
    if roll < challenger {
        Taken::By {
            corner: SparCorner::Challenger,
            how: Took::Cheered,
        }
    } else if roll < challenger + defender {
        Taken::By {
            corner: SparCorner::Defender,
            how: Took::Cheered,
        }
    } else {
        Taken::Nobody
    }
}

fn index(corner: SparCorner) -> usize {
    match corner {
        SparCorner::Challenger => 0,
        SparCorner::Defender => 1,
    }
}

/// Simulate one full bout deterministically from `seed`.
pub fn simulate(
    seed: u64,
    challenger: Fighter,
    defender: Fighter,
    opening: Opening,
    crowd: Crowd,
) -> SparReplay {
    let mut rng = Rng::new(seed);
    let opening = opening.rug();
    let mut rug = opening;
    // Beats in a row each corner has taken, and whether it has held on at
    // its edge already.
    let mut roll = [0u8; 2];
    let mut saved = [false; 2];
    let mut pep_spent = false;
    let mut pushed_off = None;

    let mut beats = Vec::with_capacity(MAX_BEATS);
    for turn in 1..=MAX_BEATS as u8 {
        let stance_a = pick_stance(&mut rng, challenger.style());
        let stance_d = pick_stance(&mut rng, defender.style());

        let taken = if stance_a.beats() == stance_d {
            Taken::By {
                corner: SparCorner::Challenger,
                how: Took::Outright,
            }
        } else if stance_d.beats() == stance_a {
            Taken::By {
                corner: SparCorner::Defender,
                how: Took::Outright,
            }
        } else {
            match (pep_spent, challenger.pep().cmp(&defender.pep())) {
                (false, Ordering::Greater) => Taken::By {
                    corner: SparCorner::Challenger,
                    how: Took::Pep,
                },
                (false, Ordering::Less) => Taken::By {
                    corner: SparCorner::Defender,
                    how: Took::Pep,
                },
                (true, _) | (false, Ordering::Equal) => cheered(&mut rng, crowd),
            }
        };

        let (result, line, cheered) = match taken {
            Taken::Nobody => {
                roll = [0, 0];
                (BeatResult::Locked, locked_line(stance_a), false)
            }
            Taken::By { corner: by, how } => {
                let (pep, cheered) = match how {
                    Took::Outright => (false, false),
                    Took::Pep => (true, false),
                    Took::Cheered => (false, true),
                };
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
                let (winner, loser, winner_stance) = match by {
                    SparCorner::Challenger => (&challenger, &defender, stance_a),
                    SparCorner::Defender => (&defender, &challenger, stance_d),
                };
                let took = take_line(winner, loser, winner_stance, how);
                if next.abs() < RUG_EDGE {
                    rug = next;
                    let tail = match steps {
                        1 => String::new(),
                        _ => format!(", on a roll: {steps} steps"),
                    };
                    (
                        BeatResult::Push { by, steps },
                        format!("{took}{tail}"),
                        cheered,
                    )
                } else if !saved[index(other)] && rng.chance(save_percent(loser.bond_days)) {
                    saved[index(other)] = true;
                    roll = [0, 0];
                    rug = toward * (RUG_EDGE - 1);
                    let hold = hold_phrase(&mut rng);
                    (
                        BeatResult::Saved { by },
                        format!("{took}: {} {hold} at the edge!", loser.name),
                        cheered,
                    )
                } else {
                    rug = toward * RUG_EDGE;
                    pushed_off = Some(by);
                    (
                        BeatResult::Off { by },
                        format!("{took}: {} tumbles off the rug!", loser.name),
                        cheered,
                    )
                }
            }
        };

        beats.push(SparBeat {
            turn,
            challenger: stance_a,
            defender: stance_d,
            result,
            cheered,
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
        crowd,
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

/// How `winner` took a beat with `stance`.
fn take_line(winner: &Fighter, loser: &Fighter, stance: Stance, how: Took) -> String {
    match (how, stance) {
        // The loser's restlessness, when the winner has none, says it
        // best; otherwise the winner's treat is what tipped it.
        (Took::Pep, stance) if loser.restless && !winner.restless => format!(
            "both {}: {} is restless, {} wins it",
            stance.label(),
            loser.name,
            winner.name
        ),
        (Took::Pep, stance) => format!(
            "both {}: {}, fed today, wins it",
            stance.label(),
            winner.name
        ),
        (Took::Cheered, stance) => format!(
            "both {}: {}, cheered on, wins it",
            stance.label(),
            winner.name
        ),
        (Took::Outright, Stance::Shove) => format!(
            "{} catches {} mid-sidestep and shoves",
            winner.name, loser.name
        ),
        (Took::Outright, Stance::Sidestep) => {
            format!("{} slips around {}'s brace", winner.name, loser.name)
        }
        (Took::Outright, Stance::Brace) => {
            format!("{}'s shove bounces off {}'s brace", loser.name, winner.name)
        }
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
