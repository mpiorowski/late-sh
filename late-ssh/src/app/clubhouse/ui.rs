//! Clubhouse renderer: the tavern viewport (camera-follow over the floor
//! plan, the live shared crowd, animated fire/jukebox/dog/candles, proximity
//! popovers) with the #lounge composer pinned to the bottom of the screen.
//! There is no chat panel: fresh #lounge messages render as speech bubbles
//! over their author's head, emotes play on avatars, and arrivals slip in at
//! the door. Dwarf Fortress vibes, single-width glyphs only: walking people
//! are 3-row stick figures (`o` head, `/|\` arms, `Λ` legs; you get an `@`),
//! a seated user is an `o` perched on their stool, and the dog is a pocket
//! `(ᴥ)` with a wagging tail that trots on the clock (`crowd::dog_at`). A
//! patron's own pet, when it is out, is one letter at their heel (`c` cat,
//! `d` dog, `b` bird).

use crate::app::common::text_layout;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Margin, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};
use std::collections::HashMap;
use uuid::Uuid;

use crate::app::arcade::week::Week;
use crate::app::common::primitives::Screen;
use crate::app::common::theme;
use crate::app::common::username_effect::{NameStyle, ResolvedName, char_color};
use late_core::api_types::NowPlaying;
use late_core::models::chat_message::ChatMessage;
use late_core::models::daily_rung::rung_for;
use late_core::models::drinks::{DRUNK_LABEL_MIN_LEVEL, DRUNK_MAX_LEVEL};
use late_core::models::user::{RADIO_SLOTS, RadioStation};

use late_core::models::pet::PetSpecies;
use late_core::models::presence::Emote;

use super::crowd::{Patron, Placement};
use super::map;
use super::state::{BannerLine, BoardStop, ClubhouseHit, State, TableStop, TourRoute, Tutorial};
use crate::app::lobby::daily::pool_ui;

const LABEL_MAX: usize = 10;
const FIRE_CHARS: [char; 6] = ['(', ')', '~', '^', '*', '\''];
const EQ_CHARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
/// Phosphor pixels for the arcade cabinet's attract mode.
const SCREEN_CHARS: [char; 4] = ['▀', '▄', '·', ' '];
/// How long a #lounge message floats over its author's head.
const BUBBLE_MS: i64 = 10_000;
/// Bubble width tiers: short quips stay cozy, longer messages (a bartender
/// answer, a pasted sentence) widen before they truncate.
const BUBBLE_WIDTHS: [usize; 3] = [28, 36, 44];
const BUBBLE_MAX_LINES: usize = 3;

pub(crate) struct ClubhouseView<'a> {
    pub state: &'a State,
    pub own_username: &'a str,
    /// Resolved 24h username-effect styles; painted over name labels.
    pub name_flair: &'a std::collections::HashMap<Uuid, ResolvedName>,
    pub now_playing: Option<&'a NowPlaying>,
    /// The #lounge tail, for speech bubbles.
    pub lounge_messages: &'a [ChatMessage],
    /// Staff bot ids so their #lounge lines can bubble over their sprites.
    pub graybeard_user_id: Option<Uuid>,
    pub bot_user_id: Option<Uuid>,
    /// The shared composer block, pinned under the tavern. `None` only
    /// before the #lounge room id is known.
    pub composer: Option<crate::app::chat::ui::ComposerBlockView<'a>>,
    /// A chat overlay that lands here (requested on Home; commands are off
    /// in this composer). It owns input on this screen
    /// (`screen_composes_chat`), so it is drawn over the tavern.
    pub overlay: Option<&'a crate::app::common::overlay::Overlay>,
}

pub(crate) fn draw(frame: &mut Frame, area: Rect, view: ClubhouseView<'_>) {
    let Some(composer) = &view.composer else {
        draw_tavern(frame, area, &view);
        return;
    };
    // The composer footer keeps the compact height the dashboard card uses:
    // one placeholder line while idle, growing with the draft while typing.
    let composer_text_width = area.width.saturating_sub(2).max(1) as usize;
    let composer_lines = crate::app::chat::ui::chat_composer_lines_for_height(
        composer.composer,
        composer_text_width,
    )
    .max(crate::app::chat::ui::composer_placeholder_lines(
        composer,
        composer_text_width,
    ));
    let composer_height = (composer_lines.min(4) as u16 + 2).min(area.height.saturating_sub(4));
    let layout =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(composer_height)]).split(area);

    draw_tavern(frame, layout[0], &view);
    crate::app::chat::ui::draw_composer_block(frame, layout[1], composer);
}

fn draw_tavern(frame: &mut Frame, area: Rect, view: &ClubhouseView<'_>) {
    let state = view.state;
    // No widget border: the room's own walls are the frame. The keybinds
    // live in the app frame title (`app_frame_title` in `render.rs`), so
    // the tavern gets every cell.
    let inner = area;
    if inner.width < 4 || inner.height < 4 {
        return;
    }

    let mut cells = styled_base_grid();
    animate(&mut cells, view);
    let (anchors, map_hits) = place_people(&mut cells, view);
    draw_door_events(&mut cells, view);
    draw_bubbles(&mut cells, view, &anchors);
    draw_pets(&mut cells, &state.crowd.people, state.own_user_id());

    // Camera: follow the player, clamped to the map; center when the
    // viewport is larger than the room.
    let vw = usize::from(inner.width);
    let vh = usize::from(inner.height);
    let map_w = usize::from(map::MAP_W);
    let map_h = usize::from(map::MAP_H);
    let cam_x = camera_origin(usize::from(state.player_x), vw, map_w);
    let cam_y = camera_origin(usize::from(state.player_y), vh, map_h);
    let pad_x = vw.saturating_sub(map_w) / 2;
    let pad_y = vh.saturating_sub(map_h) / 2;

    // Re-express the map-space clickable boxes in absolute terminal cells,
    // under the same camera transform the grid is drawn with, so a click can
    // be resolved back to a user (`State::hit_test`).
    let hits = map_hits
        .into_iter()
        .filter_map(|h| project_hit(h, inner, cam_x, cam_y, pad_x, pad_y))
        .collect();
    state.set_hit_layout(hits);

    let mut lines: Vec<Line> = Vec::with_capacity(vh);
    for _ in 0..pad_y {
        lines.push(Line::default());
    }
    for row in cells.iter().skip(cam_y).take(vh.saturating_sub(pad_y)) {
        let mut spans: Vec<Span> = Vec::new();
        if pad_x > 0 {
            spans.push(Span::raw(" ".repeat(pad_x)));
        }
        // Batch runs of same-styled cells into one span per run instead of
        // one heap string per cell; room floors are long same-style runs.
        let mut run = String::new();
        let mut run_style: Option<Style> = None;
        for (i, &(ch, style)) in row
            .iter()
            .skip(cam_x)
            .take(vw.saturating_sub(pad_x))
            .enumerate()
        {
            // A wide glyph's tail is not a character. When the camera cuts
            // between a glyph and its tail, the tail is the first cell of
            // the row and has to hold the column open as a blank instead.
            let ch = match (ch, i) {
                (WIDE_TAIL, 0) => ' ',
                (WIDE_TAIL, _) => continue,
                (ch, _) => ch,
            };
            match run_style {
                Some(current) if current == style => run.push(ch),
                Some(current) => {
                    spans.push(Span::styled(std::mem::take(&mut run), current));
                    run.push(ch);
                    run_style = Some(style);
                }
                None => {
                    run.push(ch);
                    run_style = Some(style);
                }
            }
        }
        if let Some(style) = run_style {
            spans.push(Span::styled(run, style));
        }
        lines.push(Line::from(spans));
    }
    frame.render_widget(Paragraph::new(lines), inner);

    draw_overlays(frame, inner, view);
    if let Some(overlay) = view.overlay {
        crate::app::common::overlay::draw_overlay(frame, inner, overlay);
    }
}

fn camera_origin(player: usize, viewport: usize, map_len: usize) -> usize {
    if viewport >= map_len {
        return 0;
    }
    player.saturating_sub(viewport / 2).min(map_len - viewport)
}

/// Project a map-space clickable box into absolute terminal cells using the
/// same camera pan/pad as the grid render. Boxes fully off the viewport drop
/// out; partly-visible ones are clamped to the visible edge.
fn project_hit(
    hit: ClubhouseHit,
    inner: Rect,
    cam_x: usize,
    cam_y: usize,
    pad_x: usize,
    pad_y: usize,
) -> Option<ClubhouseHit> {
    let vw = i64::from(inner.width);
    let vh = i64::from(inner.height);
    let col = |mx: u16| pad_x as i64 + i64::from(mx) - cam_x as i64;
    let row = |my: u16| pad_y as i64 + i64::from(my) - cam_y as i64;
    let (c0, c1, r0, r1) = (col(hit.x0), col(hit.x1), row(hit.y0), row(hit.y1));
    if c1 < 0 || c0 > vw - 1 || r1 < 0 || r0 > vh - 1 {
        return None;
    }
    let clamp_col = |c: i64| c.clamp(0, vw - 1) as u16;
    let clamp_row = |r: i64| r.clamp(0, vh - 1) as u16;
    Some(ClubhouseHit {
        user_id: hit.user_id,
        username: hit.username,
        x0: inner.x.saturating_add(clamp_col(c0)),
        y0: inner.y.saturating_add(clamp_row(r0)),
        x1: inner.x.saturating_add(clamp_col(c1)),
        y1: inner.y.saturating_add(clamp_row(r1)),
    })
}

type Cells = Vec<Vec<(char, Style)>>;

/// The second cell of a double-width glyph. The floor is one char per cell,
/// so a wide char (an emoji) takes its own cell plus this one; the
/// flush skips it, which keeps the rest of the row aligned to the walls.
const WIDE_TAIL: char = '\0';

fn styled_base_grid() -> Cells {
    map::grid()
        .iter()
        .enumerate()
        .map(|(y, row)| {
            row.iter()
                .enumerate()
                .map(|(x, &ch)| (ch, base_style(ch, x as u16, y as u16)))
                .collect()
        })
        .collect()
}

