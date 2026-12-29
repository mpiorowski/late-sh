use crate::app::common::text_layout;

use late_core::models::door_rc::DoorRcGame;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};

use super::state::{HubGame, RailEntry};
use crate::app::common::{primitives::hint_line, theme};
use crate::app::door::spectate::state::LiveRow;
use crate::app::door::spectate::ui::{duration_label, minutes_since};
use crate::app::games::chips::cooldown::CooldownView;

/// The rc config modal, when open: which game's file plus the stored content.
pub struct RcModalView<'a> {
    pub game: DoorRcGame,
    /// The account's stored config; `None` when it has never been set.
    pub content: Option<&'a str>,
}

/// View data the renderer needs for one frame of the Games hub.
pub struct HubView<'a> {
    /// The cards this session sees ([`HubGame::roster`]); `selected` and the
    /// sidebar rows index into it.
    pub roster: &'static [HubGame],
    pub selected: usize,
    /// Rows the selected landing is scrolled down (`hub::state::State`).
    pub scroll: u16,
    /// Where this frame records how far the selected landing can scroll.
    pub max_scroll: &'a std::cell::Cell<u16>,
    /// The account's payout timers, once read: the landings with a monthly
    /// milestone print when each pays again.
    pub cooldowns: Option<CooldownView<'a>>,
    pub delete_confirm: bool,
    pub rebels_enabled: bool,
    pub nethack_enabled: bool,
    pub dcss_enabled: bool,
    pub brogue_enabled: bool,
    pub usurper_enabled: bool,
    pub dopewars_enabled: bool,
    pub bashquest_enabled: bool,
    pub codekeep_enabled: bool,
    pub zork_enabled: bool,
    /// Players currently in the Lateania world, shown on its landing card.
    pub lateania_online: usize,
    /// This account's character list, for the landing card's select list.
    pub lateania_slots: crate::app::door::lateania::svc::SlotList,
    pub lateania_slot_cursor: usize,
    /// Lateania's backtick-detach recency window is live: the sidebar marks
    /// it as a game in progress (a hop or Enter re-joins the character).
    pub lateania_live: bool,
    /// The realm board is open on this session, hopped away from.
    pub realm_live: bool,
    /// What the Realm card reads: the standing world, as this session sees it.
    pub realm: &'a crate::app::door::realm::state::RealmState,
    /// What the atlas' card reads: what is new for this session's captain.
    pub atlas: &'a crate::app::atlas::session::AtlasState,
    /// Roguelike doors with a live detached game this session: the sidebar
    /// marks them and their landing offers resume instead of launch.
    pub nethack_live: bool,
    pub dcss_live: bool,
    pub brogue_live: bool,
    pub zork_live: bool,
    /// The native remakes still loaded on this session: hopped away from but
    /// not left, and not yet idled out.
    pub darkroom_live: bool,
    pub greendragon_live: bool,
    /// Every game someone is playing right now on a watchable door: the
    /// rail's `live` section, one selectable row each.
    pub live: &'a [LiveRow],
    /// The live row this session is watching, when it is still listed.
    pub live_selected: Option<usize>,
    /// This session previews a live game: no card is selected, and the
    /// landing pane is left to the preview (`watch_pane_area`).
    pub watching: bool,
    /// The rc config modal, drawn over the hub while open.
    pub rc_modal: Option<RcModalView<'a>>,
    /// What Night City's landing reads. Only drawn when it is on the roster.
    pub night_city: crate::app::deadchannel::city::landing::LandingView<'a>,
}

impl HubView<'_> {
    /// Whether this game counts as in progress: a detached roguelike session
    /// to resume, a native remake still loaded on this session, or Lateania
    /// inside its backtick-detach recency window.
    fn is_live(&self, game: HubGame) -> bool {
        match game {
            HubGame::Lateania => self.lateania_live,
            HubGame::Realm => self.realm_live,
            HubGame::Nethack => self.nethack_live,
            HubGame::Dcss => self.dcss_live,
            HubGame::Brogue => self.brogue_live,
            HubGame::Zork => self.zork_live,
            HubGame::Darkroom => self.darkroom_live,
            HubGame::GreenDragon => self.greendragon_live,
            HubGame::NightCity
            | HubGame::Atlas
            | HubGame::Minecraft
            | HubGame::VintageStory
            | HubGame::Rebels
            | HubGame::Usurper
            | HubGame::Dopewars
            | HubGame::Bashquest
            | HubGame::Codekeep => false,
        }
    }
}

