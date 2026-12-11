//! Rendering for pet spars: the `LoungeCard` that plays the bout in chat,
//! both pets on the rug.

use chrono::{DateTime, Utc};
use late_core::models::pet::PetMood;
use late_core::models::pet_spar::{SparCorner, SparStake};
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

use crate::app::common::{text_layout, theme};
use crate::app::pet::spar::state::{
    BeatResult, Fighter, Finish, Phase, RUG_EDGE, SparReplay, read_by,
};
use crate::app::pet::spar::svc::{SparCard, defenses_label};
use crate::app::pet::ui::{Portrait, portrait_lines};

/// The most columns one step on the rug moves the pets.
const STEP_COLS: i32 = 5;
/// Columns a pet's portrait takes.
const PET_COLS: i32 = 8;
/// Columns the holder's crown and the blank beside it take by a name.
const CROWN_COLS: i32 = 3;

fn amber() -> Style {
    Style::default()
        .fg(theme::AMBER())
        .add_modifier(Modifier::BOLD)
}

fn glow() -> Style {
    Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD)
}

fn dim() -> Style {
    Style::default().fg(theme::TEXT_DIM())
}

fn faint() -> Style {
    Style::default().fg(theme::TEXT_FAINT())
}

fn ok() -> Style {
    Style::default().fg(theme::SUCCESS())
}

/// Render a pet spar's chat card in `width` columns, seven rows:
/// what it is for and where it stands, both pets where they meet, the rug
/// with a name at each end, the beat on screen (or who fights how, or how
/// it ended), and who backs whom.
pub(crate) fn lounge_card_lines(
    card: &SparCard,
    width: usize,
    now_utc: DateTime<Utc>,
) -> Vec<Line<'static>> {
    let replay = &card.replay;
    let phase = replay.phase(card.created, now_utc).coarse();
    let (a, d) = (&replay.challenger, &replay.defender);

    // What it is for, then where it stands.
    let (status, status_style) = match phase {
        Phase::WeighIn { secs_left } => (format!("weigh-in {secs_left}s"), ok()),
        Phase::Live { shown } => (format!("beat {shown}"), ok()),
        Phase::Settled => (settled_label(card), glow()),
    };
    let header = Line::from(text_layout::clip_spans(
        vec![
            Span::styled(format!("{} · ", stake_title(card.stake)), amber()),
            Span::styled(stake_label(card), dim()),
            Span::styled(" · ", faint()),
            Span::styled(status, status_style),
        ],
        width,
    ));

    // The beat on screen, or what there is to know before and after.
    let (text, text_style) = match phase {
        Phase::WeighIn { .. } => (
            format!(
                "{} vs {}{}",
                fighter_tags(a),
                fighter_tags(d),
                style_edge(a, d)
            ),
            Style::default().fg(theme::TEXT()),
        ),
        Phase::Live { shown } => (
            format!("{shown}. {}", replay.beats[shown - 1].line),
            Style::default().fg(theme::TEXT()),
        ),
        Phase::Settled => (replay.summary.clone(), ok()),
    };
    let text = Line::from(Span::styled(
        text_layout::ellipsize(&format!("  {text}"), width),
        text_style,
    ));

    // Who backs whom, then what the card's keys do while it is selected.
    let key = |k: &'static str| Span::styled(k, Style::default().fg(theme::AMBER_DIM()));
    let mut footer = vec![Span::styled("  ", faint())];
    footer.extend(backer_spans(card, phase));
    match phase {
        Phase::WeighIn { .. } => footer.extend([
            Span::styled(" · j/k to select, then ", faint()),
            key("1"),
            Span::styled(format!(" backs {} · ", a.name), faint()),
            key("2"),
            Span::styled(format!(" backs {}", d.name), faint()),
        ]),
        Phase::Live { .. } => {}
        Phase::Settled => footer.extend([
            Span::styled(" · ", faint()),
            key("Enter"),
            Span::styled(" replay", faint()),
        ]),
    }
    let footer = Line::from(text_layout::clip_spans(footer, width));

    let mut lines = vec![header];
    lines.extend(card_stage(card, phase, width));
    lines.extend([text, footer]);
    lines
}