fn base_style(ch: char, x: u16, y: u16) -> Style {
    let dim = Style::default().fg(theme::TEXT_DIM());
    // The sign over the door.
    if y == 0 && !matches!(ch, '═' | '╔' | '╗') {
        return match ch {
            '☾' | '☽' => Style::default().fg(theme::AMBER_GLOW()),
            '╡' | '╞' => dim,
            _ => Style::default()
                .fg(theme::AMBER())
                .add_modifier(Modifier::BOLD),
        };
    }
    // The back-bar shelf: every bottle body gets its own liquor glint.
    if map::BACK_BAR.contains(x, y) {
        return match ch {
            '█' => Style::default().fg(hashed_color(x, y, BOTTLE_PALETTE)),
            _ => Style::default().fg(theme::TEXT_MUTED()),
        };
    }
    // The neon house sign burns over the north wall.
    if map::NEON_SIGN.contains(x, y) {
        return match ch {
            '╭' | '╮' | '╰' | '╯' | '─' | '│' => Style::default().fg(theme::ERROR()),
            _ => Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        };
    }
    // Moonlight in the windows.
    if map::WINDOWS.iter().any(|w| w.contains(x, y)) {
        return match ch {
            '☾' => Style::default().fg(theme::AMBER_GLOW()),
            '·' | '*' => Style::default().fg(theme::TEXT_MUTED()),
            _ => dim,
        };
    }
    // Interactive props wear red frames so they read as "walk up to me";
    // their names sit amber-bold in the art with the page digit glowing.
    let signpost_text = |ch: char| {
        if ch.is_ascii_digit() {
            Some(
                Style::default()
                    .fg(theme::AMBER_GLOW())
                    .add_modifier(Modifier::BOLD),
            )
        } else if ch.is_ascii_alphabetic() || ch == '·' {
            Some(
                Style::default()
                    .fg(theme::AMBER())
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            None
        }
    };
    if map::JUKEBOX.contains(x, y) {
        return match ch {
            '♪' => Style::default().fg(theme::AMBER_GLOW()),
            '[' | ']' | '·' | '▞' | '▚' | '○' => Style::default().fg(theme::TEXT_MUTED()),
            _ => signpost_text(ch).unwrap_or_else(|| Style::default().fg(theme::ERROR())),
        };
    }
    if map::ARCADE_SCREEN.contains(x, y) {
        return Style::default().fg(theme::SUCCESS());
    }
    if map::ARCADE.contains(x, y) {
        return match ch {
            '●' => Style::default().fg(theme::ERROR()),
            '┃' => Style::default().fg(theme::TEXT_BRIGHT()),
            '╭' | '╮' | '╰' | '╯' | '─' | '│' => dim,
            _ => signpost_text(ch).unwrap_or_else(|| Style::default().fg(theme::ERROR())),
        };
    }
    if map::DOORS.contains(x, y) {
        if x == map::DOORS.x0 || x == map::DOORS.x1 || matches!(ch, '╭' | '╮' | '╰' | '╯' | '─')
        {
            return Style::default().fg(theme::ERROR());
        }
        return match ch {
            '○' => Style::default().fg(theme::AMBER_GLOW()),
            '║' => Style::default().fg(theme::AMBER()),
            '│' | '▒' => Style::default().fg(theme::AMBER_DIM()),
            _ => signpost_text(ch).unwrap_or(dim),
        };
    }
    if map::POKER_TABLE.contains(x, y) {
        return match ch {
            '▒' => Style::default().fg(theme::SUCCESS()),
            '♥' | '♦' => Style::default().fg(theme::ERROR()),
            '♠' | '♣' => Style::default().fg(theme::TEXT_BRIGHT()),
            _ => signpost_text(ch).unwrap_or_else(|| Style::default().fg(theme::ERROR())),
        };
    }
    if map::POOL_TABLE.contains(x, y) {
        return match ch {
            '▒' => Style::default().fg(theme::SUCCESS()),
            // The pockets, and the two balls left loose on the cloth.
            '●' => Style::default().fg(theme::TEXT_DIM()),
            '◦' => Style::default().fg(theme::TEXT_BRIGHT()),
            _ => signpost_text(ch).unwrap_or_else(|| Style::default().fg(theme::AMBER_DIM())),
        };
    }
    if map::EASEL.contains(x, y) {
        // The title row is the ARTBOARD·5 signpost; the rest of the canvas
        // is paint splatter.
        if y == map::EASEL.y0 + 1
            && let Some(style) = signpost_text(ch)
        {
            return style;
        }
        return match ch {
            '·' | '~' | '°' | '*' => Style::default().fg(hashed_color(x, y, PAINT_PALETTE)),
            '╱' | '╲' => Style::default().fg(theme::TEXT_MUTED()),
            _ => Style::default().fg(theme::ERROR()),
        };
    }
    if map::BOOKSHELF.contains(x, y) {
        if x == map::BOOKSHELF.x0
            || x == map::BOOKSHELF.x1
            || matches!(ch, '╔' | '╗' | '╚' | '╝' | '╠' | '╣' | '═')
        {
            return Style::default().fg(theme::AMBER_DIM());
        }
        return Style::default().fg(hashed_color(x, y, BOOK_PALETTE));
    }
    if map::FIREPLACE.contains(x, y) {
        return match ch {
            '¡' => Style::default().fg(theme::AMBER_GLOW()),
            '▒' => Style::default().fg(theme::AMBER_DIM()),
            '█' | '▓' | '▄' | '▀' => Style::default().fg(theme::TEXT_MUTED()),
            '╔' | '╗' | '╚' | '╝' | '═' | '║' => {
                Style::default().fg(theme::TEXT_MUTED())
            }
            _ => Style::default().fg(theme::AMBER()),
        };
    }
    match ch {
        '║' | '═' | '╔' | '╗' | '╚' | '╝' | '╡' | '╞' => dim,
        '▔' | '▄' | '▀' => Style::default().fg(theme::AMBER_DIM()),
        '█' => Style::default().fg(theme::TEXT_MUTED()),
        '╥' => Style::default().fg(theme::AMBER()),
        '≡' | '·' => Style::default().fg(theme::AMBER_DIM()),
        '¡' | '!' => Style::default().fg(theme::AMBER_GLOW()),
        '╭' | '╮' | '╰' | '╯' | '─' | '│' | '┬' | '┴' => {
            Style::default().fg(theme::AMBER_DIM())
        }
        '▒' => Style::default().fg(theme::TEXT_FAINT()),
        '(' | ')' | '_' => dim,
        '▐' => Style::default().fg(theme::TEXT_MUTED()),
        '░' => Style::default().fg(theme::TEXT_FAINT()),
        '♣' => Style::default().fg(theme::SUCCESS()),
        '$' => Style::default().fg(theme::SUCCESS()),
        '[' | ']' => dim,
        _ if ch.is_ascii_alphabetic() => Style::default().fg(theme::AMBER_DIM()),
        _ => Style::default().fg(theme::TEXT_MUTED()),
    }
}

const BOTTLE_PALETTE: [fn() -> ratatui::style::Color; 5] = [
    theme::AMBER,
    theme::SUCCESS,
    theme::ERROR,
    theme::CHAT_AUTHOR,
    theme::TEXT_MUTED,
];
const PAINT_PALETTE: [fn() -> ratatui::style::Color; 5] = [
    theme::CHAT_AUTHOR,
    theme::SUCCESS,
    theme::AMBER,
    theme::MENTION,
    theme::ERROR,
];
const BOOK_PALETTE: [fn() -> ratatui::style::Color; 5] = [
    theme::CHAT_AUTHOR,
    theme::SUCCESS,
    theme::AMBER,
    theme::MENTION,
    theme::TEXT_MUTED,
];

/// A stable per-cell pick from a small palette, so the bottle shelf and the
/// easel's paint read as a colorful jumble without flickering per frame.
fn hashed_color(
    x: u16,
    y: u16,
    palette: [fn() -> ratatui::style::Color; 5],
) -> ratatui::style::Color {
    let h = mix(u64::from(x) * 31 + u64::from(y) * 131);
    palette[(h % palette.len() as u64) as usize]()
}

fn animate(cells: &mut Cells, view: &ClubhouseView<'_>) {
    let t = view.state.anim_tick;

    // Fire: flicker glyph and color per cell.
    for y in map::FIRE_CELLS.y0..=map::FIRE_CELLS.y1 {
        for x in map::FIRE_CELLS.x0..=map::FIRE_CELLS.x1 {
            let h = mix(u64::from(x) * 31 + u64::from(y) * 131 + t / 3);
            let ch = FIRE_CHARS[(h % FIRE_CHARS.len() as u64) as usize];
            let color = match h / 7 % 3 {
                0 => theme::ERROR(),
                1 => theme::AMBER_GLOW(),
                _ => theme::AMBER(),
            };
            set(cells, x, y, ch, Style::default().fg(color));
        }
    }

    // Candle flames breathe on the tables and the mantle.
    for &(x, y) in map::CANDLES.iter() {
        let h = mix(u64::from(x) * 31 + u64::from(y) * 131 + t / 6);
        let ch = if h.is_multiple_of(7) { '!' } else { '¡' };
        let color = if h.is_multiple_of(3) {
            theme::AMBER()
        } else {
            theme::AMBER_GLOW()
        };
        set(cells, x, y, ch, Style::default().fg(color));
    }

    // Jukebox equalizer: dances while something is playing, sleeps flat when
    // the stream is quiet.
    for x in map::JUKEBOX_EQ.x0..=map::JUKEBOX_EQ.x1 {
        let y = map::JUKEBOX_EQ.y0;
        if view.now_playing.is_some() {
            let h = mix(u64::from(x) * 97 + t / 2);
            let ch = EQ_CHARS[(h % EQ_CHARS.len() as u64) as usize];
            set(cells, x, y, ch, Style::default().fg(theme::AMBER_GLOW()));
        } else {
            set(cells, x, y, '▁', Style::default().fg(theme::TEXT_FAINT()));
        }
    }

    // Notes drift out of the jukebox, across the floor below it.
    if view.now_playing.is_some() {
        let (jx, jy) = (map::JUKEBOX.x0, map::JUKEBOX.y1);
        let phase = ((t / 5) % 6) as u16;
        put_if_floor(
            cells,
            jx + 1 + phase,
            jy + 1 + (phase % 2),
            '♪',
            theme::AMBER_GLOW(),
        );
        let phase2 = ((t / 5 + 3) % 6) as u16;
        put_if_floor(
            cells,
            jx + 8 + phase2,
            jy + 2 - (phase2 % 2),
            '♫',
            theme::AMBER(),
        );
    }

    // The arcade cabinet plays its attract mode to an empty room.
    for y in map::ARCADE_SCREEN.y0..=map::ARCADE_SCREEN.y1 {
        for x in map::ARCADE_SCREEN.x0..=map::ARCADE_SCREEN.x1 {
            let h = mix(u64::from(x) * 97 + u64::from(y) * 53 + t / 4);
            let ch = SCREEN_CHARS[(h % SCREEN_CHARS.len() as u64) as usize];
            let color = if h.is_multiple_of(5) {
                theme::TEXT_BRIGHT()
            } else {
                theme::SUCCESS()
            };
            set(cells, x, y, ch, Style::default().fg(color));
        }
    }

    // Stars twinkle in the window panes (the moon holds still).
    for window in map::WINDOWS.iter() {
        for y in window.y0..=window.y1 {
            for x in window.x0..=window.x1 {
                if !matches!(map::char_at(x, y), '·' | '*') {
                    continue;
                }
                let h = mix(u64::from(x) * 53 + u64::from(y) * 97 + t / 10);
                let (ch, color) = match h % 5 {
                    0 => ('*', theme::TEXT_BRIGHT()),
                    1 => (' ', theme::TEXT_FAINT()),
                    _ => ('·', theme::TEXT_MUTED()),
                };
                set(cells, x, y, ch, Style::default().fg(color));
            }
        }
    }

    // The neon sign shorts out for a frame now and then.
    if mix(t / 4).is_multiple_of(19) {
        for y in map::NEON_SIGN.y0..=map::NEON_SIGN.y1 {
            for x in map::NEON_SIGN.x0..=map::NEON_SIGN.x1 {
                let ch = map::char_at(x, y);
                if ch != ' ' {
                    set(cells, x, y, ch, Style::default().fg(theme::TEXT_FAINT()));
                }
            }
        }
    }

    // The door sign glows while someone is slipping in.
    if view.state.door_glow() {
        for x in map::DOOR_SIGN.x0..=map::DOOR_SIGN.x1 {
            let ch = map::char_at(x, map::DOOR_SIGN.y0);
            set(
                cells,
                x,
                map::DOOR_SIGN.y0,
                ch,
                Style::default()
                    .fg(theme::AMBER_GLOW())
                    .add_modifier(Modifier::BOLD),
            );
        }
    }

    // Once the tour has come home, the bar sign pulses until the newcomer
    // claims the hidden welcome pour: the only pointer at the treasure.
    if view.state.bar_glow() {
        let pulse = if (t / 8).is_multiple_of(2) {
            theme::AMBER_GLOW()
        } else {
            theme::AMBER()
        };
        let y = map::BAR_COUNTER.y1;
        for x in map::BAR_COUNTER.x0..=map::BAR_COUNTER.x1 {
            let ch = map::char_at(x, y);
            if ch != '█' && ch != ' ' {
                set(
                    cells,
                    x,
                    y,
                    ch,
                    Style::default().fg(pulse).add_modifier(Modifier::BOLD),
                );
            }
        }
    }

    // The dog: a pocket wanderer, `(ᴥ)` plus a wagging tail, drawn from the
    // crowd, whose dog runs on the wall clock so every session on every
    // replica sees the same trot. Napping slows the
    // tail and drifts a `z`; a fresh pet speeds it up, floats hearts, and
    // credits the petter.
    let dog = view.state.crowd.dog;
    let (dx, dy) = (dog.x, dog.y);
    let amber = Style::default().fg(theme::AMBER());
    let petted = view.state.crowd.dog_pet.as_ref();
    set(cells, dx.saturating_sub(1), dy, '(', amber);
    set(cells, dx, dy, 'ᴥ', amber);
    set(cells, dx + 1, dy, ')', amber);
    let wag = if petted.is_some() {
        2
    } else if dog.resting {
        16
    } else {
        5
    };
    let tail = if (t / wag).is_multiple_of(2) {
        '/'
    } else {
        '\\'
    };
    let tail_x = if dog.facing_left {
        dx + 2
    } else {
        dx.saturating_sub(2)
    };
    set(cells, tail_x, dy, tail, amber);
    if let Some((name, _)) = petted {
        let beat = ((t / 4) % 3) as u16;
        put_if_floor(
            cells,
            dx.saturating_sub(1) + beat,
            dy.saturating_sub(1),
            '♥',
            theme::ERROR(),
        );
        put_if_floor(
            cells,
            dx + 2,
            dy.saturating_sub(1) - (beat % 2),
            '♥',
            theme::ERROR(),
        );
        put_label(
            cells,
            dx,
            dy + 1,
            &format!("{} pets the dog", truncate_name(name)),
            Style::default().fg(theme::TEXT_FAINT()),
        );
    } else if dog.resting && (t / 40).is_multiple_of(3) {
        put_if_floor(
            cells,
            dx + 2,
            dy.saturating_sub(1),
            'z',
            theme::TEXT_FAINT(),
        );
    }
}

/// A 3-row stick figure standing on `(x, y)` (the feet cell). Degrades near
/// the top wall: torso needs one row of headroom, the head needs two.
fn draw_figure(cells: &mut Cells, x: u16, y: u16, head: char, style: Style) {
    set(cells, x, y, 'Λ', style);
    if y >= 2 {
        set(cells, x.saturating_sub(1), y - 1, '/', style);
        set(cells, x, y - 1, '|', style);
        set(cells, x + 1, y - 1, '\\', style);
    }
    if y >= 3 {
        set(cells, x, y - 2, head, style);
    }
}

/// A tipsy stick figure: the same 3-row build as [`draw_figure`], nudged to
/// read as unsteady the drunker the patron is. Buzzed (level 2) throws both
/// arms up in a loose "woo"; sloshed (level 3) slumps off-balance, one knee
/// buckling (`v` legs) and the head lolling onto a shoulder. Level 4 is
/// handled by [`draw_passed_out`], not here.
fn draw_drunk_figure(cells: &mut Cells, x: u16, y: u16, head: char, style: Style, level: u8) {
    let legs = if level >= 3 { 'v' } else { 'Λ' };
    set(cells, x, y, legs, style);
    if y >= 2 {
        // Buzzed throws both arms up; sloshed sags to a neutral, wobbly stance.
        let (left, right) = if level >= 3 { ('/', '\\') } else { ('\\', '/') };
        set(cells, x.saturating_sub(1), y - 1, left, style);
        set(cells, x, y - 1, '|', style);
        set(cells, x + 1, y - 1, right, style);
    }
    if y >= 3 {
        // Sloshed lolls the head onto a shoulder; buzzed keeps it upright.
        let head_x = if level >= 3 { x.saturating_sub(1) } else { x };
        set(cells, head_x, y - 2, head, style);
    }
}

/// A patron knocked out cold on the floor: an X-eyed head sprawled between
/// limp arms, with a little sleepy `z` drifting up. Drawn in place of the
/// upright stick figure once someone hits the top drunk level.
fn draw_passed_out(cells: &mut Cells, x: u16, y: u16, style: Style) {
    set(cells, x.saturating_sub(1), y, '_', style);
    set(cells, x, y, 'x', style);
    set(cells, x + 1, y, '_', style);
    if y >= 1 {
        set(
            cells,
            x,
            y - 1,
            'z',
            Style::default().fg(theme::TEXT_MUTED()),
        );
    }
}

/// True once a patron is at the top drunk bucket ("wasted") and should be
/// shown slumped/passed out rather than upright.
fn is_passed_out(drunk_level: u8) -> bool {
    drunk_level >= DRUNK_MAX_LEVEL
}

/// Where an occupant's head goes for a seat: perched above a stool, sunk
/// into an armchair.
fn seat_head_y(seat: &map::Seat) -> u16 {
    match seat.kind {
        map::SeatKind::Stool => seat.y - 1,
        map::SeatKind::Armchair => seat.y,
    }
}

/// Where speech bubbles anchor for each drawn person: the row just above
/// their name label, keyed by user id.
type BubbleAnchors = HashMap<Uuid, (u16, u16)>;

fn place_people(cells: &mut Cells, view: &ClubhouseView<'_>) -> (BubbleAnchors, Vec<ClubhouseHit>) {
    let state = view.state;
    let mut anchors: BubbleAnchors = HashMap::new();
    // Map-space clickable boxes, one per drawn person; the caller reprojects
    // them into terminal cells once the camera is known.
    let mut hits: Vec<ClubhouseHit> = Vec::new();

    // Staff first, so patrons' labels can never erase the bartender.
    let bartender_style = if state.bartender_online {
        Style::default()
            .fg(theme::ERROR())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme::TEXT_DIM())
    };
    let (bx, by) = map::BARTENDER;
    set(cells, bx, by, 'O', bartender_style);
    set(cells, bx - 1, by + 1, '/', bartender_style);
    set(cells, bx, by + 1, '|', bartender_style);
    set(cells, bx + 1, by + 1, '\\', bartender_style);
    put_label(cells, bx, by - 1, "bartender", bartender_style);
    // No bubble anchor for the bartender: his lines render as the pinned
    // banner in the top-left corner (`draw_bartender_banner`), out of the
    // way of patron bubbles at the busy bar.

    if state.graybeard_online {
        let seat = map::GRAYBEARD_SEAT;
        let style = Style::default().fg(theme::TEXT_MUTED());
        let head_y = seat_head_y(&seat);
        set(cells, seat.x, head_y, 'o', style);
        let label_y = seat.y + 2;
        put_label(cells, seat.x, label_y, "graybeard", style);
        if let Some(id) = view.graybeard_user_id {
            anchors.insert(id, (seat.x, head_y.saturating_sub(1)));
            let half = "graybeard".len() as u16 / 2;
            hits.push(ClubhouseHit {
                user_id: id,
                username: "graybeard".to_string(),
                x0: seat.x.saturating_sub(half),
                y0: head_y,
                x1: seat.x + half,
                y1: label_y,
            });
        }
    }

    if state.bot_online {
        let (x, y) = map::BOT_SPOT;
        let style = Style::default().fg(theme::TEXT_MUTED());
        draw_figure(cells, x, y, 'o', style);
        let label_y = y.saturating_sub(3).max(1);
        put_label(cells, x, label_y, "bot", style);
        if let Some(id) = view.bot_user_id {
            anchors.insert(id, (x, label_y.saturating_sub(1)));
            let half = "bot".len() as u16 / 2;
            hits.push(ClubhouseHit {
                user_id: id,
                username: "bot".to_string(),
                x0: x.saturating_sub(half),
                y0: label_y,
                x1: x + half,
                y1: y,
            });
        }
    }

    let own_id = state.own_user_id();
    for who in state.crowd.people.iter().filter(|p| p.user_id != own_id) {
        let style = Style::default().fg(occupant_color(who.user_id));
        let label_style = Style::default().fg(theme::TEXT_DIM());
        let (anchor, (x0, y0, x1, y1)) = draw_presence(
            cells,
            who.placement,
            'o',
            style,
            &who.username,
            label_style,
            view.name_flair.get(&who.user_id),
            who.drunk_level,
        );
        anchors.insert(who.user_id, anchor);
        hits.push(ClubhouseHit {
            user_id: who.user_id,
            username: who.username.clone(),
            x0,
            y0,
            x1,
            y1,
        });
        // A passed-out patron can't wave or dance.
        if !is_passed_out(who.drunk_level)
            && let Some(emote) = who.emote
        {
            draw_emote(cells, who.placement, emote, state.anim_tick, style);
        }
    }

    if view.state.crowd.door_overflow > 0 {
        put_label(
            cells,
            map::DOOR_LABEL.0,
            map::DOOR_LABEL.1,
            &format!("+{} at the door", view.state.crowd.door_overflow),
            Style::default().fg(theme::AMBER_DIM()),
        );
    }

    // You, last: always on top.
    let own_style = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);
    let own_label_style = Style::default()
        .fg(theme::TEXT_BRIGHT())
        .add_modifier(Modifier::BOLD);
    let own_placement = state
        .crowd
        .find(own_id)
        .map(|p| p.placement)
        .unwrap_or(Placement::Walking(state.player_x, state.player_y));
    let own_drunk_level = state.crowd.find(own_id).map(|p| p.drunk_level).unwrap_or(0);
    let (anchor, (x0, y0, x1, y1)) = draw_presence(
        cells,
        own_placement,
        '@',
        own_style,
        view.own_username,
        own_label_style,
        view.name_flair.get(&own_id),
        own_drunk_level,
    );
    anchors.insert(own_id, anchor);
    hits.push(ClubhouseHit {
        user_id: own_id,
        username: view.own_username.to_string(),
        x0,
        y0,
        x1,
        y1,
    });
    if !is_passed_out(own_drunk_level)
        && let Some(emote) = state.crowd.find(own_id).and_then(|p| p.emote)
    {
        draw_emote(cells, own_placement, emote, state.anim_tick, own_style);
    }

    (anchors, hits)
}

