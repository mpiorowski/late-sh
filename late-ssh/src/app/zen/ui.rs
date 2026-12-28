//! Rendering for Home's tile tree: the chrome around every tile, the
//! picker and the layouts list. Each tile's own drawing is
//! its domain's (`bonsai::render::draw_tile`, `hub::aquarium::ui::draw_reef_tile`,
//! `pet::ui::draw_tile`, ...): the `match` in `draw_rice` is the one wire
//! between a kind and the drawer, and the clock, the blank tile and the
//! board's day banner are the page's own.

use crate::app::common::text_layout;

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};

use super::{
    bigclock,
    layout::{self, Chrome},
    now_ui::{NowView, draw_now_tile},
    presets::{LayoutList, Layouts, MAX_LAYOUT_NAME_CHARS},
    state::{TileHint, TileKind, TileTitle, ZenState},
};

use crate::app::{
    audio::viz::EqState,
    bonsai::state::BonsaiState,
    chat::state::ActivityTickerEntry,
    chat::ui::{
        ChatRenderInput, DashboardChatView, EmbeddedRoomChatView, PinTitle, draw_chat_center,
        draw_dashboard_chat_card, draw_embedded_room_chat, draw_room_list_rail,
    },
    common::{
        music_dock::{MusicStageProps, draw_music_tile},
        primitives::{center_lines, draw_centered_note, hint_line},
        theme,
    },
    files::terminal_image::TerminalImageFrame,
    hub::aquarium::ui::TankView,
    pet::ui::PetView,
    presence::ui::{PresenceView, draw_core_block},
};

/// A chat tile's frame: its room's label, the watcher count badge when the
/// room has a registered stream (`chat::ui::stream_count_badge`, the same
/// `[3]` the rail shows), the headline pinned to the room when one is
/// (`chat/headline.rs`), and its view (`None` when the account has no room
/// at all). The active tile's view carries the composer and the selection;
/// the others only watch (`render.rs`).
pub(crate) struct ZenChatTile<'a> {
    pub label: String,
    pub stream_badge: Option<String>,
    pub pin: Option<PinTitle<'a>>,
    pub view: Option<ChatTileView<'a>>,
}

/// What a chat tile draws: a room, or the News list for a tile holding
/// News (`ChatRoomBinding::News`). The active tile is drawn by the page's
/// chat instead, where News is the rail's row with its keys.
// This transient render input stays on the stack to avoid allocating each frame.
#[allow(clippy::large_enum_variant)]
pub(crate) enum ChatTileView<'a> {
    Room(EmbeddedRoomChatView<'a>),
    News(crate::app::chat::news::ui::ArticleListView<'a>),
}

/// A chat tile's title: `Chat · #mat-live [3]`. The tile does not draw the
/// room's stream header, so the badge is the page's only watcher count, and
/// it must survive a narrow tile: the border clips a title from the right,
/// which would drop the count first. So the room label is what shortens,
/// never the badge. `width` is the tile's full width; the corners and the
/// title's padding spaces take four cells of it.
pub(crate) fn chat_tile_title(label: &str, stream_badge: Option<&str>, width: u16) -> String {
    let kind = TileKind::Chat.label();
    match stream_badge {
        None => format!("{kind} · {label}"),
        Some(badge) => {
            let fixed = text_layout::width(kind)
                + text_layout::width(" · ")
                + 1
                + text_layout::width(badge);
            let budget = (width as usize).saturating_sub(4 + fixed);
            let label = text_layout::ellipsize(label, budget);
            format!("{kind} · {label} {badge}")
        }
    }
}

/// What Home's own tiles read: the rail and the page's chat draw from
/// the same render input Home has always built, the chat as the #lounge
/// card while the lounge is selected.
pub(crate) struct HomeView<'a> {
    pub chat_view: ChatRenderInput<'a>,
    pub dashboard_view: DashboardChatView<'a>,
    pub home_selected: bool,
}

