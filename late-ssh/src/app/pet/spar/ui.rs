//! Rendering for pet spars: the `LoungeCard` that plays the bout in chat,
//! both pets on the rug.

use chrono::{DateTime, Utc};
use late_core::models::pet::PetMood;
use late_core::models::pet_spar::{SparCorner, SparStake};
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

use crate::app::chat::news::state::{CardForm, card_form};
use crate::app::common::{primitives::thousands, text_layout, theme};
use crate::app::pet::spar::state::{
    BeatResult, CHEER_PERCENT, CHEER_PERCENT_CAP, Fighter, Finish, Opening, PAYOUT_TIMES, RUG_EDGE,
    STAKE_CHIPS, Scene, SparReplay, TitlePay, style_of, title_pays,
};
use crate::app::pet::spar::svc::{SparCard, defenses_label};
use crate::app::pet::ui::{Portrait, portrait_eyes, portrait_lines};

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

/// Render a pet spar's chat card in `width` columns, every row from the
/// card's left edge. Whole, it is seven rows: what it is for and where it
/// stands, both pets where they meet, the rug with a name at each end, the
/// beat on screen (or who fights how, or how it ended, each with what the
/// challenger staked on a shot at the rug), and who backs whom with what
/// each corner is worth. A settled card posted thirty minutes ago is old
/// news and folds to two rows (`card_form`, the News card's clock, on this
/// card's `created`, so one playing again is whole until that ends): the
/// first, then both pets' eyes and how it ended.
pub(crate) fn lounge_card_lines(
    card: &SparCard,
    width: usize,
    now_utc: DateTime<Utc>,
) -> Vec<Line<'static>> {
    let scene = card.scene(now_utc).coarse();

    // What it is for, then where it stands.
    let (status, status_style) = match scene {
        // The weigh-in has run out and the roll is on its way.
        Scene::WeighIn { secs_left: 0 } => ("the bell!".to_string(), ok()),
        Scene::WeighIn { secs_left } => (format!("weigh-in {secs_left}s"), ok()),
        Scene::Live { shown, .. } => (format!("beat {shown}"), ok()),
        Scene::Settled { replay } => (settled_label(card, replay), glow()),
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

    let mut lines = vec![header];
    match (scene, card_form(card.created, now_utc)) {
        (Scene::Settled { replay }, CardForm::Folded) => {
            lines.push(folded_row(card, scene, replay, width));
        }
        (Scene::Settled { .. }, CardForm::Fresh)
        | (Scene::WeighIn { .. } | Scene::Live { .. }, CardForm::Fresh | CardForm::Folded) => {
            lines.extend(whole_rows(card, scene, width));
        }
    }
    lines
}

/// A folded card's row under its header: the row of each pet's drawing that
/// holds its eyes, as the bout left them, then how it ended.
fn folded_row(
    card: &SparCard,
    scene: Scene<'_>,
    replay: &SparReplay,
    width: usize,
) -> Line<'static> {
    let (mood_a, mood_d) = corner_moods(scene);
    let shown = scene.shown();
    let eyes = |corner: SparCorner, mood: PetMood, tick: usize| {
        let fighter = card.bout.fighter(corner);
        portrait_eyes(
            Portrait::new(fighter.species, fighter.form, mood, fighter.treat),
            tick,
        )
    };
    Line::from(text_layout::clip_spans(
        vec![
            eyes(SparCorner::Challenger, mood_a, shown * 7),
            Span::raw("  "),
            eyes(SparCorner::Defender, mood_d, shown * 7 + 3),
            Span::raw("  "),
            Span::styled(
                format!("{}{}", replay.summary, challenger_stake_note(card, scene)),
                ok(),
            ),
        ],
        width,
    ))
}