/// Draw one person at their placement and return their bubble anchor (the
/// row above their name label) plus a map-space clickable box `(x0, y0, x1,
/// y1)` spanning their figure and name label, for profile-on-click.
#[allow(clippy::too_many_arguments)]
fn draw_presence(
    cells: &mut Cells,
    placement: Placement,
    head: char,
    style: Style,
    username: &str,
    label_style: Style,
    flair: Option<&ResolvedName>,
    drunk_level: u8,
) -> ((u16, u16), (u16, u16, u16, u16)) {
    let passed_out = is_passed_out(drunk_level);
    let name_style = flair.and_then(|flair| flair.style);
    // A rented title trails the name here the way it does in chat. The floor
    // is a crowded character grid, so the title truncates to the same
    // `LABEL_MAX` the name does: a label is at most a name plus a title, never
    // wider.
    let label = clubhouse_label(username, flair);
    // The name label spans this many cells, centered on the avatar (matches
    // `put_label`), so the clickable box tracks the drawn label width.
    let label_w = text_layout::width(label.as_str()) as u16;
    let name_len = truncate_name(username).chars().count();
    let label_span = |center: u16| {
        let x0 = center.saturating_sub(label_w / 2);
        (x0, x0 + label_w.saturating_sub(1))
    };
    match placement {
        Placement::Seated(i) => {
            let seat = &map::SEATS[i.min(map::SEATS.len() - 1)];
            let head_y = seat_head_y(seat);
            // Slumped in the seat: X-eyed head in place of the usual glyph.
            // (Buzzed/sloshed patrons keep their head but wear the drunk name
            // badge; a seat has no body to throw a pose with.)
            let seat_head = if passed_out { 'x' } else { head };
            set(cells, seat.x, head_y, seat_head, style);
            let label_y = if seat.label_below {
                seat.y + 2
            } else {
                head_y.saturating_sub(1).max(1)
            };
            put_label_styled(
                cells,
                seat.x,
                label_y,
                &label,
                name_len,
                label_style,
                name_style,
            );
            let (lx0, lx1) = label_span(seat.x);
            let hit = (
                lx0.min(seat.x),
                head_y.min(label_y),
                lx1.max(seat.x),
                head_y.max(label_y),
            );
            let anchor = if seat.label_below {
                (seat.x, head_y.saturating_sub(1))
            } else {
                (seat.x, label_y.saturating_sub(1))
            };
            (anchor, hit)
        }
        Placement::Standing(_) | Placement::Door(_) | Placement::Walking(..) => {
            let (x, y) = placement.position();
            if passed_out {
                draw_passed_out(cells, x, y, style);
            } else if drunk_level >= DRUNK_LABEL_MIN_LEVEL {
                draw_drunk_figure(cells, x, y, head, style, drunk_level);
            } else {
                draw_figure(cells, x, y, head, style);
            }
            let label_y = y.saturating_sub(3).max(1);
            put_label_styled(cells, x, label_y, &label, name_len, label_style, name_style);
            let (lx0, lx1) = label_span(x);
            // Figure body is `x-1..=x+1`; the box unions it with the label.
            let hit = (lx0.min(x.saturating_sub(1)), label_y, lx1.max(x + 1), y);
            ((x, label_y.saturating_sub(1)), hit)
        }
    }
}