/// Everything Home's tiles read but its rail and chat, assembled once per
/// frame in `render.rs`.
pub(crate) struct ZenView<'a> {
    pub zen: &'a ZenState,
    /// Home's named layouts, and the list `L` opens over them while it is
    /// up (arrange mode only).
    pub home_layouts: &'a Layouts,
    pub layout_list: Option<&'a LayoutList>,
    /// The music dock's inputs (`music_dock::draw_music_tile`): a tall music
    /// tile draws the dock, a short one the track over the station.
    pub music: MusicStageProps<'a>,
    /// What the `now` tile lists, while the page holds one.
    pub now: Option<NowView<'a>>,
    /// The room each tile keeps to, in layout order, for its rule in arrange
    /// mode (`ZenState::only_labels`); empty outside it.
    pub only_labels: &'a [Option<String>],
    pub bonsai: &'a BonsaiState,
    /// The tank and its care, for the reef and the tank tiles.
    pub tank: TankView<'a>,
    /// `None` when the account owns no pet.
    pub pet: Option<PetView<'a>>,
    /// One entry per chat tile, in layout order.
    pub chats: Vec<ZenChatTile<'a>>,
    pub eq_state: EqState,
    /// Who is online now and the day behind it: the presence, pulse,
    /// friends and clock tiles read it.
    pub presence: PresenceView<'a>,
    /// The date under the clock tile's digits.
    pub date: &'a str,
    /// The #lounge activity feed, newest first (`ChatState::activity_ticker`).
    pub activity: &'a [ActivityTickerEntry],
    /// Today's board posts (`calendar::banner::day_posts`), the banner
    /// across the top of every tile; empty on a day the board has none.
    pub board_day: &'a [crate::app::calendar::banner::DayPost],
    pub wall_tick: usize,
    /// The shared clock the ascii tiles are drawn at
    /// (`ascii::piece::clock_now`).
    pub ascii_clock: u64,
}