/// The sidebar column width, including its right rule column. Sized to the
/// longest label ("Green Dragon") plus the two-cell indent.
pub const SIDEBAR_WIDTH: u16 = 19;

/// Minimum hub viewport. The width floor keeps the landing pane at least as
/// wide as the narrowest landing's own too-small guard (Lateania's 36).
const MIN_WIDTH: u16 = 60;
const MIN_HEIGHT: u16 = 6;

/// One row of the sidebar: a muted group header, a selectable game (index
/// into the session's roster), a blank separator between groups, or the faint
/// always-on backtick hint at the top (the games that detach and hop:
/// Lateania, the roguelikes, the two native remakes, and the Zork Trilogy).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarRow {
    Header(&'static str),
    Game(usize),
    Blank,
    HopHint,
}

/// The sidebar rows in display order: the ` hop hint leads the whole nav,
/// then each group opens with its header, groups separated by a blank row.
/// Shared by the renderer and the click hit test so they cannot drift.
fn sidebar_rows(roster: &[HubGame]) -> Vec<SidebarRow> {
    let mut rows = vec![SidebarRow::HopHint, SidebarRow::Blank];
    let mut current_group = None;
    for (i, game) in roster.iter().enumerate() {
        let group = game.group();
        if current_group != Some(group) {
            if current_group.is_some() {
                rows.push(SidebarRow::Blank);
            }
            rows.push(SidebarRow::Header(group.label()));
            current_group = Some(group);
        }
        rows.push(SidebarRow::Game(i));
    }
    rows
}

/// One row of the rail's `live` section, under the cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LiveSectionRow {
    /// The breathing row between the cards and the rule.
    Gap,
    Rule,
    Header,
    /// Nobody is playing.
    Nobody,
    /// A live game's name (index into the live rows).
    Name(usize),
    /// The status line under a name.
    Status(usize),
    /// How many live games the section had no room for.
    More(usize),
}

/// The shortest rail that carries a `live` section. Below it the cards keep
/// every row.
const LIVE_SECTION_MIN_RAIL: usize = 10;

/// The `live` section for a rail `height` rows tall. It may take up to half
/// the rail: every live game on two rows (name, status) while they fit,
/// otherwise a window that keeps the selected one in view plus a count of
/// the rest.
fn live_section_rows(live: usize, selected: Option<usize>, height: usize) -> Vec<LiveSectionRow> {
    if height < LIVE_SECTION_MIN_RAIL {
        return Vec::new();
    }
    let mut rows = vec![
        LiveSectionRow::Gap,
        LiveSectionRow::Rule,
        LiveSectionRow::Header,
    ];
    if live == 0 {
        rows.push(LiveSectionRow::Nobody);
        return rows;
    }
    let room = (height / 2).saturating_sub(rows.len());
    let (start, shown) = if live * 2 <= room {
        (0, live)
    } else {
        let shown = (room.saturating_sub(1) / 2).max(1);
        let start = match selected {
            Some(index) if index >= shown => index + 1 - shown,
            Some(_) | None => 0,
        };
        (start.min(live - shown), shown)
    };
    for index in start..start + shown {
        rows.push(LiveSectionRow::Name(index));
        rows.push(LiveSectionRow::Status(index));
    }
    if shown < live {
        rows.push(LiveSectionRow::More(live - shown));
    }
    rows
}

/// One visible row of the rail: a row of the card list, or of the `live`
/// section under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RailRow {
    Card(SidebarRow),
    Live(LiveSectionRow),
}

/// The rail's visible rows for a viewport `height` rows tall: the card list
/// (scrolled to keep the selected card in view when it does not fit), then
/// the `live` section straight under it, pinned to the bottom of a rail too
/// short for both. Shared by the renderer and the click hit test so they
/// cannot drift.
fn rail_rows(
    roster: &[HubGame],
    selected: usize,
    live: usize,
    live_selected: Option<usize>,
    height: usize,
) -> Vec<RailRow> {
    let section = live_section_rows(live, live_selected, height);
    let cards = sidebar_rows(roster);
    let cards_height = cards.len().min(height.saturating_sub(section.len()));
    let scroll = sidebar_scroll(&cards, selected, cards_height);
    cards
        .into_iter()
        .skip(scroll)
        .take(cards_height)
        .map(RailRow::Card)
        .chain(section.into_iter().map(RailRow::Live))
        .collect()
}