/// Two-frame emote animation on an avatar; walkers get full-body frames,
/// seated patrons get a marker beside the head.
fn draw_emote(cells: &mut Cells, placement: Placement, emote: Emote, tick: u64, style: Style) {
    let frame = (tick / 4).is_multiple_of(2);
    let note = Style::default().fg(theme::AMBER_GLOW());
    match placement {
        Placement::Seated(i) => {
            let seat = &map::SEATS[i.min(map::SEATS.len() - 1)];
            let head_y = seat_head_y(seat);
            match emote {
                Emote::Wave => {
                    let arm = if frame { '/' } else { '\'' };
                    set(cells, seat.x + 1, head_y, arm, style);
                }
                Emote::Dance => {
                    let (lx, rx) = (seat.x.saturating_sub(1), seat.x + 1);
                    let x = if frame { lx } else { rx };
                    set(cells, x, head_y, '♪', note.add_modifier(Modifier::BOLD));
                }
            }
        }
        Placement::Standing(_) | Placement::Door(_) | Placement::Walking(..) => {
            let (x, y) = placement.position();
            if y < 2 {
                return;
            }
            match emote {
                Emote::Wave => {
                    // The right arm swings up and down.
                    let (left, right) = if frame { ('─', '/') } else { ('/', '\\') };
                    set(cells, x.saturating_sub(1), y - 1, left, style);
                    set(cells, x + 1, y - 1, right, style);
                }
                Emote::Dance => {
                    // Arms flail, a note bounces side to side.
                    let (left, right) = if frame { ('\\', '/') } else { ('/', '\\') };
                    set(cells, x.saturating_sub(1), y - 1, left, style);
                    set(cells, x + 1, y - 1, right, style);
                    if y >= 3 {
                        let nx = if frame { x.saturating_sub(2) } else { x + 2 };
                        set(cells, nx, y - 2, '♪', note);
                    }
                }
            }
        }
    }
}

/// The pets at their patrons' heels: one glyph in the patron's own color,
/// two cells right of their feet (a seated patron's stool), so it walks
/// with a walker. Drawn last and only on free floor, a floor cell nothing
/// else drew on this frame: never over furniture, a wall, another patron,
/// the dog, a label or a speech bubble. Where the cell is taken, the pet
/// is not drawn. No collision, no seat, nothing to click.
fn draw_pets(cells: &mut Cells, people: &[Patron], own_id: Uuid) {
    for who in people {
        let Some(species) = who.pet else {
            continue;
        };
        let (x, y) = who.placement.position();
        let (x, y) = (x + 2, y);
        if !free_floor(cells, x, y) {
            continue;
        }
        let color = match who.user_id == own_id {
            true => theme::AMBER_GLOW(),
            false => occupant_color(who.user_id),
        };
        set(cells, x, y, pet_glyph(species), Style::default().fg(color));
    }
}

/// A pet at heel, one cell: the room's Dwarf Fortress letters.
fn pet_glyph(species: PetSpecies) -> char {
    match species {
        PetSpecies::Cat => 'c',
        PetSpecies::Dog => 'd',
        PetSpecies::Bird => 'b',
    }
}

/// A floor cell still exactly as the base grid drew it.
fn free_floor(cells: &Cells, x: u16, y: u16) -> bool {
    if x >= map::MAP_W || y >= map::MAP_H {
        return false;
    }
    let ch = map::char_at(x, y);
    matches!(ch, ' ' | '░') && cells[usize::from(y)][usize::from(x)] == (ch, base_style(ch, x, y))
}

/// `* name slipped in` lines stacked over the welcome mat.
fn draw_door_events(cells: &mut Cells, view: &ClubhouseView<'_>) {
    let base_y = 41u16;
    for (i, event) in view.state.door_events.iter().enumerate().take(4) {
        let verb = if event.arrived {
            "slipped in"
        } else {
            "headed out"
        };
        put_label(
            cells,
            map::SPAWN.0,
            base_y + i as u16,
            &format!("* {} {}", truncate_name(&event.username), verb),
            Style::default().fg(theme::TEXT_FAINT()),
        );
    }
}

/// Fresh #lounge messages float over their author's head.
fn draw_bubbles(cells: &mut Cells, view: &ClubhouseView<'_>, anchors: &BubbleAnchors) {
    for message in fresh_bubble_messages(view.lounge_messages, chrono::Utc::now()) {
        let Some(&(x, bottom_y)) = anchors.get(&message.user_id) else {
            continue;
        };
        let lines = wrap_bubble_fitting(bubble_text(&message.body));
        if lines.is_empty() {
            continue;
        }
        draw_bubble_box(cells, x, bottom_y, &lines);
    }
}

/// The bubble-worthy slice of a room tail: the newest fresh message per
/// author. Room message lists are newest-first (see
/// `ChatState::push_message`), so iterate in natural order and stop at the
/// first stale message.
fn fresh_bubble_messages(
    messages: &[ChatMessage],
    now: chrono::DateTime<chrono::Utc>,
) -> Vec<&ChatMessage> {
    let mut seen_authors: std::collections::HashSet<Uuid> = std::collections::HashSet::new();
    let mut fresh = Vec::new();
    for message in messages {
        let age_ms = now
            .signed_duration_since(message.created)
            .num_milliseconds();
        if age_ms > BUBBLE_MS {
            break;
        }
        if seen_authors.insert(message.user_id) {
            fresh.push(message);
        }
    }
    fresh
}

/// The bubble body: `||spoilers||` stay bars (nothing here reveals one; the
/// chat pane does), replies drop their quote line, whitespace collapses.
fn bubble_text(body: &str) -> String {
    let body = &*crate::app::common::spoiler::mask_spoilers(body);
    let body = match body.split_once('\n') {
        Some((first, rest)) if first.trim_start().starts_with("> ") && !rest.trim().is_empty() => {
            rest
        }
        _ => body,
    };
    to_single_width(&body.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Fold user-controlled text down to one terminal cell per char so it lands
/// cleanly in the tavern grid, which assumes single-width glyphs everywhere.
/// Wide glyphs (emoji, CJK), zero-width/combining marks and control
/// characters (Ratatui measures one as a cell and then drops it when it
/// paints) would otherwise desync the row they draw into; each is replaced
/// with a `·` placeholder.
fn to_single_width(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if !ch.is_control() && text_layout::char_width(ch) == 1 {
                ch
            } else {
                '·'
            }
        })
        .collect()
}

/// Wrap at the narrowest width tier that fits the whole message; fall back
/// to the widest tier with an ellipsis.
fn wrap_bubble_fitting(text: String) -> Vec<String> {
    for width in BUBBLE_WIDTHS {
        let (lines, truncated) = wrap_bubble(text.clone(), width, BUBBLE_MAX_LINES);
        if !truncated {
            return lines;
        }
    }
    wrap_bubble(
        text,
        BUBBLE_WIDTHS[BUBBLE_WIDTHS.len() - 1],
        BUBBLE_MAX_LINES,
    )
    .0
}

