//! Cozy Pokémon-style pet spars: pure, deterministic, zero stat-wall.
//!
//! Every hatched pet starts with the same Spirit (`MAX_SPIRIT`) so a Day-2
//! baby can beat a 60-day elder. What sets a pet apart is what it ate today
//! (its soft 5-way type wheel), the tricks it learned (its 4-move kit), and
//! its `bond_days` (a Pokémon-style affection clutch save). Nobody gets hurt:
//! the spar ends when one pet flops over dizzy (`@_@`) for a nap, or on
//! points after `MAX_BEATS`.

use chrono::{DateTime, Utc};
use late_core::models::pet::{Form, PetSpecies, TreatKind, Trick};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Starting Spirit (HP) for every pet, whatever its stage.
pub const MAX_SPIRIT: u8 = 10;
/// Maximum beats before settling on remaining Spirit.
pub const MAX_BEATS: usize = 8;
/// Seconds per beat while a spar plays out live on a `#lounge` card.
pub const BEAT_SECS: i64 = 3;
/// Minimum seconds between spars in the same chat room.
pub const ROOM_COOLDOWN_SECS: i64 = 45;
/// Daily bonus chips for your first spar of the UTC day.
pub const SPAR_CHIP_BONUS: i64 = 50;
/// Bond days required before a pet can trigger a clutch save.
pub const CLUTCH_MIN_BOND: i32 = 5;

/// Which corner acted or won.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corner {
    Challenger,
    Defender,
}

impl Corner {
    pub fn other(self) -> Self {
        match self {
            Corner::Challenger => Corner::Defender,
            Corner::Defender => Corner::Challenger,
        }
    }
}

/// Snapshot of one pet at the moment a spar began, stored inside `replay` so
/// past cards always render the exact pet that fought.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fighter {
    pub user_id: Uuid,
    pub username: String,
    pub name: String,
    pub species: PetSpecies,
    pub form: Form,
    pub treat: Option<TreatKind>,
    pub tricks: Vec<Trick>,
    pub bond_days: i32,
    pub tipsy: bool,
}

impl Fighter {
    /// Short label for the pet's daily type (`bookish`, `brave`, ..., or `plain`).
    pub fn type_label(&self) -> &'static str {
        match self.treat {
            Some(TreatKind::Puzzle) => "bookish",
            Some(TreatKind::Arcade) => "quick",
            Some(TreatKind::Match) => "cunning",
            Some(TreatKind::Table) => "lucky",
            Some(TreatKind::Door) => "brave",
            None => "plain",
        }
    }
}

/// Soft 5-way type wheel:
/// `Puzzle (bookish) > Match (cunning) > Arcade (quick) > Door (brave) > Table (lucky) > Puzzle`.
/// Advantage adds +1 damage (meaningful, never an auto-loss). `None` (plain)
/// is neutral against everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeEdge {
    Super,
    Neutral,
    Resisted,
}

pub fn type_edge(attacker: Option<TreatKind>, defender: Option<TreatKind>) -> TypeEdge {
    let (Some(a), Some(d)) = (attacker, defender) else {
        return TypeEdge::Neutral;
    };
    let beats = |x: TreatKind, y: TreatKind| {
        matches!(
            (x, y),
            (TreatKind::Puzzle, TreatKind::Match)
                | (TreatKind::Match, TreatKind::Arcade)
                | (TreatKind::Arcade, TreatKind::Door)
                | (TreatKind::Door, TreatKind::Table)
                | (TreatKind::Table, TreatKind::Puzzle)
        )
    };
    if beats(a, d) {
        TypeEdge::Super
    } else if beats(d, a) {
        TypeEdge::Resisted
    } else {
        TypeEdge::Neutral
    }
}

/// The moves a pet can perform in a beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MoveKind {
    // Species basics (every hatched pet has these from day 1).
    Pounce,
    Hiss,
    Tackle,
    Bark,
    Swoop,
    Flutter,
    // Learned tricks (unlock stronger tactical options in the pool).
    Hop,
    Spin,
    Bow,
    Dance,
}