/// The pane beside the rail where the preview draws while the rail sits on
/// a live row: the landing's place, plus the breathing row under the top
/// border. `None` under the hub's too-small guard.
pub fn watch_pane_area(area: Rect) -> Option<Rect> {
    if area.height < MIN_HEIGHT || area.width < MIN_WIDTH {
        return None;
    }
    Some(Rect {
        x: area.x + SIDEBAR_WIDTH,
        width: area.width - SIDEBAR_WIDTH,
        height: area.height - 1,
        ..area
    })
}

/// First visible row for a viewport `height` rows tall: 0 while everything
/// fits, otherwise the window follows the selected game's row, roughly
/// centered, clamped to the list ends.
fn sidebar_scroll(rows: &[SidebarRow], selected: usize, height: usize) -> usize {
    if rows.len() <= height || height == 0 {
        return 0;
    }
    let selected_row = rows
        .iter()
        .position(|row| *row == SidebarRow::Game(selected))
        .unwrap_or(0);
    let max_scroll = rows.len() - height;
    selected_row.saturating_sub(height / 2).min(max_scroll)
}

pub fn draw_games_hub(frame: &mut Frame, area: Rect, view: &HubView<'_>) {
    if area.height < MIN_HEIGHT || area.width < MIN_WIDTH {
        crate::app::common::primitives::draw_too_small(frame, area, "Games", MIN_WIDTH, MIN_HEIGHT);
        return;
    }

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),    // sidebar + selected game's landing
            Constraint::Length(1), // footer hints
        ])
        .split(area);

    // The sidebar column runs from the top border so its rule reaches the
    // frame; the row under the border stays empty on both sides.
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(SIDEBAR_WIDTH), Constraint::Min(0)])
        .split(layout[0]);
    let body = [
        columns[0],
        Rect {
            y: columns[1].y + 1,
            height: columns[1].height.saturating_sub(1),
            ..columns[1]
        },
    ];

    let selected = view.selected.min(view.roster.len() - 1);
    draw_sidebar(frame, body[0], selected, view);

    // A preview owns the pane beside the rail while the rail sits on a live
    // row; the caller draws it into `watch_pane_area`.
    if view.watching {
        view.max_scroll.set(0);
        draw_watch_footer(frame, layout[1]);
        return;
    }

    // The selected game owns the pane beside the sidebar, rendered with its
    // real landing (logo, stats, actions) and scrolled by the hub's offset.
    // Each landing reports how far it could scroll; input clamps to that.
    let scroll = view.scroll;
    let max_scroll = match view.roster[selected] {
        HubGame::NightCity => {
            crate::app::deadchannel::city::landing::draw(frame, body[1], &view.night_city, scroll)
        }
        HubGame::Lateania => crate::app::door::lateania::screen::draw_landing(
            frame,
            body[1],
            crate::app::door::lateania::screen::LandingView {
                delete_confirm: view.delete_confirm,
                online: view.lateania_online,
                slots: &view.lateania_slots,
                slot_cursor: view.lateania_slot_cursor,
                cooldowns: view.cooldowns,
                scroll,
            },
        ),
        HubGame::Realm => {
            crate::app::door::realm::landing_ui::draw_landing(frame, body[1], view.realm, scroll)
        }
        HubGame::Atlas => view.atlas.draw_card(frame, body[1], scroll),
        HubGame::Minecraft => crate::app::door::minecraft::ui::draw_landing(frame, body[1], scroll),
        HubGame::VintageStory => {
            crate::app::door::vintagestory::ui::draw_landing(frame, body[1], scroll)
        }
        HubGame::Rebels => crate::app::door::rebels::render::draw_landing(
            frame,
            body[1],
            view.rebels_enabled,
            scroll,
        ),
        HubGame::Nethack => crate::app::door::nethack::render::draw_landing(
            frame,
            body[1],
            view.nethack_enabled,
            view.nethack_live,
            view.cooldowns,
            scroll,
        ),
        HubGame::Dcss => crate::app::door::dcss::render::draw_landing(
            frame,
            body[1],
            view.dcss_enabled,
            view.dcss_live,
            view.cooldowns,
            scroll,
        ),
        HubGame::Brogue => crate::app::door::brogue::render::draw_landing(
            frame,
            body[1],
            view.brogue_enabled,
            view.brogue_live,
            view.cooldowns,
            scroll,
        ),
        HubGame::Usurper => crate::app::door::usurper::render::draw_landing(
            frame,
            body[1],
            view.usurper_enabled,
            scroll,
        ),
        HubGame::GreenDragon => crate::app::door::greendragon::screen::draw_landing(
            frame,
            body[1],
            view.delete_confirm,
            view.cooldowns,
            scroll,
        ),
        HubGame::Dopewars => crate::app::door::dopewars::render::draw_landing(
            frame,
            body[1],
            view.dopewars_enabled,
            scroll,
        ),
        HubGame::Bashquest => crate::app::door::bashquest::render::draw_landing(
            frame,
            body[1],
            view.bashquest_enabled,
            scroll,
        ),
        HubGame::Darkroom => crate::app::door::darkroom::screen::draw_landing(
            frame,
            body[1],
            view.delete_confirm,
            view.cooldowns,
            scroll,
        ),
        HubGame::Zork => {
            crate::app::door::zork::render::draw_landing(frame, body[1], view.zork_enabled, scroll)
        }
        HubGame::Codekeep => crate::app::door::codekeep::render::draw_landing(
            frame,
            body[1],
            view.codekeep_enabled,
            scroll,
        ),
    };
    view.max_scroll.set(max_scroll);

    draw_footer(frame, layout[1], view.roster[selected]);

    if let Some(modal) = &view.rc_modal {
        draw_rc_modal(frame, area, modal);
    }
}