/// Home's page: every tile of the layout, `home` drawing the rail and the
/// page's chat.
pub(crate) fn draw_rice(
    frame: &mut Frame,
    area: Rect,
    mut view: ZenView<'_>,
    home: HomeView<'_>,
    terminal_images: &mut TerminalImageFrame,
) {
    if !layout::rice_fits(area) {
        crate::app::common::primitives::draw_too_small(
            frame,
            area,
            "Rice",
            layout::RICE_MIN_COLS,
            layout::RICE_MIN_ROWS,
        );
        return;
    }
    let areas = layout::rice_areas(area, !view.board_day.is_empty(), view.zen.arrange);
    if let Some(row) = areas.banner {
        draw_board_day(frame, row, view.board_day);
    }
    let tiles_area = areas.tiles;
    // One frame per chat tile in layout order.
    let mut chats = std::mem::take(&mut view.chats).into_iter();
    let zen = view.zen;
    let gaps = zen.gaps();
    let chrome = zen.chrome();
    let hidden = zen.hidden_tiles();
    let rects = layout::tile_rects(&zen.rice.root, tiles_area, gaps, &hidden);
    // Under the rules chrome the gutter between two columns is one line,
    // owned by the split, so neither tile draws its own.
    if matches!(chrome, Chrome::Rules { .. }) {
        for gutter in layout::row_gutters(&zen.rice.root, tiles_area, gaps, &hidden) {
            paint_vertical_separator(frame, gutter.x, gutter.y, gutter.height);
        }
    }
    // Taken by the page's chat, the one tile that draws from it whole.
    let mut home = Some(home);
    // The active chat tile is the page's chat: it draws Home's card (the
    // rail's selection, synthetic entries included) with the card's own
    // chrome, where every other chat tile watches its room under a rule.
    let page_chat = zen.active_chat_ordinal();
    // A pet tile sharing an edge with a tank or a bonsai tile: the pet
    // goes and sits against that edge to watch, and alternates when it
    // touches both.
    let neighbours = layout::pet_neighbours(&rects, gaps);
    let mut pet_tile_drawn = false;
    let mut page_chat_inner: Option<Rect> = None;
    for (ordinal, (kind, rect)) in rects.iter().enumerate() {
        let focused = ordinal == zen.focus;
        // Each chat tile takes the next frame in layout order and names
        // its room in the title, so `[` `]` walking the rooms shows where
        // you landed without reading the messages.
        let chat_tile = match *kind == TileKind::Chat {
            true => chats.next(),
            false => None,
        };
        let is_page_chat = page_chat == Some(ordinal);
        // An ascii tile names the piece it plays, so `[` `]` shows where
        // you landed.
        let title = match (&chat_tile, zen.piece_label(ordinal)) {
            (Some(tile), _) => {
                chat_tile_title(&tile.label, tile.stream_badge.as_deref(), rect.width)
            }
            (None, Some(label)) => format!("{} · {}", kind.label(), label),
            (None, None) => kind.label().to_string(),
        };
        let title_override = zen.rice.root.title_at(ordinal);
        // Arranging, the tile names the one room it keeps to, since every
        // tile is up in the mode whatever the room, and a tile that goes
        // bare outside the mode says so in the rule it wears for the mode.
        let title = match zen.arrange {
            true => {
                let mut title = title;
                if let Some(Some(room)) = view.only_labels.get(ordinal) {
                    title.push_str(" · only ");
                    title.push_str(room);
                }
                match title_override {
                    TileTitle::Named => {}
                    TileTitle::Rule => title.push_str(" · rule"),
                    TileTitle::Hidden => title.push_str(" · hidden"),
                }
                title
            }
            false => title,
        };

        // The tile's keys; the ones the tile takes show only where they work.
        let keys = hints_shown(kind.hints(), zen.arrange, focused);
        // The `now` tile's rule glows while an open challenge is unseen or
        // its headline asks to be lit.
        let glow = *kind == TileKind::Now && view.now.as_ref().is_some_and(NowView::glows);
        // The room's pinned headline rides the title row. Not while
        // arranging: the row is the mode's there, the tile's keys and what
        // it keeps to.
        let pin = match zen.arrange {
            true => None,
            false => chat_tile.as_ref().and_then(|tile| tile.pin),
        };
        let inner = draw_tile_chrome(
            frame,
            *rect,
            *kind,
            is_page_chat,
            title_override,
            &title,
            pin,
            &keys,
            focused,
            glow,
            &chrome,
        );
        if inner.width == 0 || inner.height == 0 {
            continue;
        }
        // The rules chrome already set every tile but the page's chat and
        // the rail one column in; the boxed one pads its lists here.
        let padded = match chrome {
            Chrome::Boxed { .. } => pad_sides(inner),
            Chrome::Rules { .. } => inner,
        };
        match kind {
            TileKind::Bonsai => {
                crate::app::bonsai::render::draw_tile(frame, inner, view.bonsai, view.wall_tick)
            }
            TileKind::Aquarium => {
                crate::app::hub::aquarium::ui::draw_reef_tile(frame, inner, &view.tank)
            }
            TileKind::Tank => crate::app::hub::aquarium::ui::draw_tank_tile(
                frame,
                inner,
                &view.tank,
                view.wall_tick,
            ),
            TileKind::Ascii => {
                if let Some(piece) = zen.piece_at(ordinal) {
                    crate::app::ascii::ui::draw_piece(frame, inner, piece, view.ascii_clock);
                }
            }
            TileKind::Pet => {
                pet_tile_drawn = true;
                crate::app::pet::ui::draw_tile(frame, inner, view.pet.as_ref(), neighbours)
            }
            // Only the page's chat takes Home's view: a watching tile drawn
            // ahead of it in the layout must leave it there.
            TileKind::Chat => match is_page_chat {
                true => {
                    page_chat_inner = Some(inner);
                    match home.take() {
                        Some(HomeView {
                            chat_view,
                            dashboard_view,
                            home_selected,
                        }) => {
                            if home_selected {
                                draw_dashboard_chat_card(
                                    frame,
                                    inner,
                                    dashboard_view,
                                    terminal_images,
                                );
                            } else {
                                draw_chat_center(frame, inner, chat_view, terminal_images);
                            }
                        }
                        None => draw_chat_tile(frame, inner, chat_tile, terminal_images),
                    }
                }
                false => draw_chat_tile(frame, inner, chat_tile, terminal_images),
            },
            TileKind::Music => draw_music_tile(frame, inner, &view.music),
            TileKind::Clock => draw_clock_tile(frame, inner, &view),
            TileKind::Visualizer => crate::app::audio::viz::draw_visualizer_tile(
                frame,
                inner,
                view.wall_tick,
                view.eq_state,
            ),
            TileKind::Now => {
                if let Some(now) = &view.now {
                    draw_now_tile(frame, padded, now, &zen.now_hits);
                }
            }
            TileKind::Presence => draw_core_block(
                frame,
                pad_right(inner),
                view.presence.clock,
                view.presence.online,
                view.presence.friends,
                view.wall_tick,
            ),
            TileKind::Rooms => match &home {
                Some(home) => draw_room_list_rail(frame, inner, &home.chat_view),
                None => draw_centered_note(frame, inner, &["the rail is Home's"]),
            },
            TileKind::Activity => crate::app::chat::ui::draw_activity_tile(
                frame,
                padded,
                view.activity,
                view.presence.friends,
            ),
            TileKind::Friends => {
                crate::app::chat::ui::draw_friends_tile(frame, padded, view.presence.friends)
            }
            TileKind::Pulse => crate::app::presence::ui::draw_pulse_tile(
                frame,
                padded,
                view.presence.online,
                view.presence.history,
            ),
            TileKind::Blank => draw_blank_tile(frame, inner, focused),
        }
    }
    // When Home has no dedicated `TileKind::Pet` box (the stock default),
    // let a compact 1-row mini pet stroll along the bare dashes of the
    // `── Compose ──` rule without eating any messages or events text.
    if !pet_tile_drawn
        && !zen.arrange
        && let (Some(chat_rect), Some(pet_view)) = (page_chat_inner, view.pet.as_ref())
    {
        crate::app::pet::roam::draw_chat_roamer(frame, chat_rect, pet_view);
    }
    // Arrange mode's key footer; a row too narrow for any key stays blank.
    if let Some(row) = areas.footer
        && let Some(keys) = crate::app::statusline::bar::build_home_arrange_row(row)
    {
        frame.render_widget(Paragraph::new(keys).right_aligned(), row);
    }
    draw_kind_picker(frame, area, zen);
    if let Some(list) = view.layout_list {
        draw_layout_list(frame, area, view.home_layouts, list);
    }
}

