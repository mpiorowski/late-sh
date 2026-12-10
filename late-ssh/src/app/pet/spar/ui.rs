//! Rendering for pet spars: compact live-stepping `#lounge` `LoungeCard`s and
//! the animated replay/spectate modal (`draw_modal`).

use chrono::{DateTime, Utc};
use late_core::models::pet::PetMood;
use ratatui::{
    Frame,
    layout::{Constraint, Flex, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};

use crate::app::common::{text_layout, theme};
use crate::app::pet::spar::card::SparModal;
use crate::app::pet::spar::state::{Corner, Fighter, MAX_SPIRIT, TypeEdge};
use crate::app::pet::spar::svc::SparCard;
use crate::app::pet::ui::{Portrait, portrait_lines};

const MODAL_WIDTH: u16 = 78;
const MODAL_HEIGHT: u16 = 21;

/// Render a pet spar's `#lounge` card in `width` columns.
/// While live, shows the two 8×3 ASCII pets facing off with current spirit
/// hearts and the active beat text; once settled, shows the final result,
/// King of the Rug streak, cheers, and `[Enter]` hint.
pub(crate) fn lounge_card_lines(
    card: &SparCard,
    width: usize,
    now_utc: DateTime<Utc>,
) -> Vec<Line<'static>> {
    let replay = &card.replay;
    let shown = replay.shown_beats(card.created, now_utc);
    let live = shown < replay.beats.len();
    let (sa, sb) = replay.spirit_at(shown);

    let amber = Style::default()
        .fg(theme::AMBER())
        .add_modifier(Modifier::BOLD);
    let glow = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);
    let dim = Style::default().fg(theme::TEXT_DIM());
    let faint = Style::default().fg(theme::TEXT_FAINT());
    let ok = Style::default().fg(theme::SUCCESS());

    let mut rows = Vec::with_capacity(8);

    // Header row.
    let status = if live {
        if shown == 0 {
            "LIVE · starting!".to_string()
        } else {
            format!("LIVE · beat {shown}/{}", replay.beats.len())
        }
    } else if replay.rug_streak >= 2 {
        format!(
            "👑 {} on a {}-win rug streak",
            winner_name(replay),
            replay.rug_streak
        )
    } else {
        format!("finished in {} beats", replay.beats.len())
    };
    rows.push(Line::from(text_layout::clip_spans(
        vec![
            Span::styled("⚔ pet spar · ", amber),
            Span::styled(
                format!(
                    "{} ({})",
                    replay.challenger.name,
                    replay.challenger.type_label()
                ),
                glow,
            ),
            Span::styled(" vs ", faint),
            Span::styled(
                format!(
                    "{} ({})",
                    replay.defender.name,
                    replay.defender.type_label()
                ),
                glow,
            ),
            Span::styled(" · ", faint),
            Span::styled(status, if live { ok } else { dim }),
        ],
        width,
    )));

    // Two ASCII pets side-by-side when there is room.
    if width >= 34 {
        let active_beat = shown.checked_sub(1).and_then(|i| replay.beats.get(i));
        let (mood_a, mood_b) = corner_moods(sa, sb, active_beat.map(|b| b.actor), live);
        let art_a = fighter_art(&replay.challenger, mood_a, shown * 7);
        let art_b = fighter_art(&replay.defender, mood_b, shown * 7 + 3);
        let middle = match active_beat {
            Some(beat) if live => match beat.actor {
                Corner::Challenger => format!(" ── {} ──▶ ", beat.mv.label()),
                Corner::Defender => format!(" ◀── {} ── ", beat.mv.label()),
            },
            _ if !live => "     ✦     ".to_string(),
            _ => "    vs     ".to_string(),
        };
        let pad_mid = format!("{middle:^15}");
        for row_idx in 0..3 {
            let mut spans = vec![Span::raw("  ")];
            spans.extend(art_a[row_idx].spans.clone());
            let mid_text = if row_idx == 1 {
                pad_mid.clone()
            } else {
                " ".repeat(15)
            };
            spans.push(Span::styled(mid_text, if live { amber } else { faint }));
            spans.extend(art_b[row_idx].spans.clone());
            rows.push(Line::from(text_layout::clip_spans(spans, width)));
        }
    }

    // Spirit bars row.
    rows.push(Line::from(text_layout::clip_spans(
        vec![
            Span::styled(format!("  {} ", replay.challenger.username), dim),
            Span::styled(spirit_bar(sa), spirit_style(sa)),
            Span::styled("   ", faint),
            Span::styled(format!("{} ", replay.defender.username), dim),
            Span::styled(spirit_bar(sb), spirit_style(sb)),
        ],
        width,
    )));

    // Active beat or final summary line.
    let action_text = if live {
        match shown.checked_sub(1).and_then(|i| replay.beats.get(i)) {
            Some(beat) => beat.line.clone(),
            None => format!(
                "{} and {} face off on the rug...",
                replay.challenger.name, replay.defender.name
            ),
        }
    } else {
        replay.summary.clone()
    };
    rows.push(Line::from(Span::styled(
        text_layout::ellipsize(&format!("  {action_text}"), width),
        if live {
            Style::default().fg(theme::TEXT())
        } else {
            ok
        },
    )));

    // Footer hints + cheers.
    let cheer_label = match card.cheers {
        0 => "no cheers yet".to_string(),
        1 => "1 cheer".to_string(),
        n => format!("{n} cheers"),
    };
    rows.push(Line::from(text_layout::clip_spans(
        vec![
            Span::styled("  ", faint),
            Span::styled(cheer_label, dim),
            Span::styled(" · ", faint),
            Span::styled("Enter", Style::default().fg(theme::AMBER_DIM())),
            Span::styled(if live { " watch" } else { " replay / cheer" }, faint),
            Span::styled(" · ", faint),
            Span::styled("/spar @user", faint),
        ],
        width,
    )));

    rows
}