/// The pets where they meet and the rug under them, a name at each end of
/// it and a crown by the one that holds the rug: a pet pushed off stands
/// over its own name. A step is as many columns as `width` leaves room for,
/// up to `STEP_COLS`.
fn card_stage(card: &SparCard, phase: Phase, width: usize) -> Vec<Line<'static>> {
    const INDENT: i32 = 2;
    let replay = &card.replay;
    let (a, d) = (&replay.challenger, &replay.defender);
    let shown = shown_beats(replay, phase);
    let holder = card.holder_in(phase);
    let label_a = match holder == Some(a.user_id) {
        true => format!("👑 {}", a.name),
        false => a.name.clone(),
    };
    let label_d = match holder == Some(d.user_id) {
        true => format!("{} 👑", d.name),
        false => d.name.clone(),
    };
    // Room for a crown at either end whoever wears it, so the rug does
    // not move when the crown does.
    let name_a = text_layout::width(&a.name) as i32 + CROWN_COLS;
    let name_d = text_layout::width(&d.name) as i32 + CROWN_COLS;
    // What is needed past each end of the rug: the name, or a pet a step
    // off.
    let fits = |step: &i32| {
        let needed =
            INDENT + (name_a + 1).max(*step) + rug_half(*step) * 2 + (name_d + 1).max(*step);
        needed <= width as i32
    };
    let step = (1..=STEP_COLS).rev().find(fits).unwrap_or(1);
    let half = rug_half(step);
    let rug_start = INDENT + (name_a + 1).max(step);
    let center = rug_start + half;

    let meet = center + i32::from(replay.rug_at(shown)) * step;
    let x_a = (meet - 1 - PET_COLS) as usize;
    let (mood_a, mood_d) = corner_moods(replay, phase);
    let art_a = fighter_art(a, mood_a, shown * 7);
    let art_d = fighter_art(d, mood_d, shown * 7 + 3);
    let mut lines: Vec<Line<'static>> = art_a
        .into_iter()
        .zip(art_d)
        .map(|(row_a, row_d)| {
            // Two columns between the pets, each drawn `PET_COLS` wide.
            let drawn: usize = row_a
                .spans
                .iter()
                .map(|span| text_layout::width(&span.content))
                .sum();
            let gap = (PET_COLS as usize + 2).saturating_sub(drawn);
            let mut spans = vec![Span::raw(" ".repeat(x_a))];
            spans.extend(row_a.spans);
            spans.push(Span::raw(" ".repeat(gap)));
            spans.extend(row_d.spans);
            Line::from(text_layout::clip_spans(spans, width))
        })
        .collect();

    let lead = rug_start as usize - 1 - text_layout::width(&label_a);
    let mut floor = vec![Span::styled(
        format!("{}{label_a} ", " ".repeat(lead)),
        glow(),
    )];
    floor.extend(rug_floor(replay, shown, step));
    floor.push(Span::styled(format!(" {label_d}"), glow()));
    lines.push(Line::from(text_layout::clip_spans(floor, width)));
    lines
}

/// The rug under the pets, a step `step` columns: its two ends in brackets,
/// a spot for each of the five places on it the pets can meet, and over one
/// of them (or a step past the last, when a pet is off) the marker of where
/// they meet now, pointing the way the last push went.
fn rug_floor(replay: &SparReplay, shown: usize, step: i32) -> Vec<Span<'static>> {
    let half = rug_half(step);
    let marker = match shown.checked_sub(1).map(|i| replay.beats[i].result) {
        Some(BeatResult::Push { by, .. } | BeatResult::Saved { by } | BeatResult::Off { by }) => {
            match by {
                SparCorner::Challenger => "▶",
                SparCorner::Defender => "◀",
            }
        }
        Some(BeatResult::Locked) | None => "◆",
    };
    let meet = half + i32::from(replay.rug_at(shown)) * step;
    let mut spans = Vec::new();
    for col in 0..half * 2 {
        let from_center = col - half;
        let on_a_spot = from_center % step == 0 && from_center.abs() < i32::from(RUG_EDGE) * step;
        let (symbol, style) = if col == meet {
            (marker, glow())
        } else if col == 0 {
            ("[", Style::default().fg(theme::AMBER_DIM()))
        } else if col == half * 2 - 1 {
            ("]", Style::default().fg(theme::AMBER_DIM()))
        } else if on_a_spot {
            ("·", dim())
        } else {
            (" ", faint())
        };
        text_layout::push_span(&mut spans, symbol, style);
    }
    spans
}

/// Columns from the rug's center to either end of it, a step `step`
/// columns.
fn rug_half(step: i32) -> i32 {
    i32::from(RUG_EDGE - 1) * step + 1 + PET_COLS
}

/// How many beats are on screen in `phase`.
fn shown_beats(replay: &SparReplay, phase: Phase) -> usize {
    match phase {
        Phase::WeighIn { .. } => 0,
        Phase::Live { shown } => shown,
        Phase::Settled => replay.beats.len(),
    }
}

fn stake_title(stake: SparStake) -> &'static str {
    match stake {
        SparStake::Friendly => "⚔ pet spar",
        SparStake::Claim | SparStake::Title => "⚔ rug bout",
    }
}

/// What the spar is fought for, as it stood before the first beat.
fn stake_label(card: &SparCard) -> String {
    let d = &card.replay.defender;
    match card.stake {
        SparStake::Friendly => "a friendly: the rug is not at stake".to_string(),
        SparStake::Claim => "a free rug: the winner takes it".to_string(),
        SparStake::Title => format!(
            "{} ({}) holds the rug, {}",
            d.name,
            d.username,
            defenses_label(card.holder_defenses)
        ),
    }
}