/// The layouts list `L` opens in arrange mode: one row per layout with
/// its digit and name, the current one marked, the selected row lit, and
/// over the hints a note that Alt+digit loads one from anywhere on Home;
/// while a name is being typed (`n`) the field sits under the rows with
/// its cursor.
fn draw_layout_list(frame: &mut Frame, area: Rect, layouts: &Layouts, list: &LayoutList) {
    let rows = layouts.count() as u16;
    // The rows, a blank, the Alt+digit note, the hint, the two border
    // rows; two more rows while a name is typed.
    let edit_rows = match list.editing {
        Some(_) => 2,
        None => 0,
    };
    let Some(inner) = draw_popup(frame, area, " layouts ", 50, rows + 5 + edit_rows) else {
        return;
    };
    let mut lines: Vec<Line<'static>> = layouts
        .items()
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let picked = index == list.selected;
            let current = index == layouts.current();
            let name_style = if picked {
                Style::default()
                    .fg(theme::AMBER_GLOW())
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::TEXT())
            };
            let note = if current { "current" } else { "" };
            Line::from(vec![
                Span::styled(
                    if picked { "▌ " } else { "  " },
                    Style::default().fg(theme::AMBER()),
                ),
                Span::styled(
                    format!("{} ", index + 1),
                    Style::default().fg(theme::TEXT_DIM()),
                ),
                Span::styled(
                    format!(
                        "{} ",
                        text_layout::pad_right(&item.name, MAX_LAYOUT_NAME_CHARS)
                    ),
                    name_style,
                ),
                Span::styled(note.to_string(), Style::default().fg(theme::TEXT_FAINT())),
            ])
        })
        .collect();
    if let Some(edit) = &list.editing {
        let label = "save as: ";
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled("  ".to_string(), Style::default()),
            Span::styled(label.to_string(), Style::default().fg(theme::TEXT_DIM())),
            Span::styled(
                edit.text.clone(),
                Style::default()
                    .fg(theme::TEXT_BRIGHT())
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("▏".to_string(), Style::default().fg(theme::AMBER())),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(hint_line_fitting(
        &[("alt+1-9", "that layout, from anywhere on home")],
        inner.width as usize,
    ));
    let hints: &[(&str, &str)] = match list.editing {
        Some(_) => &[("enter", "keep"), ("esc", "drop")],
        None => &[
            ("jk", "move"),
            ("enter", "load"),
            ("n", "new"),
            ("d", "delete"),
            ("R", "reset"),
            ("esc", "close"),
        ],
    };
    lines.push(hint_line_fitting(hints, inner.width as usize));
    frame.render_widget(Paragraph::new(lines), inner);
}

/// A popup of up to `width` by `height` centred over `area`, cleared and
/// framed under `title`: the area inside its frame, or `None` on a page too
/// small to hold one.
fn draw_popup(
    frame: &mut Frame,
    area: Rect,
    title: &'static str,
    width: u16,
    height: u16,
) -> Option<Rect> {
    let height = height.min(area.height);
    let width = width.min(area.width);
    if height < 4 || width < 12 {
        return None;
    }
    let popup = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, popup);
    let block = Block::default()
        .title(title)
        .title_style(
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    Some(inner)
}

/// The tile picker `space` opens: one row per kind, centered over the
/// page, the picker's row marked, the tile's current kind named, and a
/// row the page refuses (Chat past the cap) drawn faint.
fn draw_kind_picker(frame: &mut Frame, area: Rect, zen: &ZenState) {
    let Some(selected) = zen.kind_picker else {
        return;
    };
    // Every kind, a blank, the hint, and the two border rows; wide enough
    // for the full hint, which `hint_line_fitting` trims on a narrow page.
    let Some(inner) = draw_popup(frame, area, " tile ", 36, TileKind::ALL.len() as u16 + 4) else {
        return;
    };

    let current = zen.focused_kind();
    // A short page shows a window of the kinds that follows the selection;
    // the blank and the hint keep their two rows.
    let visible = (inner.height as usize).saturating_sub(2).max(1);
    let first = (selected + 1).saturating_sub(visible);
    let mut lines: Vec<Line<'static>> = TileKind::ALL
        .iter()
        .enumerate()
        .skip(first)
        .take(visible)
        .map(|(index, kind)| {
            let picked = index == selected;
            let allowed = zen.kind_allowed(*kind);
            let label_style = if !allowed {
                Style::default().fg(theme::TEXT_FAINT())
            } else if picked {
                Style::default()
                    .fg(theme::AMBER_GLOW())
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::TEXT())
            };
            let mut spans = vec![
                Span::styled(
                    if picked { "▌ " } else { "  " },
                    Style::default().fg(theme::AMBER()),
                ),
                Span::styled(format!("{:<12}", kind.label()), label_style),
            ];
            if current == Some(*kind) {
                spans.push(Span::styled(
                    "current",
                    Style::default().fg(theme::TEXT_DIM()),
                ));
            } else if !allowed {
                spans.push(Span::styled(
                    if kind.one_per_page() {
                        "one per page"
                    } else {
                        "full"
                    },
                    Style::default().fg(theme::TEXT_FAINT()),
                ));
            }
            Line::from(spans)
        })
        .collect();
    lines.push(Line::from(""));
    lines.push(hint_line_fitting(
        &[("jk", "move"), ("enter", "pick"), ("esc", "close")],
        inner.width as usize,
    ));
    frame.render_widget(Paragraph::new(lines), inner);
}