/// Interactive animated modal opened by Enter or clicking a pet spar card.
pub(crate) fn draw_modal(
    frame: &mut Frame,
    area: Rect,
    modal: &SparModal,
    wall_tick: usize,
    now_utc: DateTime<Utc>,
) {
    let width = MODAL_WIDTH.min(area.width);
    let height = MODAL_HEIGHT.min(area.height);
    let popup = centered_rect(width, height, area);
    frame.render_widget(Clear, popup);

    let replay = &modal.card.replay;
    let shown = modal.shown_beats(now_utc);
    let total = replay.beats.len();
    let live = shown < total;
    let (sa, sb) = replay.spirit_at(shown);

    let title = format!(" ⚔ {} vs {} ", replay.challenger.name, replay.defender.name);
    let block = Block::default()
        .title(title)
        .title_style(
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()))
        .style(Style::default().bg(theme::BG_CANVAS()));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let sections = Layout::vertical([
        Constraint::Length(1), // types & rug streak
        Constraint::Length(1), // spacer
        Constraint::Length(5), // animated arena stage
        Constraint::Length(1), // spirit bars
        Constraint::Length(1), // spacer
        Constraint::Min(4),    // beat log
        Constraint::Length(1), // notice / cheers
        Constraint::Length(1), // key hints
    ])
    .split(inner);

    let dim = Style::default().fg(theme::TEXT_DIM());
    let faint = Style::default().fg(theme::TEXT_FAINT());
    let amber = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);

    // Row 0: Matchup types & rug streak.
    let mut header = vec![
        Span::styled(
            format!(
                "{} ({} · bond {})",
                replay.challenger.username,
                replay.challenger.type_label(),
                replay.challenger.bond_days
            ),
            dim,
        ),
        Span::styled("  vs  ", faint),
        Span::styled(
            format!(
                "{} ({} · bond {})",
                replay.defender.username,
                replay.defender.type_label(),
                replay.defender.bond_days
            ),
            dim,
        ),
    ];
    if !live && replay.rug_streak >= 2 {
        header.push(Span::styled("  ·  ", faint));
        header.push(Span::styled(
            format!("👑 {}-win rug streak", replay.rug_streak),
            amber,
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(header).centered()), sections[0]);

    // Row 2: Animated arena stage (two 8x3 pets lunging toward center on active beats!).
    let active_beat = shown.checked_sub(1).and_then(|i| replay.beats.get(i));
    let (mood_a, mood_b) = corner_moods(sa, sb, active_beat.map(|b| b.actor), live);
    let art_a = fighter_art(&replay.challenger, mood_a, wall_tick);
    let art_b = fighter_art(&replay.defender, mood_b, wall_tick + 5);

    let lunge = if live {
        ((wall_tick / 3) % 4) as u16
    } else {
        0
    };
    let (shift_a, shift_b) = match active_beat.map(|b| b.actor) {
        Some(Corner::Challenger) if live => (lunge, 0),
        Some(Corner::Defender) if live => (0, lunge),
        _ => (0, 0),
    };
    let stage = sections[2];
    let left_x = stage.x + 8 + shift_a;
    let right_x = stage.right().saturating_sub(16 + shift_b);
    let pet_y = stage.y + 1;
    if right_x > left_x + 9 {
        frame.render_widget(Paragraph::new(art_a), Rect::new(left_x, pet_y, 8, 3));
        frame.render_widget(Paragraph::new(art_b), Rect::new(right_x, pet_y, 8, 3));
        // Center move callout.
        let center_label = match active_beat {
            Some(beat) if live => match beat.edge {
                TypeEdge::Super => format!("✦ {}! ✦", beat.mv.label()),
                _ => format!("~ {} ~", beat.mv.label()),
            },
            _ if !live => match replay.winner {
                Some(_) => format!("★ {} wins! ★", winner_name(replay)),
                None => "zzZ draw Zzz".to_string(),
            },
            _ => "ready...".to_string(),
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(center_label, amber)).centered()),
            Rect::new(stage.x, pet_y + 1, stage.width, 1),
        );
    }

    // Row 3: Spirit bars.
    let spirit_line = Line::from(vec![
        Span::styled(format!("{} ", replay.challenger.name), amber),
        Span::styled(spirit_bar(sa), spirit_style(sa)),
        Span::styled(format!(" {sa}/{MAX_SPIRIT}      "), faint),
        Span::styled(format!("{} ", replay.defender.name), amber),
        Span::styled(spirit_bar(sb), spirit_style(sb)),
        Span::styled(format!(" {sb}/{MAX_SPIRIT}"), faint),
    ])
    .centered();
    frame.render_widget(Paragraph::new(spirit_line), sections[3]);

    // Row 5: Beat log (newest beats shown up to `shown`).
    let log_height = usize::from(sections[5].height);
    let shown_slice = &replay.beats[..shown.min(total)];
    let start = shown_slice.len().saturating_sub(log_height);
    let mut log_lines: Vec<Line<'static>> = shown_slice[start..]
        .iter()
        .map(|beat| {
            let style = if beat.clutch {
                amber
            } else if beat.dodged {
                dim
            } else {
                Style::default().fg(theme::TEXT())
            };
            Line::from(vec![
                Span::styled(format!("  {}. ", beat.turn), faint),
                Span::styled(
                    text_layout::ellipsize(&beat.line, usize::from(inner.width).saturating_sub(6)),
                    style,
                ),
            ])
        })
        .collect();
    if log_lines.is_empty() {
        log_lines.push(Line::from(Span::styled(
            "  The two pets size each other up on the rug...",
            dim,
        )));
    } else if !live && log_lines.len() < log_height {
        log_lines.push(Line::from(Span::styled(
            format!("  ✦ {}", replay.summary),
            Style::default().fg(theme::SUCCESS()),
        )));
    }
    frame.render_widget(Paragraph::new(log_lines), sections[5]);

    // Row 6: Cheers & notice.
    let info = match &modal.notice {
        Some(notice) => Line::from(Span::styled(notice.clone(), amber)).centered(),
        None => Line::from(Span::styled(
            format!("♥ {} cheer(s)", modal.card.cheers),
            dim,
        ))
        .centered(),
    };
    frame.render_widget(Paragraph::new(info), sections[6]);

    // Row 7: Key hints.
    let key = |k: &'static str| {
        Span::styled(
            k,
            Style::default()
                .fg(theme::AMBER_DIM())
                .add_modifier(Modifier::BOLD),
        )
    };
    let mut keys = vec![
        key("c"),
        Span::styled(" cheer", dim),
        Span::styled(" · ", faint),
        key("r"),
        Span::styled(" replay", dim),
    ];
    if replay.winning_fighter().is_some() {
        keys.extend([
            Span::styled(" · ", faint),
            key("s"),
            Span::styled(" spar winner", dim),
        ]);
    }
    keys.extend([
        Span::styled(" · ", faint),
        key("q"),
        Span::styled(" close", dim),
    ]);
    frame.render_widget(Paragraph::new(Line::from(keys).centered()), sections[7]);
}