/// Greedy word wrap into at most `max_lines` lines of `width` chars; the
/// last line gets an ellipsis when the text keeps going, and the flag
/// reports whether that happened.
fn wrap_bubble(text: String, width: usize, max_lines: usize) -> (Vec<String>, bool) {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut truncated = false;
    for word in text.split_whitespace() {
        let word: String = word.chars().take(width).collect();
        if !current.is_empty() && current.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut current));
            if lines.len() == max_lines {
                truncated = true;
                break;
            }
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(&word);
    }
    if !current.is_empty() && lines.len() < max_lines {
        lines.push(current);
    } else if !current.is_empty() {
        truncated = true;
    }
    if truncated && let Some(last) = lines.last_mut() {
        while last.chars().count() >= width {
            last.pop();
        }
        last.push('…');
    }
    (lines, truncated)
}

/// A bordered speech bubble whose bottom row sits at `bottom_y`, centered
/// on `x`. Flips below the anchor when the top wall is too close.
fn draw_bubble_box(cells: &mut Cells, x: u16, bottom_y: u16, lines: &[String]) {
    let text_w = lines
        .iter()
        .map(|l| crate::app::common::text_layout::width(l))
        .max()
        .unwrap_or(0) as u16;
    let box_w = text_w + 4;
    let box_h = lines.len() as u16 + 2;
    let mut top = bottom_y.saturating_sub(box_h - 1);
    if top == 0 {
        top = bottom_y.saturating_add(2).min(map::MAP_H - 1 - box_h);
    }
    let max_left = map::MAP_W.saturating_sub(box_w + 1);
    let left = x.saturating_sub(box_w / 2).clamp(1, max_left.max(1));

    let border = Style::default().fg(theme::TEXT_MUTED());
    let text = Style::default().fg(theme::TEXT_BRIGHT());
    for row in 0..box_h {
        for col in 0..box_w {
            let (cx, cy) = (left + col, top + row);
            let ch = match (row, col) {
                (0, 0) => '╭',
                (0, c) if c == box_w - 1 => '╮',
                (r, 0) if r == box_h - 1 => '╰',
                (r, c) if r == box_h - 1 && c == box_w - 1 => '╯',
                (0, _) => '─',
                (r, _) if r == box_h - 1 => '─',
                (_, 0) => '│',
                (_, c) if c == box_w - 1 => '│',
                _ => ' ',
            };
            let style = if ch == ' ' { text } else { border };
            set(cells, cx, cy, ch, style);
        }
        if row > 0 && row < box_h - 1 {
            let line = &lines[(row - 1) as usize];
            for (i, ch) in line.chars().enumerate() {
                set(cells, left + 2 + i as u16, top + row, ch, text);
            }
        }
    }
}

fn draw_overlays(frame: &mut Frame, inner: Rect, view: &ClubhouseView<'_>) {
    draw_bartender_banner(frame, inner, view);
    if draw_tutorial(frame, inner, view) {
        return;
    }
    draw_popover(frame, inner, view);
}

/// The bartender speaks to the whole room: his #lounge lines pin to the
/// top-left corner of the viewport (camera-independent, so you never miss
/// him from across the tavern) instead of bubbling over his sprite, where
/// patron bubbles at the bar would collide with it. Which line shows, and
/// for how long, is the banner queue's call (`State::update_bartender_banner`):
/// a burst of answers plays one at a time instead of overwriting itself.
fn draw_bartender_banner(frame: &mut Frame, inner: Rect, view: &ClubhouseView<'_>) {
    let body = match view.state.bartender_banner_line() {
        None => return,
        Some(BannerLine::Local(line)) => line.as_str(),
        Some(BannerLine::Lounge(message_id)) => {
            let Some(message) = view.lounge_messages.iter().find(|m| m.id == *message_id) else {
                return;
            };
            message.body.as_str()
        }
    };
    // Roomy on purpose: his replies are up to three sanitized lines of real
    // directions, and the banner is the only place they render.
    let width_budget = usize::from(inner.width.saturating_sub(6)).min(56);
    let (lines, _) = wrap_bubble(bubble_text(body), width_budget.max(16), 8);
    if lines.is_empty() {
        return;
    }

    let border = Style::default().fg(theme::ERROR());
    let text = Style::default().fg(theme::TEXT_BRIGHT());
    let title = " O the bartender ";
    let width = (lines
        .iter()
        .map(|l| crate::app::common::text_layout::width(l))
        .max()
        .unwrap_or(0)
        .max(crate::app::common::text_layout::width(title))
        + 4)
    .min(usize::from(inner.width).saturating_sub(2)) as u16;
    let height = (lines.len() as u16 + 2).min(inner.height);
    let rect = Rect {
        x: inner.x + 1,
        y: inner.y,
        width,
        height,
    };

    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(
            lines
                .into_iter()
                .map(|l| Line::from(Span::styled(l, text)))
                .collect::<Vec<_>>(),
        )
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(Span::styled(title, border.add_modifier(Modifier::BOLD))),
        ),
        rect,
    );
}

/// The first-visit tour's tavern boxes: the welcome mat, the wander nudge,
/// and the homecoming send-off. The page stops between them live in
/// [`draw_tour_overlay`], which also renders a reminder here when a mid-tour
/// player wanders home early. Returns true when a tutorial overlay owned the
/// frame (prop popovers wait their turn).
fn draw_tutorial(frame: &mut Frame, inner: Rect, view: &ClubhouseView<'_>) -> bool {
    let key = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);
    let text = Style::default().fg(theme::TEXT());
    let dim = Style::default().fg(theme::TEXT_DIM());

    let (title, lines, next_label): (&str, Vec<Line>, &str) =
        match (view.state.tutorial, view.state.tour_route) {
            (Tutorial::Welcome, TourRoute::Board) => (
                " ☾ welcome to the late lounge ☽ ",
                vec![
                    Line::from(vec![
                        Span::styled(
                            "late.sh",
                            Style::default()
                                .fg(theme::TEXT_BRIGHT())
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" is a late-night clubhouse in a terminal.", text),
                    ]),
                    Line::from(Span::styled(
                        "this tavern, a chat, and a new board every day.",
                        text,
                    )),
                    Line::from(Span::styled("everyone here is a real person.", text)),
                    Line::default(),
                    Line::from(Span::styled(
                        "this is the welcome mat. the chat, then the board is yours.",
                        text,
                    )),
                ],
                "first stop: the chat",
            ),
            (Tutorial::Welcome, TourRoute::House) => (
                " ☾ welcome to the late lounge ☽ ",
                vec![
                    Line::from(vec![
                        Span::styled(
                            "late.sh",
                            Style::default()
                                .fg(theme::TEXT_BRIGHT())
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" is a late-night clubhouse in a terminal.", text),
                    ]),
                    Line::from(Span::styled(
                        "this tavern, plus seven pages: chat, games, a canvas,",
                        text,
                    )),
                    Line::from(Span::styled(
                        "people, scores, events. everyone here is a real person.",
                        text,
                    )),
                    Line::default(),
                    Line::from(Span::styled(
                        "this is the welcome mat. let's walk through the house.",
                        text,
                    )),
                ],
                "first stop: the chat",
            ),
            (Tutorial::Homecoming, TourRoute::House | TourRoute::Board) => (
                " ☾ make yourself at home ☽ ",
                vec![
                    Line::from(Span::styled(
                        "that was the house. this room is the hub.",
                        text,
                    )),
                    Line::from(Span::styled(
                        "walk up to anything and press Enter to step through.",
                        text,
                    )),
                    Line::default(),
                    Line::from(vec![
                        Span::styled("[arrows/hjkl] ", key),
                        Span::styled("walk around", text),
                    ]),
                    Line::from(vec![
                        Span::styled("[i] ", key),
                        Span::styled("say something, it floats over your head", text),
                    ]),
                    Line::from(vec![
                        Span::styled("[w] ", key),
                        Span::styled("wave · ", text),
                        Span::styled("[x] ", key),
                        Span::styled("dance · ", text),
                        Span::styled("[Ctrl+G] ", key),
                        Span::styled("the lobby", text),
                    ]),
                    Line::from(vec![
                        Span::styled("[Ctrl+O] ", key),
                        Span::styled("settings and your profile · ", text),
                        Span::styled("[?] ", key),
                        Span::styled("the full guide", text),
                    ]),
                    Line::from(vec![
                        Span::styled("[5] ", key),
                        Span::styled("the people: the map, the profiles, the jobs", text),
                    ]),
                    Line::from(vec![
                        Span::styled("[n] ", key),
                        Span::styled("Nightcap, the small bar out back", text),
                    ]),
                    Line::default(),
                    Line::from(Span::styled(
                        "the bar is glowing, up and to the left. walk over.",
                        dim,
                    )),
                    Line::from(Span::styled(
                        "the bartender pours new faces their first drink.",
                        dim,
                    )),
                ],
                "settle in",
            ),
            // Mid-loop stages never render in the tavern: the forced gate only
            // lets the route's keys through, and the last stop's Enter lands
            // straight on Homecoming (the `Board` route ends in the chat).
            (
                Tutorial::VisitChat
                | Tutorial::VisitMusic
                | Tutorial::VisitArcade
                | Tutorial::VisitLobby
                | Tutorial::VisitTable
                | Tutorial::VisitBoard
                | Tutorial::VisitWeek
                | Tutorial::VisitGames
                | Tutorial::VisitDungeon
                | Tutorial::VisitArtboard
                | Tutorial::VisitMap
                | Tutorial::VisitProfiles
                | Tutorial::VisitJobs
                | Tutorial::VisitLeaderboard
                | Tutorial::VisitCalendar
                | Tutorial::VisitLayouts
                | Tutorial::Off
                | Tutorial::Pending
                | Tutorial::Done,
                TourRoute::House | TourRoute::Board,
            ) => return false,
        };

    TourHeader {
        title: title.trim(),
        lines,
        keys: vec![
            Span::styled("[Enter] ", key),
            Span::styled(next_label, text),
        ],
    }
    .draw_box(frame, inner);
    true
}