/// The hints that show on a tile now (`TileKind::hints`):
/// none outside arrange mode; in it, every house key the tile names, and
/// the keys it takes itself where the focus is.
fn hints_shown(
    hints: &[TileHint],
    arrange: bool,
    focused: bool,
) -> Vec<(&'static str, &'static str)> {
    hints
        .iter()
        .filter(|hint| match hint {
            TileHint::Takes(_) => arrange && focused,
            TileHint::Names(_) => arrange,
        })
        .map(|hint| hint.text())
        .collect()
}

/// Border, title, keys, and focus ring per the look; returns the tile's
/// inner area. A title row is the title on the left and the tile's keys
/// on the right when there is room for them, and between the two a chat
/// tile's pinned headline (`pin`), on a row that names the tile.
#[allow(clippy::too_many_arguments)]
fn draw_tile_chrome(
    frame: &mut Frame,
    rect: Rect,
    kind: TileKind,
    page_chat: bool,
    title_override: TileTitle,
    title: &str,
    pin: Option<PinTitle<'_>>,
    keys: &[(&str, &str)],
    focused: bool,
    glow: bool,
    chrome: &Chrome,
) -> Rect {
    if rect.width == 0 || rect.height == 0 {
        return rect;
    }
    let border = match chrome {
        Chrome::Boxed { border, .. } => *border,
        Chrome::Rules { arrange } => {
            let inner = layout::tile_inner(rect, chrome, kind, page_chat, title_override);
            let row = Rect::new(inner.x, rect.y, inner.width, 1);
            match chrome.wears(title_override) {
                TileTitle::Hidden => return inner,
                TileTitle::Rule => {
                    draw_bare_rule(frame, row, glow);
                    return inner;
                }
                TileTitle::Named => {}
            }
            // The title rule, the title italic and dim, lit amber while
            // the focus is on it in arrange mode or the tile glows, with
            // as many of the tile's keys as fit, whole, on its right end.
            draw_panel_rule(frame, row, title, glow || (*arrange && focused));
            let used = 3 + text_layout::width(title) + 1;
            let room = (row.width as usize).saturating_sub(used + 2);
            let mut right = hint_line_fitting(keys, room);
            if right.width() > 1 {
                right.spans.push(Span::raw(" "));
                frame.render_widget(Paragraph::new(right).right_aligned(), row);
            }
            draw_title_pin(frame, row, used, pin);
            return inner;
        }
    };
    let ring = if focused {
        Style::default().fg(theme::AMBER())
    } else {
        Style::default().fg(theme::BORDER_DIM())
    };
    let title_style = if focused {
        Style::default()
            .fg(theme::AMBER_GLOW())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme::TEXT_DIM())
    };
    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_type(border)
        .border_style(ring);
    if chrome.wears(title_override) == TileTitle::Named {
        let left = Line::from(vec![Span::styled(format!(" {title} "), title_style)]);
        // The corners take two cells; the keys need a cell of border on
        // each side of them to read as a second title. Styled like the
        // footer: the key amber, the word dim.
        let room = (rect.width as usize).saturating_sub(2 + left.width());
        let mut right = hint_line(keys);
        right.spans.push(Span::raw(" "));
        if !keys.is_empty() && right.width() <= room {
            block = block.title(left).title(right.right_aligned());
        } else {
            block = block.title(left);
        }
    }
    frame.render_widget(block, rect);
    if chrome.wears(title_override) == TileTitle::Named {
        // The corner, then the title between its two spaces.
        let used = 1 + text_layout::width(title) + 2;
        draw_title_pin(frame, Rect::new(rect.x, rect.y, rect.width, 1), used, pin);
    }
    layout::tile_inner(rect, chrome, kind, page_chat, title_override)
}