fn winner_name(replay: &crate::app::pet::spar::state::SparReplay) -> &str {
    match replay.winning_fighter() {
        Some(f) => &f.name,
        None => "draw",
    }
}

fn corner_moods(sa: u8, sb: u8, actor: Option<Corner>, live: bool) -> (PetMood, PetMood) {
    if !live {
        return match sa.cmp(&sb) {
            std::cmp::Ordering::Greater => (PetMood::Proud, PetMood::Asleep),
            std::cmp::Ordering::Less => (PetMood::Asleep, PetMood::Proud),
            std::cmp::Ordering::Equal => (PetMood::Asleep, PetMood::Asleep),
        };
    }
    match actor {
        Some(Corner::Challenger) => (PetMood::Proud, PetMood::Restless),
        Some(Corner::Defender) => (PetMood::Restless, PetMood::Proud),
        None => (PetMood::Idle, PetMood::Idle),
    }
}

fn fighter_art(fighter: &Fighter, mood: PetMood, tick: usize) -> Vec<Line<'static>> {
    portrait_lines(
        Portrait::new(
            fighter.species,
            fighter.form,
            mood,
            fighter.treat,
            &fighter.tricks,
        ),
        tick,
    )
}

fn spirit_bar(spirit: u8) -> String {
    let filled = (usize::from(spirit) + 1) / 2;
    let total = usize::from(MAX_SPIRIT) / 2;
    format!(
        "{}{}",
        "♥".repeat(filled),
        "◦".repeat(total.saturating_sub(filled))
    )
}

fn spirit_style(spirit: u8) -> Style {
    if spirit == 0 {
        Style::default().fg(theme::TEXT_FAINT())
    } else if spirit <= 4 {
        Style::default().fg(theme::AMBER())
    } else {
        Style::default().fg(theme::SUCCESS())
    }
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let vertical = Layout::vertical([Constraint::Length(height.min(area.height))])
        .flex(Flex::Center)
        .split(area);
    let horizontal = Layout::horizontal([Constraint::Length(width.min(area.width))])
        .flex(Flex::Center)
        .split(vertical[0]);
    horizontal[0]
}