/// A whole card's rows under its header: the pets on the rug, the beat on
/// screen, and the keys or who backs whom.
fn whole_rows(card: &SparCard, scene: Scene<'_>, width: usize) -> Vec<Line<'static>> {
    let (a, d) = (
        card.bout.fighter(SparCorner::Challenger),
        card.bout.fighter(SparCorner::Defender),
    );

    // The beat on screen, or what there is to know before and after, the
    // challenger's own stake last.
    let (text, text_style) = match scene {
        Scene::WeighIn { .. } => (
            format!(
                "{} vs {}{}{}",
                fighter_tags(a),
                fighter_tags(d),
                style_edge(a, d),
                challenger_stake_note(card, scene)
            ),
            Style::default().fg(theme::TEXT()),
        ),
        Scene::Live { replay, shown } => (
            format!("{shown}. {}", replay.beats[shown - 1].line),
            Style::default().fg(theme::TEXT()),
        ),
        Scene::Settled { replay } => (
            format!("{}{}", replay.summary, challenger_stake_note(card, scene)),
            ok(),
        ),
    };
    let text = Line::from(Span::styled(
        text_layout::ellipsize(&text, width),
        text_style,
    ));

    // While the room picks: the keys first, each with what that corner is
    // worth, then the stake and what it wins, then who stands where, which
    // is what a narrow card cuts. After the bell: who backs whom.
    let key = |k: &'static str| Span::styled(k, Style::default().fg(theme::AMBER_DIM()));
    let mut footer = Vec::new();
    match scene {
        Scene::WeighIn { .. } => {
            let crowd = card.crowd_in(scene);
            footer.extend([
                Span::styled("j/k, then ", faint()),
                key("1"),
                Span::styled(format!(" {}", a.name), faint()),
                Span::styled(worth_label(crowd.challenger), ok()),
                Span::styled(" · ", faint()),
                key("2"),
                Span::styled(format!(" {}", d.name), faint()),
                Span::styled(worth_label(crowd.defender), ok()),
                Span::styled(
                    format!(
                        " · bet {} to win {} · ",
                        thousands(STAKE_CHIPS),
                        thousands(STAKE_CHIPS * PAYOUT_TIMES)
                    ),
                    faint(),
                ),
            ]);
            footer.extend(backer_spans(card, scene));
        }
        Scene::Live { .. } => footer.extend(backer_spans(card, scene)),
        Scene::Settled { replay } => {
            footer.extend(backer_spans(card, scene));
            if let Some(cheers) = cheers_label(replay) {
                footer.extend([Span::styled(" · ", faint()), Span::styled(cheers, ok())]);
            }
            footer.extend([
                Span::styled(" · ", faint()),
                key("Enter"),
                Span::styled(" replay", faint()),
            ]);
        }
    }
    let footer = Line::from(text_layout::clip_spans(footer, width));

    let mut lines = card_stage(card, scene, width);
    lines.extend([text, footer]);
    lines
}

/// The pets where they meet and the rug under them, a name at each end of
/// it and a crown after the one that holds the rug: a pet pushed off stands
/// over its own name. The challenger's name starts the row, level with the
/// rows around it. A step is as many columns as `width` leaves room for, up
/// to `STEP_COLS`.
fn card_stage(card: &SparCard, scene: Scene<'_>, width: usize) -> Vec<Line<'static>> {
    let (a, d) = (
        card.bout.fighter(SparCorner::Challenger),
        card.bout.fighter(SparCorner::Defender),
    );
    let shown = scene.shown();
    let holder = card.holder_in(scene);
    // Where the pets meet: where the beat on screen left them, and before
    // the first, where a spar for this stake opens.
    let rug = match scene.beat() {
        Some(beat) => beat.rug,
        None => Opening::of(card.stake).rug(),
    };
    let label_a = match holder == Some(a.user_id) {
        true => format!("{} 👑", a.name),
        false => a.name.clone(),
    };
    let label_d = match holder == Some(d.user_id) {
        true => format!("{} 👑", d.name),
        false => d.name.clone(),
    };
    // Room for a crown after either name whoever wears it, so the rug
    // does not move when the crown does.
    let name_a = text_layout::width(&a.name) as i32 + CROWN_COLS;
    let name_d = text_layout::width(&d.name) as i32 + CROWN_COLS;
    // What is needed past each end of the rug: the name, or a pet a step
    // off.
    let fits = |step: &i32| {
        let needed = (name_a + 1).max(*step) + rug_half(*step) * 2 + (name_d + 1).max(*step);
        needed <= width as i32
    };
    let step = (1..=STEP_COLS).rev().find(fits).unwrap_or(1);
    let half = rug_half(step);
    let rug_start = (name_a + 1).max(step);
    let center = rug_start + half;

    let meet = center + i32::from(rug) * step;
    let x_a = (meet - 1 - PET_COLS) as usize;
    let (mood_a, mood_d) = corner_moods(scene);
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

    // The name, then blanks up to the rug.
    let gap = rug_start as usize - text_layout::width(&label_a);
    let mut floor = vec![Span::styled(
        format!("{label_a}{}", " ".repeat(gap)),
        glow(),
    )];
    floor.extend(rug_floor(scene, rug, step));
    floor.push(Span::styled(format!(" {label_d}"), glow()));
    lines.push(Line::from(text_layout::clip_spans(floor, width)));
    lines
}

/// The rug under the pets, a step `step` columns: its two ends in brackets,
/// a spot for each of the five places on it the pets can meet, and over one
/// of them (or a step past the last, when a pet is off) the marker of where
/// they meet now (`rug`), pointing the way the last push went.
fn rug_floor(scene: Scene<'_>, rug: i8, step: i32) -> Vec<Span<'static>> {
    let half = rug_half(step);
    let marker = match scene.beat().and_then(|beat| beat.result.by()) {
        Some(SparCorner::Challenger) => "▶",
        Some(SparCorner::Defender) => "◀",
        None => "◆",
    };
    let meet = half + i32::from(rug) * step;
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

fn stake_title(stake: SparStake) -> &'static str {
    match stake {
        SparStake::Friendly => "🥊 pet spar",
        SparStake::Claim | SparStake::Title => "🥊 rug bout",
    }
}

/// What the spar is fought for, as it stood before the first beat.
fn stake_label(card: &SparCard) -> String {
    let d = card.bout.fighter(SparCorner::Defender);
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
fn settled_label(card: &SparCard, replay: &SparReplay) -> String {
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
/// ` · Mochi's style has the edge`. Nothing between two of one style, or
/// when either pet has none.
fn style_edge(a: &Fighter, d: &Fighter) -> String {
    match (a.style(), d.style()) {
        (Some(ours), Some(theirs)) if ours.beats() == theirs => {
            format!(" · {}'s style has the edge", a.name)
        }
        (Some(ours), Some(theirs)) if theirs.beats() == ours => {
            format!(" · {}'s style has the edge", d.name)
        }
        (Some(_), Some(_)) | (Some(_), None) | (None, Some(_)) | (None, None) => String::new(),
    }
}

/// What the challenger put on their own pet for a shot at the rug, said
/// after a row's text: ` · Mochi staked 1,000 chips` while the room picks,
/// and once settled what it came to, ` · Mochi wins 2,000 chips` or
/// ` · Stout earns 250 chips`. Nothing for a bout with no such stake.
fn challenger_stake_note(card: &SparCard, scene: Scene<'_>) -> String {
    let name = |corner: SparCorner| card.bout.fighter(corner).name.as_str();
    match (card.challenger_stake, scene) {
        (0, _) | (_, Scene::Live { .. }) => String::new(),
        (stake, Scene::WeighIn { .. }) => format!(
            " · {} staked {} chips",
            name(SparCorner::Challenger),
            thousands(stake)
        ),
        (stake, Scene::Settled { replay }) => match title_pays(stake, replay.finish.winner()) {
            TitlePay::Challenger(back) => format!(
                " · {} wins {} chips",
                name(SparCorner::Challenger),
                thousands(back)
            ),
            TitlePay::Holder(cut) => format!(
                " · {} earns {} chips",
                name(SparCorner::Defender),
                thousands(cut)
            ),
        },
    }
}

/// How a pet fights today: `bookish (brace)`, the title its treat gave it
/// and the stance that favors, or `not fed (no style)`, then `, restless`
/// for a pet nobody played with.
fn fighter_tags(fighter: &Fighter) -> String {
    let style = match fighter.treat {
        Some(kind) => format!(
            "{} ({})",
            kind.title().trim_start_matches("the "),
            style_of(kind).label()
        ),
        None => "not fed (no style)".to_string(),
    };
    match fighter.restless {
        true => format!("{style}, restless"),
        false => style,
    }
}

/// ` (+4%)`: what a corner is worth to its pet, said by the pet's name.
/// Nothing for a corner nobody stands in.
fn worth_label(percent: u8) -> String {
    match percent {
        0 => String::new(),
        CHEER_PERCENT_CAP => format!(" (+{percent}%, full)"),
        _ => format!(" (+{percent}%)"),
    }
}

/// `cheers won Mochi 2 beats and Stout 1 beat`: the beats each corner
/// cheered its pet through, for a settled card. Nothing when no corner
/// won one.
fn cheers_label(replay: &SparReplay) -> Option<String> {
    let won: Vec<String> = SparCorner::ALL
        .into_iter()
        .filter_map(|corner| {
            let name = &replay.fighter(corner).name;
            match replay.cheered_beats(corner) {
                0 => None,
                1 => Some(format!("{name} 1 beat")),
                beats => Some(format!("{name} {beats} beats")),
            }
        })
        .collect();
    match won.is_empty() {
        true => None,
        false => Some(format!("cheers won {}", won.join(" and "))),
    }
}

/// Who backs which pet. While the room picks, the names by their pet, or
/// what a backer is worth when there is none yet; from the first beat,
/// what each corner was worth at the bell too; once settled, who picked
/// the winner and what they won, or on a draw whose stake came back.
fn backer_spans(card: &SparCard, scene: Scene<'_>) -> Vec<Span<'static>> {
    let names = |corner: SparCorner| card.corner_names(corner).join(", ");
    let crowd = card.crowd_in(scene);
    let (lead, nobody) = match scene {
        Scene::WeighIn { .. } => ("", format!("each backer: +{CHEER_PERCENT}% on tied beats")),
        Scene::Live { .. } => ("backing ", "nobody picked a side".to_string()),
        Scene::Settled { replay } => match replay.finish.winner() {
            Some(winner) => {
                let picked = names(winner);
                return match picked.is_empty() {
                    true => vec![Span::styled("nobody picked the winner", faint())],
                    false => vec![
                        Span::styled(
                            format!("won {} chips: ", thousands(STAKE_CHIPS * PAYOUT_TIMES)),
                            faint(),
                        ),
                        Span::styled(picked, ok()),
                    ],
                };
            }
            None => ("stake back: ", "nobody picked a side".to_string()),
        },
    };
    let side = |corner: SparCorner| {
        let names = names(corner);
        // By the keys while the room picks, by the name from then on.
        let worth = match scene {
            Scene::WeighIn { .. } => String::new(),
            Scene::Live { .. } | Scene::Settled { .. } => worth_label(crowd.percent(corner)),
        };
        match names.is_empty() {
            true => Vec::new(),
            false => vec![
                Span::styled(
                    format!("{lead}{}{worth}: ", card.bout.fighter(corner).name),
                    faint(),
                ),
                Span::styled(names, dim()),
            ],
        }
    };
    let (left, right) = (side(SparCorner::Challenger), side(SparCorner::Defender));
    match (left.is_empty(), right.is_empty()) {
        (true, true) => vec![Span::styled(nobody, faint())],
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

/// How each pet looks in `scene`: the one that took the beat on screen is
/// proud, the other rattled, and a pet off the rug or beaten lies down.
fn corner_moods(scene: Scene<'_>) -> (PetMood, PetMood) {
    let by_corner = |by: SparCorner, winner: PetMood, loser: PetMood| match by {
        SparCorner::Challenger => (winner, loser),
        SparCorner::Defender => (loser, winner),
    };
    match scene {
        Scene::WeighIn { .. } => (PetMood::Idle, PetMood::Idle),
        Scene::Live { replay, shown } => match replay.beats[shown - 1].result {
            BeatResult::Locked => (PetMood::Idle, PetMood::Idle),
            BeatResult::Push { by, .. } | BeatResult::Saved { by } => {
                by_corner(by, PetMood::Proud, PetMood::Restless)
            }
            BeatResult::Off { by } => by_corner(by, PetMood::Proud, PetMood::Asleep),
        },
        Scene::Settled { replay } => match replay.finish {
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