/// A chat tile's pinned headline on its title row, over the rule that
/// follows the title: two cells of rule after the title, the pin, and
/// two cells of rule kept at the row's end. `used` is how many cells the
/// title has taken from the row's left. Arrange mode passes no pin, so
/// the row's right end holds no keys when this draws.
fn draw_title_pin(frame: &mut Frame, row: Rect, used: usize, pin: Option<PinTitle<'_>>) {
    let Some(pin) = pin else {
        return;
    };
    let start = used + 2;
    let Some(room) = (row.width as usize).checked_sub(start + 2) else {
        return;
    };
    let Some(line) = pin.fitted(room) else {
        return;
    };
    let area = Rect::new(row.x + start as u16, row.y, line.width() as u16, 1);
    frame.render_widget(Paragraph::new(line), area);
}

/// `hint_line` with as many leading hints as fit in `width` cells.
fn hint_line_fitting(hints: &[(&str, &str)], width: usize) -> Line<'static> {
    let mut keep = hints.len();
    while keep > 0 && hint_line(&hints[..keep]).width() > width {
        keep -= 1;
    }
    hint_line(&hints[..keep])
}

/// A chat tile: its room's messages, with the composer on the active tile
/// only, or the News list. `None` is a tile past the frames built this
/// frame, which cannot happen (one frame per chat tile) but is drawn as an
/// empty note rather than crashed on.
fn draw_chat_tile(
    frame: &mut Frame,
    area: Rect,
    tile: Option<ZenChatTile<'_>>,
    terminal_images: &mut TerminalImageFrame,
) {
    match tile {
        Some(ZenChatTile {
            view: Some(ChatTileView::Room(view)),
            ..
        }) => {
            if area.height < 4 || area.width < 20 {
                return;
            }
            draw_embedded_room_chat(frame, area, view, terminal_images);
        }
        Some(ZenChatTile {
            view: Some(ChatTileView::News(view)),
            ..
        }) => crate::app::chat::news::ui::draw_article_list(frame, area, &view),
        Some(ZenChatTile { view: None, .. }) | None => {
            draw_centered_note(frame, area, &["no room open", "1 opens Home to pick one"])
        }
    }
}