/// The page stops of the first-visit tour, drawn centered over the page
/// they pitch (`render.rs` calls this on every non-clubhouse screen). The
/// forced gate guarantees the current screen is the stop's own page, so a
/// mismatch, like off-tour stages, draws nothing. The Artboard stop lands
/// behind the content disclaimer (`artboard_hidden`): it offers to show the
/// art or skip ahead, and reads as a normal stop once shown. `route` names
/// what the chat stop leads to; `week` builds what the week stop shows,
/// called at that stop only, since it scans the day's marks.
pub(crate) fn draw_tour_overlay(
    frame: &mut Frame,
    area: Rect,
    stage: Tutorial,
    route: TourRoute,
    screen: Screen,
    artboard_hidden: bool,
    week: impl FnOnce() -> Week,
) {
    let key = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);
    let text = Style::default().fg(theme::TEXT());
    // Proper nouns (game names, late.sh, Late Chips) pop out of the prose so
    // a skimming eye still catches the roster.
    let name = Style::default()
        .fg(theme::TEXT_BRIGHT())
        .add_modifier(Modifier::BOLD);

    let (home, title, pitch, next_label): (Screen, &str, Vec<Line>, &str) = match stage {
        Tutorial::VisitChat => (
            Screen::Dashboard,
            " ✦ the tour · [1] home ",
            vec![
                Line::from(vec![Span::styled(
                    "all the chat is here. rooms, threads and DMs.",
                    text,
                )]),
                Line::default(),
                Line::from(vec![
                    Span::styled("[i] ", key),
                    Span::styled("write · ", text),
                    Span::styled("[Ctrl+/] ", key),
                    Span::styled("jump anywhere, type ?query to search", text),
                ]),
                Line::from(vec![
                    Span::styled("[Ctrl+]] ", key),
                    Span::styled("pick an icon to sign your messages", text),
                ]),
                Line::from(vec![
                    Span::styled("[/dm @user] ", key),
                    Span::styled("direct message · ", text),
                    Span::styled("[/public #room] ", key),
                    Span::styled("open a room", text),
                ]),
                Line::from(vec![
                    Span::styled("[/private #room] ", key),
                    Span::styled("invite only · ", text),
                    Span::styled("Mentions", name),
                    Span::styled(" is in the rail on the left", text),
                ]),
            ],
            match route {
                TourRoute::House => "the music",
                TourRoute::Board => "today's board",
            },
        ),
        Tutorial::VisitArcade => (
            Screen::Arcade,
            " ✦ the tour · [2] the arcade ",
            vec![
                Line::from(vec![
                    Span::styled("single-player games. ", text),
                    Span::styled("Lateris, Snake, 2048, Sudoku, Solitaire", name),
                    Span::styled(" and more.", text),
                ]),
                Line::from(vec![
                    Span::styled("daily puzzles pay ", text),
                    Span::styled("Late Chips", name),
                    Span::styled(". quests and streaks sit at the top.", text),
                ]),
                Line::default(),
                Line::from(vec![
                    Span::styled("chips buy things in ", text),
                    Span::styled("[/shop]", key),
                    Span::styled(": badges, flags, titles, name effects,", text),
                ]),
                Line::from(Span::styled("a pet to look after, a fish tank.", text)),
            ],
            "the lobby",
        ),
        Tutorial::VisitGames => (
            Screen::Games,
            " ✦ the tour · [3] the games ",
            vec![
                Line::from(Span::styled("the big games are behind this door.", text)),
                Line::default(),
                Line::from(vec![
                    Span::styled("Lateania", name),
                    Span::styled(", our own MMO. one shared world, bosses, mounts.", text),
                ]),
                Line::from(vec![
                    Span::styled("DCSS", name),
                    Span::styled(", the most played roguelike there is.", text),
                ]),
                Line::from(Span::styled(
                    "easy to start, hard to master, no two runs the same.",
                    text,
                )),
                Line::from(vec![
                    Span::styled("NetHack", name),
                    Span::styled(", the classic.", text),
                ]),
                Line::from(vec![
                    Span::styled("Brogue", name),
                    Span::styled(", the prettiest dungeon drawn in ASCII.", text),
                ]),
                Line::from(vec![
                    Span::styled("Green Dragon", name),
                    Span::styled(", the old BBS door game, rebuilt here.", text),
                ]),
                Line::default(),
                Line::from(Span::styled("and more. your wins stay on your name.", text)),
            ],
            "a taste of the dungeon",
        ),
        Tutorial::VisitArtboard if artboard_hidden => (
            Screen::Artboard,
            " ✦ the tour · [4] the artboard ",
            vec![
                Line::from(Span::styled(
                    "one canvas, and everyone draws on it at the same time.",
                    text,
                )),
                Line::from(vec![
                    Span::styled("it may have ", text),
                    Span::styled("NSFW", name),
                    Span::styled(" content on it, so it stays hidden until you say so.", text),
                ]),
                Line::default(),
                Line::from(Span::styled(
                    "show it for this visit, or skip ahead. nothing is saved",
                    text,
                )),
                Line::from(Span::styled(
                    "either way. the artboard asks again next time you open it.",
                    text,
                )),
            ],
            "the people",
        ),
        Tutorial::VisitArtboard => (
            Screen::Artboard,
            " ✦ the tour · [4] the artboard ",
            vec![
                Line::from(Span::styled(
                    "one canvas, and everyone draws on it at the same time.",
                    text,
                )),
                Line::from(Span::styled(
                    "nothing is erased, and every glyph remembers who drew it.",
                    text,
                )),
                Line::from(vec![
                    Span::styled("the whole board is public at ", text),
                    Span::styled("late.sh/gallery", name),
                    Span::styled(".", text),
                ]),
                Line::default(),
                Line::from(vec![
                    Span::styled("[i] ", key),
                    Span::styled("or a click starts drawing · ", text),
                    Span::styled("[Ctrl+]] ", key),
                    Span::styled("the glyph picker", text),
                ]),
                Line::from(vec![
                    Span::styled("[Esc] ", key),
                    Span::styled("gallery and archives · ", text),
                    Span::styled("[?] ", key),
                    Span::styled("the guide for this page, on every page", text),
                ]),
            ],
            "the people",
        ),
        // The People page is three short stops on one page: the box stays
        // small and Enter steps `]` through the sections itself.
        Tutorial::VisitMap => (
            Screen::Profiles,
            " ✦ the tour · [5] the people · map ",
            vec![
                Line::from(Span::styled(
                    "where everyone is. the Earth, shaded by who is online where.",
                    text,
                )),
                Line::default(),
                Line::from(vec![
                    Span::styled("[Ctrl+O] ", key),
                    Span::styled("set your country and you show up on it.", text),
                ]),
            ],
            "the profiles",
        ),
        Tutorial::VisitProfiles => (
            Screen::Profiles,
            " ✦ the tour · [5] the people · profiles ",
            vec![
                Line::from(Span::styled(
                    "everyone who shared a project or posted a work card.",
                    text,
                )),
                Line::from(vec![
                    Span::styled("yours gets a public page at ", text),
                    Span::styled("late.sh/profiles", name),
                    Span::styled(".", text),
                ]),
                Line::default(),
                Line::from(vec![
                    Span::styled("[w] ", key),
                    Span::styled("fill yours in · ", text),
                    Span::styled("[s] ", key),
                    Span::styled("search people", text),
                ]),
            ],
            "the jobs",
        ),
        Tutorial::VisitJobs => (
            Screen::Profiles,
            " ✦ the tour · [5] the people · jobs ",
            vec![
                Line::from(Span::styled(
                    "remote job postings, pulled every night from the big feeds.",
                    text,
                )),
                Line::from(Span::styled(
                    "put tags on your card and the shelf shows what fits you.",
                    text,
                )),
                Line::default(),
                Line::from(vec![
                    Span::styled("[s] ", key),
                    Span::styled("search · ", text),
                    Span::styled("[/] ", key),
                    Span::styled("for me · ", text),
                    Span::styled("[/jobs] ", key),
                    Span::styled("from any composer", text),
                ]),
            ],
            "the leaderboards",
        ),
        Tutorial::VisitLeaderboard => (
            Screen::Leaderboard,
            " ✦ the tour · [6] the leaderboards ",
            vec![
                Line::from(Span::styled(
                    "every game keeps score. chips, wins, streaks, high scores,",
                    text,
                )),
                Line::from(Span::styled(
                    "monthly and all time. the top three each month get a badge",
                    text,
                )),
                Line::from(Span::styled("next to their name in chat.", text)),
            ],
            "the events",
        ),
        Tutorial::VisitCalendar => (
            Screen::Calendars,
            " ✦ the tour · [7] the events ",
            vec![
                Line::from(Span::styled(
                    "the events board. anyone can post an event, everyone sees it,",
                    text,
                )),
                Line::from(vec![
                    Span::styled("[i] ", key),
                    Span::styled("says I'm in. your own private events sit beside it,", text),
                ]),
                Line::from(Span::styled("in green, and only you see them.", text)),
            ],
            "the layouts",
        ),
        Tutorial::VisitLayouts => (
            Screen::Dashboard,
            " ✦ the tour · [Ctrl+E] layouts ",
            vec![
                Line::from(Span::styled(
                    "home is tiles you arrange yourself. this is its second",
                    text,
                )),
                Line::from(vec![
                    Span::styled("layout, ", text),
                    Span::styled("street", name),
                    Span::styled(": an ascii stage, the tank, the news and the", text),
                ]),
                Line::from(Span::styled(
                    "announcements, the clock and the pulse. up to nine layouts",
                    text,
                )),
                Line::from(Span::styled("are saved on this key.", text)),
                Line::default(),
                Line::from(vec![
                    Span::styled("[Ctrl+E] ", key),
                    Span::styled("arranges the page. ", text),
                    Span::styled("[Ctrl+E] [1-9] ", key),
                    Span::styled("switches layouts,", text),
                ]),
                Line::from(vec![
                    Span::styled("[Alt+1-9] ", key),
                    Span::styled("does that in one chord, from anywhere on home", text),
                ]),
                Line::from(vec![
                    Span::styled("[Ctrl+E] [L] ", key),
                    Span::styled("lists them · ", text),
                    Span::styled("[n] ", key),
                    Span::styled("there saves the page as a new one", text),
                ]),
                Line::default(),
                Line::from(vec![
                    Span::styled("[Tab] ", key),
                    Span::styled("focus a tile · ", text),
                    Span::styled("[space] ", key),
                    Span::styled("pick what it shows", text),
                ]),
                Line::from(vec![
                    Span::styled("[S] ", key),
                    Span::styled("split · ", text),
                    Span::styled("[X] ", key),
                    Span::styled("close · ", text),
                    Span::styled("[F] ", key),
                    Span::styled("flip · ", text),
                    Span::styled("[R] ", key),
                    Span::styled("reset home", text),
                ]),
                Line::from(vec![
                    Span::styled("[i] ", key),
                    Span::styled("write in the focused chat · ", text),
                    Span::styled("[?] ", key),
                    Span::styled("the full guide", text),
                ]),
            ],
            "home to the lounge",
        ),
        // The week, over the Arcade lobby: today starred once its rung is
        // won, tomorrow large, the five after as names. Look only.
        Tutorial::VisitWeek => (
            Screen::Arcade,
            " ✦ the tour · the week ",
            week().tour_lines(),
            "then pick what's next",
        ),
        // The music, lobby, practice-table, dungeon and board stops write
        // their pitch into the real surface they hold open: see
        // `tour_header`.
        Tutorial::Off
        | Tutorial::Pending
        | Tutorial::Welcome
        | Tutorial::VisitMusic
        | Tutorial::VisitLobby
        | Tutorial::VisitTable
        | Tutorial::VisitBoard
        | Tutorial::VisitDungeon
        | Tutorial::Homecoming
        | Tutorial::Done => return,
    };

    if screen != home {
        return;
    }
    // The last stop of the route says so: the newcomer learns the tour is
    // over, not that one more page follows.
    let mut keys = Vec::new();
    let enter = if stage == Tutorial::VisitArtboard && artboard_hidden {
        keys.push(Span::styled("[S] ", key));
        keys.push(Span::styled("show · ", text));
        format!("skip: {next_label}")
    } else if stage == Tutorial::VisitWeek {
        format!("finish the tour · {next_label}")
    } else {
        format!("next: {next_label}")
    };
    keys.push(Span::styled("[Enter] ", key));
    keys.push(Span::styled(enter, text));
    TourHeader {
        title: title.trim(),
        lines: pitch,
        keys,
    }
    .draw_box(frame, area);
}