/// What a settled spar did to the rug.
fn settled_label(card: &SparCard) -> String {
    let replay = &card.replay;
    match (card.stake, replay.finish.winner()) {
        (SparStake::Friendly, Some(corner)) => format!("{} wins", replay.fighter(corner).name),
        (SparStake::Friendly, None) => "a draw".to_string(),
        (SparStake::Claim, Some(corner))
        | (SparStake::Title, Some(corner @ SparCorner::Challenger)) => {
            format!("👑 {} takes the rug!", replay.fighter(corner).name)
        }
        (SparStake::Claim, None) => "a draw: the rug stays free".to_string(),
        (SparStake::Title, Some(SparCorner::Defender) | None) => format!(
            "👑 {} keeps the rug, {}",
            replay.defender.name,
            defenses_label(card.holder_defenses + 1)
        ),
    }
}

/// Whose style reads the other's, said for a room about to pick a side:
/// ` · Mochi's style has the edge`. Nothing between two of one style.
fn style_edge(a: &Fighter, d: &Fighter) -> String {
    if read_by(a.style) == d.style {
        format!(" · {}'s style has the edge", a.name)
    } else if read_by(d.style) == a.style {
        format!(" · {}'s style has the edge", d.name)
    } else {
        String::new()
    }
}

/// `scrappy`, or `scrappy, fed today`.
fn fighter_tags(fighter: &Fighter) -> String {
    match fighter.fed() {
        true => format!("{}, fed today", fighter.style.as_str()),
        false => fighter.style.as_str().to_string(),
    }
}

/// Who backs which pet; once settled, who picked the winner.
fn backer_spans(card: &SparCard, phase: Phase) -> Vec<Span<'static>> {
    let replay = &card.replay;
    let names = |corner: SparCorner| card.corner_names(corner).join(", ");
    let side = |corner: SparCorner| {
        let names = names(corner);
        match names.is_empty() {
            true => Vec::new(),
            false => vec![
                Span::styled(
                    format!("backing {}: ", replay.fighter(corner).name),
                    faint(),
                ),
                Span::styled(names, dim()),
            ],
        }
    };
    let settled_winner = match phase {
        Phase::WeighIn { .. } | Phase::Live { .. } => None,
        Phase::Settled => replay.finish.winner(),
    };
    if let Some(winner) = settled_winner {
        let picked = names(winner);
        return match picked.is_empty() {
            true => vec![Span::styled("nobody picked the winner", faint())],
            false => vec![
                Span::styled("picked the winner: ", faint()),
                Span::styled(picked, ok()),
            ],
        };
    }
    let (left, right) = (side(SparCorner::Challenger), side(SparCorner::Defender));
    match (left.is_empty(), right.is_empty()) {
        (true, true) => vec![Span::styled("nobody picked a side", faint())],
        (false, true) => left,
        (true, false) => right,
        (false, false) => {
            let mut spans = left;
            spans.push(Span::styled(" · ", faint()));
            spans.extend(right);
            spans
        }
    }
}

/// How each pet looks in `phase`: the one that took the beat on screen is
/// proud, the other rattled, and a pet off the rug or beaten lies down.
fn corner_moods(replay: &SparReplay, phase: Phase) -> (PetMood, PetMood) {
    let by_corner = |by: SparCorner, winner: PetMood, loser: PetMood| match by {
        SparCorner::Challenger => (winner, loser),
        SparCorner::Defender => (loser, winner),
    };
    match phase {
        Phase::WeighIn { .. } => (PetMood::Idle, PetMood::Idle),
        Phase::Live { shown } => match replay.beats[shown - 1].result {
            BeatResult::Locked => (PetMood::Idle, PetMood::Idle),
            BeatResult::Push { by, .. } | BeatResult::Saved { by } => {
                by_corner(by, PetMood::Proud, PetMood::Restless)
            }
            BeatResult::Off { by } => by_corner(by, PetMood::Proud, PetMood::Asleep),
        },
        Phase::Settled => match replay.finish {
            Finish::Off(by) => by_corner(by, PetMood::Proud, PetMood::Asleep),
            Finish::Footing(by) => by_corner(by, PetMood::Proud, PetMood::Sulking),
            Finish::Draw => (PetMood::Idle, PetMood::Idle),
        },
    }
}

fn fighter_art(fighter: &Fighter, mood: PetMood, tick: usize) -> Vec<Line<'static>> {
    portrait_lines(
        Portrait::new(fighter.species, fighter.form, mood, fighter.treat),
        tick,
    )
}

#[cfg(test)]
#[path = "ui_test.rs"]
mod ui_test;