impl MoveKind {
    pub fn label(self) -> &'static str {
        match self {
            MoveKind::Pounce => "pounce",
            MoveKind::Hiss => "hiss",
            MoveKind::Tackle => "tackle",
            MoveKind::Bark => "bark",
            MoveKind::Swoop => "swoop",
            MoveKind::Flutter => "flutter",
            MoveKind::Hop => "hop",
            MoveKind::Spin => "spin",
            MoveKind::Bow => "bow",
            MoveKind::Dance => "dance",
        }
    }

    pub fn is_trick(self) -> Option<Trick> {
        match self {
            MoveKind::Hop => Some(Trick::Hop),
            MoveKind::Spin => Some(Trick::Spin),
            MoveKind::Bow => Some(Trick::Bow),
            MoveKind::Dance => Some(Trick::Dance),
            MoveKind::Pounce
            | MoveKind::Hiss
            | MoveKind::Tackle
            | MoveKind::Bark
            | MoveKind::Swoop
            | MoveKind::Flutter => None,
        }
    }
}

/// One resolved beat of a spar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SparBeat {
    pub turn: u8,
    pub actor: Corner,
    pub mv: MoveKind,
    pub damage: u8,
    pub healed: u8,
    pub dodged: bool,
    pub edge: TypeEdge,
    pub clutch: bool,
    pub spirit_a: u8,
    pub spirit_b: u8,
    pub line: String,
}

/// Complete deterministic replay persisted on `pet_spars.replay`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SparReplay {
    pub challenger: Fighter,
    pub defender: Fighter,
    pub beats: Vec<SparBeat>,
    pub winner: Option<Corner>,
    pub summary: String,
    #[serde(default)]
    pub rug_streak: usize,
}

impl SparReplay {
    /// How many beats have played out on a `#lounge` card at `now` for a spar
    /// created at `created`. Returns `0` during the opening call, `1..=beats.len()`
    /// while playing out, and `beats.len()` once settled.
    pub fn shown_beats(&self, created: DateTime<Utc>, now: DateTime<Utc>) -> usize {
        let elapsed = (now - created).num_seconds().max(0);
        let step = (elapsed / BEAT_SECS) as usize;
        step.min(self.beats.len())
    }

    /// True while the card is still stepping through live beats in chat.
    pub fn is_live(&self, created: DateTime<Utc>, now: DateTime<Utc>) -> bool {
        self.shown_beats(created, now) < self.beats.len()
    }

    /// Spirit of (challenger, defender) after `shown` beats.
    pub fn spirit_at(&self, shown: usize) -> (u8, u8) {
        match shown.checked_sub(1).and_then(|i| self.beats.get(i)) {
            Some(beat) => (beat.spirit_a, beat.spirit_b),
            None => (MAX_SPIRIT, MAX_SPIRIT),
        }
    }