fn draw_clock_tile(frame: &mut Frame, area: Rect, view: &ZenView<'_>) {
    let width = area.width as usize;
    let height = area.height as usize;
    let date_rows = if height >= 7 { 2 } else { 0 };
    // Only the digits go big; the zone prefix rides the date row.
    let digits: String = view
        .presence
        .clock
        .chars()
        .filter(|ch| ch.is_ascii_digit() || *ch == ':')
        .collect();
    let mut lines: Vec<Line<'static>> =
        match bigclock::fitting_scale(&digits, width, height.saturating_sub(date_rows)) {
            Some(scale) => {
                let block_width = bigclock::width_for(&digits, scale);
                let mut lines = bigclock::render(&digits, scale);
                for line in &mut lines {
                    line.spans.iter_mut().for_each(|span| {
                        span.style = Style::default().fg(theme::AMBER_GLOW());
                    });
                }
                center_lines(&mut lines, width, block_width);
                lines
            }
            None => vec![
                Line::from(Span::styled(
                    view.presence.clock.to_string(),
                    Style::default()
                        .fg(theme::AMBER_GLOW())
                        .add_modifier(Modifier::BOLD),
                ))
                .centered(),
            ],
        };
    if date_rows > 0 {
        lines.push(Line::from(""));
        lines.push(
            Line::from(Span::styled(
                view.date.to_string(),
                Style::default().fg(theme::TEXT_DIM()),
            ))
            .centered(),
        );
    }
    let top_pad = (height.saturating_sub(lines.len()) / 2) as u16;
    let below = Rect::new(area.x, area.y + top_pad, area.width, area.height - top_pad);
    frame.render_widget(Paragraph::new(lines), below);
}