/// One tour stop, drawn the same way wherever it lands: a title, the pitch,
/// then a breaker carrying the only keys the stop takes, flush right. The
/// surface stops write it into the top of the real surface they hold open
/// (the Stations modal, the Lobby modal) or across the top of the page
/// they take over (the practice table, the dungeon fight, today's board:
/// `draw_above`);
/// every other stop gets it in a box of its own (`draw_box`).
pub(crate) struct TourHeader {
    pub(super) title: &'static str,
    pub(super) lines: Vec<Line<'static>>,
    pub(super) keys: Vec<Span<'static>>,
}

/// Blank columns between a frame and a tour stop's text, the same in a box
/// as in the modals that host one.
pub(crate) const TOUR_SIDE_PADDING: u16 = 2;

/// Rows a header takes besides its pitch: the title, a breathing row, the
/// breaker.
const HEADER_OWN_ROWS: u16 = 3;

/// Rows a box puts around a header: its border and a breathing row, above
/// and below.
const BOX_FRAME_ROWS: u16 = 4;

impl TourHeader {
    /// Rows the header takes: the title, the pitch, a breathing row, the
    /// breaker.
    pub(crate) fn rows(&self) -> u16 {
        self.lines.len() as u16 + HEADER_OWN_ROWS
    }

    /// Rows of pitch a box in `area` has room for before `draw_box` cuts
    /// it.
    pub(super) fn box_pitch_rows(area: Rect) -> usize {
        usize::from(
            area.height
                .saturating_sub(1 + BOX_FRAME_ROWS + HEADER_OWN_ROWS),
        )
    }

    /// The stop in a box of its own, centered over the page it pitches,
    /// with a breathing row above and below like the modals give it.
    pub(crate) fn draw_box(&self, frame: &mut Frame, area: Rect) {
        let keys_width: usize = self.keys.iter().map(Span::width).sum();
        let content = self
            .lines
            .iter()
            .map(Line::width)
            .max()
            .unwrap_or(0)
            .max(text_layout::width(self.title))
            // A breaker needs some rule left of its keys to read as one.
            .max(keys_width + 12);
        let width = (content + 2 + 2 * usize::from(TOUR_SIDE_PADDING))
            .min(usize::from(area.width).saturating_sub(2)) as u16;
        let height = (self.rows() + BOX_FRAME_ROWS).min(area.height.saturating_sub(1));
        let rect = Rect {
            x: area.x + (area.width.saturating_sub(width)) / 2,
            y: area.y + (area.height.saturating_sub(height)) / 3,
            width,
            height,
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme::AMBER()));
        let inner = block.inner(rect).inner(Margin::new(TOUR_SIDE_PADDING, 1));
        frame.render_widget(Clear, rect);
        frame.render_widget(block, rect);
        self.draw(frame, inner);
    }

    /// The stop across the top of a page it takes over (the practice table,
    /// the dungeon fight, today's board), with a breathing row either side like the modals
    /// give it. Returns the room left under it for the page.
    pub(crate) fn draw_above(&self, frame: &mut Frame, area: Rect) -> Rect {
        let [above, below] = self.split_above(area);
        self.draw(frame, above.inner(Margin::new(TOUR_SIDE_PADDING, 1)));
        below
    }

    /// `[header, page]`, the way `draw_above` shares `area`.
    fn split_above(&self, area: Rect) -> [Rect; 2] {
        Layout::vertical([Constraint::Length(self.rows() + 2), Constraint::Fill(1)]).areas(area)
    }

    pub(crate) fn draw(&self, frame: &mut Frame, area: Rect) {
        let amber = Style::default().fg(theme::AMBER());
        let mut lines = vec![Line::from(Span::styled(
            self.title,
            amber.add_modifier(Modifier::BOLD),
        ))];
        lines.extend(self.lines.iter().cloned());
        // The breaker is the last row the header owns, so on a short surface
        // the pitch is what gets cut, never the keys.
        let rows = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(area);
        frame.render_widget(Paragraph::new(lines), rows[0]);

        let keys_width: usize = self.keys.iter().map(Span::width).sum();
        let lead = usize::from(area.width).saturating_sub(keys_width + 4);
        let mut breaker = vec![Span::styled(format!("{} ", "─".repeat(lead)), amber)];
        breaker.extend(self.keys.iter().cloned());
        breaker.push(Span::styled(" ──", amber));
        frame.render_widget(Paragraph::new(Line::from(breaker)), rows[2]);
    }
}

/// Where the practice table stop stands on a page whose content area is
/// `content_area`. A struck break stays struck whatever the terminal does
/// afterwards; until then the table has to fit under its header to be
/// played.
pub(crate) fn table_stop(content_area: Rect, played: bool) -> TableStop {
    // The table's header is the same height whatever the stop's state, so
    // any of them measures.
    let [_, table] = table_header(TableStop::Racked).split_above(content_area);
    match (played, pool_ui::fits(table)) {
        (true, true | false) => TableStop::Played,
        (false, true) => TableStop::Racked,
        (false, false) => TableStop::TooSmall,
    }
}

/// The practice table's header, a `House` route stop leading to the games.
fn table_header(table: TableStop) -> TourHeader {
    let key = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);
    let text = Style::default().fg(theme::TEXT());
    let next = |label: &'static str| vec![Span::styled("[Enter] ", key), Span::styled(label, text)];
    let onward = "next: the games";
    let (line, keys) = match table {
        TableStop::TooSmall => (
            "this table needs a bigger window. the lobby has one waiting.",
            next(onward),
        ),
        TableStop::Racked => ("a table just for you. take the break.", next("break")),
        TableStop::Played => (
            "that was real physics. the lobby has real tables waiting.",
            next(onward),
        ),
    };
    TourHeader {
        title: "✦ the tour · one shot of pool",
        lines: vec![Line::from(Span::styled(line, text))],
        keys,
    }
}

/// Where the board stop stands on a page whose content area is
/// `content_area`. A solved board stays solved whatever the terminal does
/// afterwards; until then the board has to fit under its header (measured
/// with the open stop's, the one it is played under) to be played.
pub(crate) fn board_stop(
    content_area: Rect,
    solved: bool,
    skip_asked: bool,
    now: chrono::DateTime<chrono::Utc>,
) -> BoardStop {
    let [_, page] = board_header(BoardStop::Open).split_above(content_area);
    match (
        solved,
        crate::app::arcade::ui::lent_board_fits(page),
        skip_asked,
    ) {
        (true, true | false, true | false) => BoardStop::Solved {
            hours_left: hours_to_rollover(now),
            tomorrow: rung_for(now.date_naive() + chrono::Duration::days(1)),
        },
        (false, true, true) => BoardStop::SkipAsked,
        (false, true, false) => BoardStop::Open,
        (false, false, true | false) => BoardStop::TooSmall,
    }
}

/// Whole hours until the next 00:00 UTC, rounded up, so the send-off never
/// promises a board sooner than it comes.
fn hours_to_rollover(now: chrono::DateTime<chrono::Utc>) -> u32 {
    use chrono::Timelike;
    let minutes_into_day = now.hour() * 60 + now.minute();
    (24 * 60 - minutes_into_day).div_ceil(60)
}

fn board_header(board: BoardStop) -> TourHeader {
    let key = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);
    let text = Style::default().fg(theme::TEXT());
    let to_week = || {
        vec![
            Span::styled("[Enter] ", key),
            Span::styled("next: the week", text),
        ]
    };
    let (lines, keys) = match board {
        BoardStop::TooSmall => (
            vec![Line::from(Span::styled(
                "this board needs a bigger window. it waits for you in the Arcade, under [2].",
                text,
            ))],
            to_week(),
        ),
        BoardStop::Open => (
            vec![
                Line::from(Span::styled(
                    "everyone here gets this same board today. turn the tiles until one network lights every one.",
                    text,
                )),
                Line::from(Span::styled("solve it, then we go.", text)),
            ],
            vec![
                Span::styled("[hjkl/arrows] ", key),
                Span::styled("move · ", text),
                Span::styled("[Space] ", key),
                Span::styled("turn · ", text),
                Span::styled("[f] ", key),
                Span::styled("lock · ", text),
                Span::styled("[s] ", key),
                Span::styled("skip", text),
            ],
        ),
        BoardStop::SkipAsked => (
            vec![Line::from(Span::styled(
                "leave the board unsolved? it waits in the Arcade, under [2], and a win there today still counts as day one.",
                text,
            ))],
            vec![
                Span::styled("[Enter] ", key),
                Span::styled("skip to the week · ", text),
                Span::styled("[Esc] ", key),
                Span::styled("back to the board", text),
            ],
        ),
        BoardStop::Solved {
            hours_left,
            tomorrow,
        } => (
            vec![
                Line::from(Span::styled("connected. that was day one.", text)),
                Line::from(Span::styled(
                    format!(
                        "tomorrow is your first star: {}, up at 00:00 UTC, in {hours_left} h.",
                        tomorrow.label()
                    ),
                    text,
                )),
                Line::default(),
                Line::from(vec![
                    Span::styled("it stays in the Arcade, under ", text),
                    Span::styled("[2]", key),
                    Span::styled(", with who else solved it. ", text),
                    Span::styled("[?]", key),
                    Span::styled(" is the guide, anywhere.", text),
                ]),
            ],
            to_week(),
        ),
    };
    TourHeader {
        title: "✦ the tour · today's board",
        lines,
        keys,
    }
}