    /// The winner's snapshot, if the spar did not draw.
    pub fn winning_fighter(&self) -> Option<&Fighter> {
        match self.winner {
            Some(Corner::Challenger) => Some(&self.challenger),
            Some(Corner::Defender) => Some(&self.defender),
            None => None,
        }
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

    fn range(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % bound
    }

    fn chance(&mut self, percent: u32) -> bool {
        (self.next_u64() % 100) < u64::from(percent)
    }
}

/// Build the move pool for a fighter: species basics + learned tricks.
fn move_pool(fighter: &Fighter) -> Vec<MoveKind> {
    let mut pool = match fighter.species {
        PetSpecies::Cat => vec![MoveKind::Pounce, MoveKind::Hiss],
        PetSpecies::Dog => vec![MoveKind::Tackle, MoveKind::Bark],
        PetSpecies::Bird => vec![MoveKind::Swoop, MoveKind::Flutter],
    };
    for &trick in &fighter.tricks {
        let mv = match trick {
            Trick::Hop => MoveKind::Hop,
            Trick::Spin => MoveKind::Spin,
            Trick::Bow => MoveKind::Bow,
            Trick::Dance => MoveKind::Dance,
        };
        // Learned tricks show up twice in the pool so trained pets actually
        // show off what they practiced.
        pool.push(mv);
        pool.push(mv);
    }
    pool
}

#[derive(Default)]
struct CornerBuff {
    dodge: bool,
    guard: u8,
    hype: u8,
    clutched: bool,
}

/// Simulate one full cozy spar deterministically from `seed`.
pub fn simulate(seed: u64, challenger: Fighter, defender: Fighter) -> SparReplay {
    let mut rng = Rng::new(seed);
    let mut spirit = [MAX_SPIRIT, MAX_SPIRIT];
    let mut buffs = [CornerBuff::default(), CornerBuff::default()];
    let pools = [move_pool(&challenger), move_pool(&defender)];
    let fighters = [&challenger, &defender];

    // Quick treat moves first; otherwise coin flip.
    let mut actor = match (challenger.treat, defender.treat) {
        (Some(TreatKind::Arcade), Some(TreatKind::Arcade)) => {
            if rng.chance(50) {
                Corner::Challenger
            } else {
                Corner::Defender
            }
        }
        (Some(TreatKind::Arcade), _) => Corner::Challenger,
        (_, Some(TreatKind::Arcade)) => Corner::Defender,
        _ => {
            if rng.chance(50) {
                Corner::Challenger
            } else {
                Corner::Defender
            }
        }
    };

    let mut beats = Vec::with_capacity(MAX_BEATS);
    for turn in 1..=MAX_BEATS as u8 {
        let ai = match actor {
            Corner::Challenger => 0,
            Corner::Defender => 1,
        };
        let di = 1 - ai;
        let atk = fighters[ai];
        let def = fighters[di];
        let pool = &pools[ai];
        let mv = pool[rng.range(pool.len())];
        let edge = type_edge(atk.treat, def.treat);

        let mut base_dmg: i32 = match mv {
            MoveKind::Pounce | MoveKind::Tackle | MoveKind::Swoop => 3,
            MoveKind::Hiss | MoveKind::Bark | MoveKind::Flutter => 2,
            MoveKind::Hop => 3,
            MoveKind::Spin => {
                if rng.chance(25) {
                    1
                } else {
                    5
                }
            }
            MoveKind::Bow => 2,
            MoveKind::Dance => 2,
        };
        if buffs[ai].hype > 0 {
            base_dmg += i32::from(buffs[ai].hype);
            buffs[ai].hype = 0;
        }
        let edge_mod = match edge {
            TypeEdge::Super => 1,
            TypeEdge::Neutral | TypeEdge::Resisted => 0,
        };
        // Lucky treat gets an occasional lucky crit (+1).
        let lucky_bonus = i32::from(atk.treat == Some(TreatKind::Table) && rng.chance(25));
        let mut dmg = (base_dmg + edge_mod + lucky_bonus).max(1) as u8;

        // Check defender's dodge or guard.
        let mut dodged = false;
        if buffs[di].dodge {
            buffs[di].dodge = false;
            if rng.chance(45) {
                dodged = true;
                dmg = 0;
            }
        }
        if !dodged && buffs[di].guard > 0 {
            dmg = dmg.saturating_sub(buffs[di].guard).max(1);
            buffs[di].guard = 0;
        }

        // Side effects on attacker.
        let mut healed = 0u8;
        match mv {
            MoveKind::Hiss | MoveKind::Flutter | MoveKind::Hop => buffs[ai].dodge = true,
            MoveKind::Bark => buffs[ai].guard = 2,
            MoveKind::Bow => {
                let before = spirit[ai];
                spirit[ai] = (spirit[ai] + 2).min(MAX_SPIRIT);
                healed = spirit[ai] - before;
            }
            MoveKind::Dance => buffs[ai].hype = 2,
            MoveKind::Pounce | MoveKind::Tackle | MoveKind::Swoop | MoveKind::Spin => {}
        }

        // Apply damage + bond clutch save!
        let mut clutch = false;
        if dmg >= spirit[di] && spirit[di] > 0 {
            let clutch_chance = if def.bond_days >= CLUTCH_MIN_BOND && !buffs[di].clutched {
                (15 + def.bond_days.min(20)) as u32
            } else {
                0
            };
            if clutch_chance > 0 && rng.chance(clutch_chance) {
                spirit[di] = 1;
                buffs[di].clutched = true;
                clutch = true;
            } else {
                spirit[di] = 0;
            }
        } else {
            spirit[di] = spirit[di].saturating_sub(dmg);
        }

        let line = beat_line(
            atk,
            def,
            mv,
            dmg,
            healed,
            dodged,
            edge,
            clutch,
            spirit[di] == 0,
        );
        beats.push(SparBeat {
            turn,
            actor,
            mv,
            damage: dmg,
            healed,
            dodged,
            edge,
            clutch,
            spirit_a: spirit[0],
            spirit_b: spirit[1],
            line,
        });

        if spirit[di] == 0 {
            break;
        }
        // Bow charms the opponent and can keep momentum once in a while.
        if !(mv == MoveKind::Bow && rng.chance(30)) {
            actor = actor.other();
        }
    }

    let winner = if spirit[0] > spirit[1] {
        Some(Corner::Challenger)
    } else if spirit[1] > spirit[0] {
        Some(Corner::Defender)
    } else {
        None
    };

    let summary = match winner {
        Some(Corner::Challenger) => format!(
            "{} ({}) outlasted {} ({}) in {} beats",
            challenger.name,
            challenger.username,
            defender.name,
            defender.username,
            beats.len()
        ),
        Some(Corner::Defender) => format!(
            "{} ({}) outlasted {} ({}) in {} beats",
            defender.name,
            defender.username,
            challenger.name,
            challenger.username,
            beats.len()
        ),
        None => format!(
            "{} and {} called it a sleepy draw after {} beats",
            challenger.name,
            defender.name,
            beats.len()
        ),
    };

    SparReplay {
        challenger,
        defender,
        beats,
        winner,
        summary,
        rug_streak: 0,
    }
}

#[allow(clippy::too_many_arguments)]
fn beat_line(
    atk: &Fighter,
    def: &Fighter,
    mv: MoveKind,
    dmg: u8,
    healed: u8,
    dodged: bool,
    edge: TypeEdge,
    clutch: bool,
    ko: bool,
) -> String {
    let wobble = if atk.tipsy { " (wobbly!)" } else { "" };
    if dodged {
        return format!(
            "{} tried {}{wobble}, but {} zipped right past!",
            atk.name,
            mv.label(),
            def.name
        );
    }
    if clutch {
        return format!(
            "{} used {}{wobble} — {} toughed it out at 1 spirit for {}!",
            atk.name,
            mv.label(),
            def.name,
            def.username
        );
    }
    if ko {
        return format!(
            "{} landed {}{wobble} (-{dmg}) — {} flopped over dizzy for a nap!",
            atk.name,
            mv.label(),
            def.name
        );
    }
    let edge_tag = match edge {
        TypeEdge::Super => " · super effective!",
        TypeEdge::Resisted => " · shrugged off",
        TypeEdge::Neutral => "",
    };
    let heal_tag = if healed > 0 {
        format!(" (+{healed} spirit)")
    } else {
        String::new()
    };
    format!(
        "{} used {}{wobble} on {} (-{dmg}){heal_tag}{edge_tag}",
        atk.name,
        mv.label(),
        def.name
    )
}

#[cfg(test)]
#[path = "state_test.rs"]
mod state_test;