/// How many config lines the modal previews before eliding the rest.
const RC_PREVIEW_LINES: usize = 10;

fn draw_rc_modal(frame: &mut Frame, area: Rect, modal: &RcModalView<'_>) {
    let game_name = match modal.game {
        DoorRcGame::Nethack => "NetHack",
        DoorRcGame::Dcss => "DCSS",
    };
    let popup = centered_rect(area, 64, 19);
    frame.render_widget(Clear, popup);

    let block = Block::default()
        .title(format!(
            " {game_name} config ({}) ",
            modal.game.file_label()
        ))
        .title_style(
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // breathing room
            Constraint::Length(2), // explainer
            Constraint::Length(1), // gap
            Constraint::Min(1),    // stored config preview
            Constraint::Length(1), // footer hints
        ])
        .split(inner);

    let explainer = vec![
        Line::from(Span::styled(
            " Paste into this window to replace the whole file.",
            Style::default().fg(theme::TEXT_BRIGHT()),
        )),
        Line::from(Span::styled(
            " Saved to your account and applied at every launch.",
            Style::default().fg(theme::TEXT_DIM()),
        )),
    ];
    frame.render_widget(Paragraph::new(explainer), layout[1]);

    let preview: Vec<Line> = match modal.content {
        Some(content) => {
            let total_lines = content.lines().count();
            let visible = usize::from(layout[3].height)
                .saturating_sub(2)
                .min(RC_PREVIEW_LINES);
            let mut lines: Vec<Line> = content
                .lines()
                .take(visible)
                .map(|line| {
                    Line::from(Span::styled(
                        format!(" {line}"),
                        Style::default().fg(theme::TEXT_DIM()),
                    ))
                })
                .collect();
            if total_lines > visible {
                lines.push(Line::from(Span::styled(
                    format!(" ... {} more lines", total_lines - visible),
                    Style::default().fg(theme::TEXT_MUTED()),
                )));
            }
            lines.push(Line::from(Span::styled(
                format!(" {} bytes, {} lines", content.len(), total_lines),
                Style::default().fg(theme::TEXT_FAINT()),
            )));
            lines
        }
        None => vec![Line::from(Span::styled(
            " No custom config yet. House defaults apply.",
            Style::default().fg(theme::TEXT_MUTED()),
        ))],
    };
    frame.render_widget(Paragraph::new(preview), layout[3]);

    let hints: &[(&str, &str)] = &[("paste", "replace"), ("x", "clear"), ("Esc", "close")];
    frame.render_widget(Paragraph::new(hint_line(hints)), layout[4]);
}