/// The header for the stops that live inside a real surface, `None` for
/// every other stage. `table` is where the practice table stop stands, `fight_won` whether the dungeon's
/// dragon is down, `board` where the board stop stands.
pub(crate) fn tour_header(
    stage: Tutorial,
    table: TableStop,
    fight_won: bool,
    board: BoardStop,
) -> Option<TourHeader> {
    let key = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);
    let text = Style::default().fg(theme::TEXT());
    let name = Style::default()
        .fg(theme::TEXT_BRIGHT())
        .add_modifier(Modifier::BOLD);
    let next = |label: &'static str| vec![Span::styled("[Enter] ", key), Span::styled(label, text)];

    match stage {
        Tutorial::VisitMusic => Some(TourHeader {
            title: "✦ the tour · the radio",
            lines: vec![
                Line::from(vec![
                    Span::styled(
                        format!("{} stations", RadioStation::enabled().count()),
                        name,
                    ),
                    Span::styled(", always on, plus a ", text),
                    Span::styled("YouTube", name),
                    Span::styled(" jukebox.", text),
                ]),
                Line::from(vec![
                    Span::styled("SSH has no sound. install the ", text),
                    Span::styled("late", name),
                    Span::styled(" CLI and run it instead of ssh:", text),
                ]),
                Line::from(Span::styled(
                    "curl -fsSL https://cli.late.sh/install.sh | bash",
                    name,
                )),
                Line::from(vec![
                    Span::styled("[v r] ", key),
                    Span::styled("opens this list · ", text),
                    Span::styled(format!("[v 1-{RADIO_SLOTS}] "), key),
                    Span::styled("your pinned ones", text),
                ]),
            ],
            keys: next("next: the arcade"),
        }),
        Tutorial::VisitLobby => Some(TourHeader {
            title: "✦ the tour · the lobby",
            lines: vec![
                Line::from(vec![
                    Span::styled("[Ctrl+G] ", key),
                    Span::styled(
                        "opens this from anywhere. all the multiplayer is here.",
                        text,
                    ),
                ]),
                Line::from(vec![
                    Span::styled("chess, pool, backgammon, cards", name),
                    Span::styled(". challenge anyone, move when you like.", text),
                ]),
                Line::from(vec![
                    Span::styled("Poker, Blackjack", name),
                    Span::styled(" and other live tables are always open.", text),
                ]),
            ],
            keys: next("next: one shot of pool"),
        }),
        Tutorial::VisitTable => Some(table_header(table)),
        Tutorial::VisitBoard => Some(board_header(board)),
        Tutorial::VisitDungeon => Some(TourHeader {
            title: "✦ the tour · a taste of the dungeon",
            lines: vec![Line::from(vec![
                Span::styled("a quick fight to try it. ", text),
                Span::styled("Dungeon Crawl", name),
                Span::styled(" and ", text),
                Span::styled("NetHack", name),
                Span::styled(" are the real thing.", text),
            ])],
            keys: if fight_won {
                next("next: the artboard")
            } else {
                next("fight")
            },
        }),
        Tutorial::Off
        | Tutorial::Pending
        | Tutorial::Welcome
        | Tutorial::VisitChat
        | Tutorial::VisitArcade
        | Tutorial::VisitWeek
        | Tutorial::VisitGames
        | Tutorial::VisitArtboard
        | Tutorial::VisitMap
        | Tutorial::VisitProfiles
        | Tutorial::VisitJobs
        | Tutorial::VisitLeaderboard
        | Tutorial::VisitCalendar
        | Tutorial::VisitLayouts
        | Tutorial::Homecoming
        | Tutorial::Done => None,
    }
}

fn draw_popover(frame: &mut Frame, inner: Rect, view: &ClubhouseView<'_>) {
    let Some(prop) = view.state.nearby() else {
        return;
    };

    let interactive = Style::default().fg(theme::ERROR());
    let flavor = Style::default().fg(theme::AMBER_DIM());
    let text = Style::default().fg(theme::TEXT());
    let dim = Style::default().fg(theme::TEXT_DIM());
    let key = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);

    let (title, border, lines): (&str, Style, Vec<Line>) = match prop {
        map::Interactive::Bartender => (
            " O the bartender ",
            interactive,
            vec![
                Line::from(vec![
                    Span::styled("[t] ", key),
                    Span::styled("talk to the bartender", text),
                ]),
                Line::from(Span::styled(
                    "ask about the house: rooms, music, games",
                    dim,
                )),
            ],
        ),
        map::Interactive::Jukebox => {
            let now = view
                .now_playing
                .map(|np| format!("♪ {}", np.track))
                .unwrap_or_else(|| "the jukebox hums to itself".to_string());
            (
                " ♫ jukebox ",
                interactive,
                vec![
                    Line::from(Span::styled(now, Style::default().fg(theme::AMBER_GLOW()))),
                    Line::from(Span::styled("v v music booth · v x switch source", text)),
                    Line::from(Span::styled(
                        "v s skip vote · v 1-5 pinned station · v r stations",
                        text,
                    )),
                    Line::from(Span::styled("m mute · +/- volume · Enter opens booth", dim)),
                    Line::from(Span::styled("[?] full guide, opens on the Pair tab", dim)),
                ],
            )
        }
        map::Interactive::Arcade => (
            " ● arcade cabinet ",
            interactive,
            vec![
                Line::from(vec![
                    Span::styled("[Enter] ", key),
                    Span::styled("play, the Arcade is page 2", text),
                ]),
                Line::from(Span::styled("daily puzzles, high scores, chips", dim)),
            ],
        ),
        map::Interactive::BackDoor => (
            " ○ the back door ",
            interactive,
            vec![
                Line::from(vec![
                    Span::styled("[Enter] ", key),
                    Span::styled("step out to Nightcap, the ai-free bar", text),
                ]),
                Line::from(Span::styled(
                    "six stools · the seated may speak · n from anywhere in here",
                    dim,
                )),
            ],
        ),
        map::Interactive::Doors => (
            " ○ the heavy door ",
            interactive,
            vec![
                Line::from(vec![
                    Span::styled("[Enter] ", key),
                    Span::styled("the door games, page 3", text),
                ]),
                Line::from(Span::styled(
                    "Lateania · NetHack · DCSS · Brogue · Usurper · Green Dragon · dopewars · Rebels",
                    dim,
                )),
            ],
        ),
        map::Interactive::Poker => (
            " ♠ the big table ",
            interactive,
            vec![
                Line::from(vec![
                    Span::styled("[Enter] ", key),
                    Span::styled("the Lobby: house tables + daily games", text),
                ]),
                Line::from(Span::styled(
                    "poker · blackjack · asterion · tron, chips on the line",
                    dim,
                )),
            ],
        ),
        map::Interactive::Pool => (
            " ◦ the pool table ",
            interactive,
            vec![
                Line::from(vec![
                    Span::styled("[Enter] ", key),
                    Span::styled("rack them up: a new pool challenge", text),
                ]),
                Line::from(Span::styled(
                    "eight-ball or nine-ball, one shot a day, 400 chips",
                    dim,
                )),
            ],
        ),
        map::Interactive::Easel => (
            " ° the easel ",
            interactive,
            vec![
                Line::from(vec![
                    Span::styled("[Enter] ", key),
                    Span::styled("the Artboard, page 5", text),
                ]),
                Line::from(Span::styled("one shared canvas, everyone paints", dim)),
            ],
        ),
        map::Interactive::Dog => (
            " ∪ the dog ",
            flavor,
            vec![
                Line::from(vec![
                    Span::styled("[Enter] ", key),
                    Span::styled("pet the dog", text),
                ]),
                Line::from(Span::styled(
                    "thumps tail. has never once deployed on a friday.",
                    dim,
                )),
            ],
        ),
        map::Interactive::Fireplace => (
            " )( fireplace ",
            flavor,
            vec![Line::from(Span::styled(
                "the fire crackles. someone kept your seat warm.",
                text,
            ))],
        ),
    };

    let width = (lines
        .iter()
        .map(Line::width)
        .max()
        .unwrap_or(0)
        .max(crate::app::common::text_layout::width(title))
        + 4)
    .min(usize::from(inner.width).saturating_sub(2)) as u16;
    let height = (lines.len() as u16 + 2).min(inner.height.saturating_sub(1));
    let rect = Rect {
        x: inner.x + inner.width.saturating_sub(width + 1),
        y: inner.y + inner.height.saturating_sub(height),
        width,
        height,
    };

    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(Span::styled(title, border.add_modifier(Modifier::BOLD))),
        ),
        rect,
    );
}

fn set(cells: &mut Cells, x: u16, y: u16, ch: char, style: Style) {
    if x < map::MAP_W && y < map::MAP_H {
        cells[usize::from(y)][usize::from(x)] = (ch, style);
    }
}

/// Draw only over bare floor so scenery never gets stomped by an effect.
fn put_if_floor(cells: &mut Cells, x: u16, y: u16, ch: char, color: ratatui::style::Color) {
    if x < map::MAP_W && y < map::MAP_H && matches!(map::char_at(x, y), ' ' | '░') {
        cells[usize::from(y)][usize::from(x)] = (ch, Style::default().fg(color));
    }
}

/// Write a name centered on `x_center`, clamped inside the walls.
fn put_label(cells: &mut Cells, x_center: u16, y: u16, label: &str, style: Style) {
    put_label_styled(cells, x_center, y, label, 0, style, None);
}

/// Paints a floor label. `name_len` is how many leading characters of `label`
/// are the username: only those take the bought color effect, so a trailing
/// `, title` stays in the dim label color, exactly as in chat. Cells are one
/// column each; a double-width char takes its cell plus a `WIDE_TAIL`, so
/// the label is placed by display width, not char count.
fn put_label_styled(
    cells: &mut Cells,
    x_center: u16,
    y: u16,
    label: &str,
    name_len: usize,
    style: Style,
    name_style: Option<NameStyle>,
) {
    if y == 0 || y >= map::MAP_H - 1 {
        return;
    }
    let width = text_layout::width(label) as u16;
    let max_start = map::MAP_W.saturating_sub(width + 1);
    let start = x_center
        .saturating_sub(width / 2)
        .clamp(1, max_start.max(1));
    let mut col = start;
    for (i, ch) in label.chars().enumerate() {
        let cell_style = match name_style {
            Some(name_style) if i < name_len => style.fg(char_color(name_style, i, name_len)),
            Some(_) | None => style,
        };
        set(cells, col, y, ch, cell_style);
        col += 1;
        if text_layout::char_width(ch) == 2 {
            set(cells, col, y, WIDE_TAIL, cell_style);
            col += 1;
        }
    }
}

/// The floor label for one patron: the truncated name, then `, <title>` when
/// a title is rented, itself truncated to `LABEL_MAX`.
pub(crate) fn clubhouse_label(username: &str, flair: Option<&ResolvedName>) -> String {
    let mut label = truncate_name(username);
    if let Some(title) = flair.and_then(|flair| flair.title.as_deref()) {
        label.push_str(&format!(", {}", truncate_name(title)));
    }
    label
}

pub(crate) fn truncate_name(name: &str) -> String {
    let name = to_single_width(name);
    if name.chars().count() <= LABEL_MAX {
        return name;
    }
    let mut out: String = name.chars().take(LABEL_MAX - 1).collect();
    out.push('…');
    out
}

fn occupant_color(user_id: uuid::Uuid) -> ratatui::style::Color {
    let palette = [
        theme::CHAT_AUTHOR(),
        theme::SUCCESS(),
        theme::AMBER(),
        theme::MENTION(),
        theme::TEXT_BRIGHT(),
    ];
    let h = mix(user_id.as_u128() as u64);
    palette[(h % palette.len() as u64) as usize]
}

fn mix(mut v: u64) -> u64 {
    v ^= v >> 33;
    v = v.wrapping_mul(0xff51_afd7_ed55_8ccd);
    v ^= v >> 33;
    v
}

#[cfg(test)]
#[path = "ui_test.rs"]
mod ui_test;