/// The board's day across the top of Home, over every tile: today's posts
/// sharing the one row (`calendar::banner::day_spans`), the board's key
/// flush right in the strip's key style, one column in from each edge.
fn draw_board_day(frame: &mut Frame, row: Rect, posts: &[crate::app::calendar::banner::DayPost]) {
    let row = Rect::new(
        row.x.saturating_add(1),
        row.y,
        row.width.saturating_sub(2),
        row.height,
    );
    let width = usize::from(row.width);
    let hint = crate::app::live::ui::key_hint_spans(
        width,
        &[
            crate::app::live::ui::HintPart::Key("7"),
            crate::app::live::ui::HintPart::Text(" for the board"),
        ],
    );
    let hint_width: usize = hint.iter().map(|span| span.width()).sum();
    let text_room = width.saturating_sub(hint_width + 1);
    frame.render_widget(
        Paragraph::new(Line::from(crate::app::calendar::banner::day_spans(
            posts, text_room,
        ))),
        row,
    );
    frame.render_widget(Paragraph::new(Line::from(hint)).right_aligned(), row);
}

/// `area` less one column on each side, when it has columns to spare.
fn pad_sides(area: Rect) -> Rect {
    if area.width <= 2 {
        return area;
    }
    Rect::new(area.x + 1, area.y, area.width - 2, area.height)
}

/// `area` less its last column: the presence block keeps its right edge
/// clear of the border.
fn pad_right(area: Rect) -> Rect {
    if area.width <= 1 {
        return area;
    }
    Rect::new(area.x, area.y, area.width - 1, area.height)
}

fn draw_blank_tile(frame: &mut Frame, area: Rect, focused: bool) {
    if focused {
        draw_centered_note(frame, area, &["space picks what lives here"]);
    }
}

/// `── label ────` title rule above a tile. `active` swaps the label to bold
/// amber for attention (the lobby's unseen-challenge glow).
fn draw_panel_rule(frame: &mut Frame, area: Rect, label: &str, active: bool) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let label_style = if active {
        Style::default()
            .fg(theme::AMBER())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(theme::AMBER_DIM())
            .add_modifier(Modifier::ITALIC)
    };
    let width = area.width as usize;
    let used = 3 + text_layout::width(label) + 1;
    let trail = width.saturating_sub(used).max(1);
    let line = Line::from(vec![
        Span::styled("── ".to_string(), Style::default().fg(theme::BORDER_DIM())),
        Span::styled(label.to_string(), label_style),
        Span::raw(" "),
        Span::styled("─".repeat(trail), Style::default().fg(theme::BORDER_DIM())),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

/// The title rule with no text: a tile's divider and nothing else. `active`
/// lights it, which is all a lobby with an unseen challenge has left to say.
fn draw_bare_rule(frame: &mut Frame, area: Rect, active: bool) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let color = match active {
        true => theme::AMBER(),
        false => theme::BORDER_DIM(),
    };
    frame.render_widget(
        Paragraph::new(Span::styled(
            "─".repeat(area.width as usize),
            Style::default().fg(color),
        )),
        area,
    );
}

/// Paint a thin vertical line (1 column wide) in BORDER_DIM: a split's rule
/// without a box around its tiles.
fn paint_vertical_separator(frame: &mut Frame, x: u16, y: u16, height: u16) {
    let buf = frame.buffer_mut();
    for dy in 0..height {
        if let Some(cell) = buf.cell_mut((x, y + dy)) {
            cell.set_symbol("│").set_fg(theme::BORDER_DIM());
        }
    }
}

#[cfg(test)]
#[path = "ui_test.rs"]
mod ui_test;