/// A centred rectangle of the given size, clamped to `area`.
fn centered_rect(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

fn draw_sidebar(frame: &mut Frame, area: Rect, selected: usize, view: &HubView) {
    let block = Block::default()
        .borders(Borders::RIGHT)
        .border_style(Style::default().fg(theme::BORDER_DIM()));
    // The list starts under the breathing row; the rule above it is the
    // block's.
    let inner = Rect {
        y: area.y + 1,
        height: area.height.saturating_sub(1),
        ..block.inner(area)
    };
    frame.render_widget(block, area);

    let rows = rail_rows(
        view.roster,
        selected,
        view.live.len(),
        view.live_selected,
        inner.height as usize,
    );
    let pad = usize::from(inner.width).saturating_sub(2);
    let lines: Vec<Line> = rows
        .iter()
        .map(|row| match row {
            RailRow::Card(row) => card_row_line(*row, selected, pad, view),
            RailRow::Live(row) => live_row_line(*row, usize::from(inner.width), view),
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

fn card_row_line(row: SidebarRow, selected: usize, pad: usize, view: &HubView) -> Line<'static> {
    match row {
        SidebarRow::Header(label) => Line::from(Span::styled(
            format!(" {label}"),
            Style::default().fg(theme::TEXT_MUTED()),
        )),
        SidebarRow::Game(i) => {
            let game = view.roster[i];
            // While a live game is being watched the rail's selection is on
            // its row, so no card wears the selected style.
            let is_selected = i == selected && !view.watching;
            // Night City burns in its own neon on both row styles: the
            // one card on the shelf that is a place, not a game.
            let style = match (game, is_selected) {
                (HubGame::NightCity, true) => {
                    crate::app::deadchannel::city::landing::sidebar_selected()
                }
                (HubGame::NightCity, false) => {
                    crate::app::deadchannel::city::landing::sidebar_idle()
                }
                (_, true) => selected_row_style(),
                (_, false) => Style::default().fg(theme::TEXT_DIM()),
            };
            let label = game.label();
            if view.is_live(game) {
                // A detached game in progress: a green pip after the name,
                // on both the selected and unselected row styles.
                let livepad = pad.saturating_sub(text_layout::width(label) + 2);
                Line::from(vec![
                    Span::styled(format!("  {label} "), style),
                    Span::styled("\u{25cf}", style.fg(theme::SUCCESS())),
                    Span::styled(format!("{:<livepad$}", ""), style),
                ])
            } else {
                Line::from(Span::styled(
                    format!("  {}", text_layout::pad_right(label, pad)),
                    style,
                ))
            }
        }
        // The standing invitation atop the nav: Lateania and the
        // roguelikes detach on ` and hop between each other and chat.
        // Faint on purpose; the green pip carries the "live right now"
        // signal.
        SidebarRow::HopHint => Line::from(Span::styled(
            "  ` hop in & out",
            Style::default().fg(theme::TEXT_FAINT()),
        )),
        SidebarRow::Blank => Line::default(),
    }
}

fn selected_row_style() -> Style {
    Style::default()
        .fg(theme::BG_SELECTION())
        .bg(theme::AMBER())
        .add_modifier(Modifier::BOLD)
}

/// One row of the `live` section, `width` cells wide. The section wears the
/// on-air red the stream tags use, so it never reads as one more group of
/// cards.
fn live_row_line(row: LiveSectionRow, width: usize, view: &HubView) -> Line<'static> {
    let faint = Style::default().fg(theme::TEXT_FAINT());
    match row {
        LiveSectionRow::Gap => Line::default(),
        LiveSectionRow::Rule => Line::from(Span::styled(
            "\u{2500}".repeat(width),
            Style::default().fg(theme::BORDER_DIM()),
        )),
        LiveSectionRow::Header => Line::from(Span::styled(
            " \u{25cf} live",
            Style::default()
                .fg(theme::ERROR())
                .add_modifier(Modifier::BOLD),
        )),
        LiveSectionRow::Nobody => Line::from(Span::styled("  nobody playing", faint)),
        LiveSectionRow::Name(i) => {
            let pad = width.saturating_sub(2);
            let name = text_layout::ellipsize(view.live[i].player(), pad);
            let style = match view.live_selected == Some(i) {
                true => selected_row_style(),
                false => Style::default().fg(theme::TEXT_DIM()),
            };
            Line::from(Span::styled(
                format!("  {}", text_layout::pad_right(&name, pad)),
                style,
            ))
        }
        LiveSectionRow::Status(i) => Line::from(Span::styled(
            format!(
                "   {}",
                text_layout::ellipsize(&live_status(&view.live[i]), width.saturating_sub(3))
            ),
            faint,
        )),
        LiveSectionRow::More(count) => Line::from(Span::styled(format!("  +{count} more"), faint)),
    }
}

/// What a live row says under the player's name: where they are, as the host
/// read it off the game, or how long they have been in until it has.
fn live_status(row: &LiveRow) -> String {
    if row.entry.status.is_empty() {
        format!(
            "{} in",
            duration_label(minutes_since(row.entry.started_unix))
        )
    } else {
        row.entry.status.clone()
    }
}

/// The footer while a live game is previewed: the landing keys are gone
/// with the landing, and Enter opens the watch.
fn draw_watch_footer(frame: &mut Frame, area: Rect) {
    let hints: &[(&str, &str)] = &[
        ("\u{2191} \u{2193}  or  j k", "switch"),
        ("Enter", "watch with chat"),
        ("Esc", "back"),
    ];
    frame.render_widget(Paragraph::new(hint_line(hints)), area);
}

/// The hub footer. Minecraft and Vintage Story have nothing to launch, so
/// their cards drop the Enter hint rather than advertising a key that does nothing; Night City's
/// Enter goes down, not into a game.
fn draw_footer(frame: &mut Frame, area: Rect, selected: HubGame) {
    let switch = ("\u{2191} \u{2193}  or  j k", "switch game");
    let scroll = ("ctrl j k", "scroll");
    let hints: &[(&str, &str)] = match selected {
        HubGame::NightCity => &[switch, scroll, ("Enter", "descend")],
        HubGame::Minecraft | HubGame::VintageStory => &[switch, scroll],
        HubGame::Realm => &[switch, scroll, ("Enter", "enter the realm")],
        HubGame::Atlas => &[switch, scroll, ("Enter", "open the atlas")],
        HubGame::Dcss
        | HubGame::Nethack
        | HubGame::Brogue
        | HubGame::Lateania
        | HubGame::Rebels
        | HubGame::Usurper
        | HubGame::GreenDragon
        | HubGame::Dopewars
        | HubGame::Bashquest
        | HubGame::Zork
        | HubGame::Codekeep
        | HubGame::Darkroom => &[switch, scroll, ("Enter", "play")],
    };
    frame.render_widget(Paragraph::new(hint_line(hints)), area);
}

/// Which rail entry (if any) sits at terminal cell `(x, y)`, given the hub
/// body rect (the same area `draw_games_hub` renders into). Mirrors the
/// layout above (breathing row, footer row, right rule column); `roster`,
/// `selected`, `live` and `live_selected` reproduce the rows and the scroll
/// position. A card answers with its index into `roster`, a live game (its
/// name row or its status row) with its index among the live rows. Used for
/// click-to-select.
pub fn sidebar_hit_test(
    area: Rect,
    roster: &[HubGame],
    selected: usize,
    live: usize,
    live_selected: Option<usize>,
    x: u16,
    y: u16,
) -> Option<RailEntry> {
    if area.height < MIN_HEIGHT || area.width < MIN_WIDTH {
        return None;
    }
    let inner = Rect {
        x: area.x,
        y: area.y + 1,
        width: SIDEBAR_WIDTH - 1,
        height: area.height - 2,
    };
    if x < inner.x || x >= inner.x + inner.width || y < inner.y || y >= inner.y + inner.height {
        return None;
    }
    let rows = rail_rows(
        roster,
        selected,
        live,
        live_selected,
        usize::from(inner.height),
    );
    match rows.get(usize::from(y - inner.y)) {
        Some(RailRow::Card(SidebarRow::Game(i))) => Some(RailEntry::Card(*i)),
        Some(RailRow::Live(LiveSectionRow::Name(i) | LiveSectionRow::Status(i))) => {
            Some(RailEntry::Live(*i))
        }
        Some(
            RailRow::Card(SidebarRow::Header(_) | SidebarRow::Blank | SidebarRow::HopHint)
            | RailRow::Live(
                LiveSectionRow::Gap
                | LiveSectionRow::Rule
                | LiveSectionRow::Header
                | LiveSectionRow::Nobody
                | LiveSectionRow::More(_),
            ),
        )
        | None => None,
    }
}
