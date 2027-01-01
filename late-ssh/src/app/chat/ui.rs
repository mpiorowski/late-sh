use crate::app::common::text_layout;

use crate::app::artboard::gallery::svc::GalleryPiece;
use crate::app::pet::spar::svc::SparCard;
use chrono::{DateTime, Utc};
use late_core::models::article::{ArticleFeedItem, NEWS_SHARE_REWARD_CHIPS};
use late_core::models::bug_issue::BugIssueSummary;
use late_core::models::chat_message_gild::ChatMessageGildSummary;
use late_core::models::chat_message_reaction::ChatMessageReactionSummary;
use late_core::models::chat_poll::{ActiveChatPoll, ChatPollOptionSummary};
use late_core::models::{
    chat_message::ChatMessage,
    chat_room::{ChatRoom, RoomKind, RoomVisibility},
    chat_room_member::ChatRoomMember,
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};
use ratatui_textarea::TextArea;
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};
use uuid::Uuid;

use crate::app::common::{
    composer::composer_line_count,
    mentions::mentions_user,
    overlay::{Overlay, draw_overlay},
    primitives::{draw_centered_note, format_relative_time_short, hint_line, row_with_hint},
    theme,
    username_effect::ResolvedName,
};
use crate::app::deadchannel::runner::state::PORTRAIT_WIDTH;
use crate::app::files::{
    inline_image::InlineImagePreview,
    terminal_image::{
        TerminalImageData, TerminalImageFrame, TerminalImagePlacement, TerminalImageProtocol,
    },
};
use crate::app::hub::shop::svc::ActiveChatRoomEffect;
use crate::usernames::UsernameLookup;

use super::news::{
    state::{CardForm, card_form},
    ui::WATCH_MARK,
};
use super::state::{
    InlinePreview, MatchPresence, MentionMatch, ROOM_JUMP_KEYS, RoomSection, RoomSlot,
    RoomVisualOrderInput, SelectedRoomSlotState, SelectionScroll, TranslationDisplay, VideoPreview,
    compare_dm_rooms_for_nav, dm_is_promoted_unread, dm_peer_is_ignored, is_chat_list_room,
    is_deadchannel_room, is_rail_room, is_selected_slot, room_activity_at, synthetic_favorite_id,
    synthetic_slot_for_favorite_id, visual_order_for_rooms,
};
use super::ui_text::{
    AuthorTint, Gutter, LoungeCard, WAVE_REACTION_KIND, is_nerd_font_glyph, reaction_label,
    without_nerd_font_glyphs, wrap_chat_entry_to_lines,
};
use crate::app::common::spoiler::{self, has_spoiler};

/// The picker's choices in paint order: the key to press and the reaction
/// kind it toggles.
const REACTION_PICKER_CHOICES: [(&str, i16); 10] = [
    ("1", 1),
    ("2", 2),
    ("3", 3),
    ("4", 4),
    ("5", 5),
    ("6", 6),
    ("7", 7),
    ("8", 8),
    ("9", 9),
    ("w", WAVE_REACTION_KIND),
];
/// The gap between messages and composer: a blank breather row on top so the
/// ticker doesn't read as one more chat line, then the ticker row itself
/// hugging the composer. Two rows, always present, so the chrome never moves.
const CHAT_COMPOSER_GAP_HEIGHT: u16 = 2;
/// Below this the poll question is unreadable, so the author byline goes
/// instead: the question is what people need to answer.
const MIN_POLL_QUESTION_CELLS: usize = 12;
const AUTHOR_BADGE_SEPARATOR: &str = " ";
const FRIEND_BADGE: &str = "★";
/// Presence tag beside an author whose stream is on air right now.
const LIVE_BADGE: &str = "▶LIVE";

fn is_bot_author(username: &str) -> bool {
    matches!(
        username.trim().to_ascii_lowercase().as_str(),
        "bot" | "graybeard" | "bartender"
    )
}

/// The two marks a room's rows draw against, resolved for one room by the
/// caller. See `chat/MARKS.md`: they never feed each other,
/// so they arrive as two fields rather than one cursor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChatDividers {
    /// This session's AFK line for the room: the `new messages` rule.
    pub afk_line: Option<DateTime<Utc>>,
    /// When you last left the app on this device: the `you left` rule.
    /// Per device, not per room, so every room draws it.
    pub left_app: Option<DateTime<Utc>>,
}

// ── Dashboard chat card ─────────────────────────────────────

pub struct DashboardChatView<'a> {
    /// Recent #lounge system-feed lines (newest first), packed left to
    /// right into the composer-gap row.
    pub activity_ticker: &'a [super::state::ActivityTickerEntry],
    /// The room being shown, when it is loaded. Only its header (voice, topic,
    /// `/rules`) is read here; messages arrive separately below.
    pub room: Option<&'a ChatRoom>,
    pub messages: &'a [ChatMessage],
    /// Registered "watch me" streams; drives the stream header row and the
    /// ON AIR voice-strip state when this room has one.
    pub live_streams: &'a [crate::app::stream::registry::LiveStreamView],
    pub overlay: Option<&'a Overlay>,
    pub image_modal: Option<ImageModalView<'a>>,
    pub rows_cache: &'a mut ChatRowsCache,
    pub rows_versions: ChatRowsVersions,
    pub usernames: &'a UsernameLookup<'a>,
    pub countries: &'a HashMap<Uuid, String>,
    pub friend_user_ids: &'a HashSet<Uuid>,
    /// Users whose stream is on air; painted as the LIVE presence tag.
    pub live_user_ids: &'a HashSet<Uuid>,
    pub message_reactions: &'a HashMap<Uuid, Vec<ChatMessageReactionSummary>>,
    pub message_gilds: &'a HashMap<Uuid, ChatMessageGildSummary>,
    pub message_bug_issues: &'a HashMap<Uuid, BugIssueSummary>,
    pub dividers: ChatDividers,
    pub current_user_id: Uuid,
    pub voice_channel_id: Option<Uuid>,
    pub voice_snapshot: &'a crate::app::voice::svc::VoiceSnapshot,
    pub voice_paired_cli_supports_voice: bool,
    pub show_flag_fallback: bool,
    pub selected_message_id: Option<Uuid>,
    pub selected_image_message: bool,
    pub highlighted_message_id: Option<Uuid>,
    pub reaction_picker_active: bool,
    pub composer: &'a TextArea<'static>,
    pub composing: bool,
    /// A lounge spawn as a scene above the composer (`deadchannel/lounge`),
    /// for a runner looking at #lounge while one shows.
    pub lounge: Option<crate::app::deadchannel::lounge::ui::LoungeScene>,
    pub mention_matches: &'a [MentionMatch],
    pub mention_selected: usize,
    pub mention_active: bool,
    pub reply_author: Option<&'a str>,
    pub is_editing: bool,
    pub bonsai_glyphs: &'a HashMap<Uuid, String>,
    pub ladder_marks: &'a HashMap<Uuid, String>,
    pub chat_badges: &'a HashMap<Uuid, String>,
    pub profile_award_badges: &'a HashMap<Uuid, String>,
    pub drunk_levels: &'a HashMap<Uuid, u8>,
    /// Resolved 24h username-effect styles per author (see
    /// `common/username_effect.rs`); fg painted over the bare name only.
    pub name_flair: &'a HashMap<Uuid, ResolvedName>,
    /// Every standing runner's look and level (`app/deadchannel/runner`),
    /// for the portrait gutter and the level badge beside messages;
    /// consulted only when `room` is #deadchannel.
    pub runner_looks: &'a HashMap<Uuid, crate::app::deadchannel::runner::svc::RunnerEntry>,
    /// Away users (`common/away.rs`, resolved once a second in `tick.rs`);
    /// painted as the trailing presence badge.
    pub away_user_ids: &'a HashSet<Uuid>,
    /// Stage-2 name-flicker hit this frame (first contact,
    /// `app/deadchannel/haunt`): the message whose author label is
    /// corrupted, plus its burst seed.
    pub name_flicker: Option<(Uuid, u64)>,
    pub translations: &'a HashMap<Uuid, TranslationDisplay>,
    pub translation_hidden: &'a HashSet<Uuid>,
    pub spoilers_revealed: &'a HashSet<Uuid>,
    pub active_poll: Option<&'a ActiveChatPoll>,
    /// Receives the room whose live stream row this frame drew: where a
    /// stream may start playing by itself (`video::svc::auto_watch`).
    pub stream_room_drawn: Option<&'a std::cell::Cell<Option<Uuid>>>,
    /// The stream playing inline, when one is: the pane reserves the
    /// picture's rows under its header, whatever room it shows.
    pub stream_video: Option<crate::app::video::state::InlineSlot<'a>>,
    /// What F4 and F5 do for this session, for the stream row.
    pub stream_keys: crate::app::video::state::StreamKeys,
    pub inline_images: &'a HashMap<Uuid, InlinePreview>,
    /// News shares' #lounge cards by message id: those messages draw as
    /// the card.
    pub news_cards: &'a HashMap<Uuid, ArticleFeedItem>,
    /// The cards' video thumbnails as this terminal paints them, by
    /// article id (`news::State::pictures`).
    pub news_pictures: &'a HashMap<Uuid, Vec<Line<'static>>>,
    /// Hung Artboard pieces' #lounge cards by message id: those messages
    /// draw as the piece.
    pub gallery_cards: &'a HashMap<Uuid, GalleryPiece>,
    /// Pet spar `#lounge` cards by message id.
    pub spar_cards: &'a HashMap<Uuid, SparCard>,
    /// The viewer still has the Artboard content disclaimer on: a card
    /// names its piece without showing it.
    pub artboard_gated: bool,
    pub keep_composer_focused: bool,
    /// Cell that, when present, receives the composer block rect so mouse
    /// hit-testing in `app::input` can detect double-clicks into the bar.
    pub composer_rect_slot: Option<&'a std::cell::Cell<Option<Rect>>>,
    /// Cell that, when present, receives the top visible wrapped row for the
    /// same composer render. Click-to-cursor uses this when long drafts scroll.
    pub composer_viewport_top_slot: Option<&'a std::cell::Cell<Option<usize>>>,
    /// Cell that, when present, receives this frame's chat-scroll hit
    /// layout so `app::input` can map clicks in the message area to a
    /// message id, header segment, or inline-image row.
    pub(crate) chat_hit_slot: Option<&'a std::cell::Cell<Option<ChatHitLayout>>>,
    /// Row offset inside a selected too-tall message, plus the overflow
    /// measurement written back for the input layer.
    pub selection_scroll: Option<&'a SelectionScroll>,
}

#[derive(Clone, Copy, Debug)]
pub struct ImageModalView<'a> {
    pub message_id: Uuid,
    pub url: &'a str,
    pub preview: Option<&'a InlinePreview>,
    pub terminal_image: Option<&'a TerminalImageData>,
    pub terminal_image_protocol: Option<TerminalImageProtocol>,
}

/// Shared composer block rendering for the dashboard card, the chat page,
/// and the clubhouse footer. New composer states (editing, replying, …)
/// wire here once.
pub(crate) struct ComposerBlockView<'a> {
    pub composer: &'a TextArea<'static>,
    pub composing: bool,
    pub selected_message: bool,
    pub selected_image_message: bool,
    pub reaction_picker_active: bool,
    pub reply_author: Option<&'a str>,
    pub is_editing: bool,
    pub mention_active: bool,
    pub mention_matches: &'a [MentionMatch],
    pub mention_selected: usize,
    /// When true, Enter sends without closing the composer and Alt+S is a
    /// no-op. Drives the title-hint tier swap.
    pub keep_composer_focused: bool,
    /// Whether the composer takes keys, and if not, what focuses it.
    pub inert: ComposerInert,
    /// What the idle placeholder offers.
    pub idle_hint: ComposerIdleHint,
}

/// What an idle composer's placeholder offers. A room's composer sits over
/// its message list, so it names j/k selection; a scene's (the Clubhouse,
/// the Nightcap) sits under a floor where those keys move you, so it names
/// only how to start talking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposerIdleHint {
    Room,
    Scene,
}

/// A composer that takes no keys keeps its strip so the rows never jump,
/// and its title and placeholder say what focuses it instead of naming keys
/// that act elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposerInert {
    /// The composer takes keys (or is the screen's one composer).
    No,
    /// A Home chat tile that is not the active one: `i`, `j` and `k` act on
    /// the active tile.
    ZenTile,
}

/// Pick the longest tier whose display width fits inside a titled `Block`
/// of the given outer `block_width`. Titles sit on the top border between
/// the two corner glyphs, so the available cells are `block_width - 2`.
/// Tiers should be ordered longest → shortest; the last one is returned
/// if none fit (so include `""` as a terminal fallback).
///
/// Padding convention: any " " around the title text (" Compose … ") is
/// baked into the tier string itself, not reserved by this function. We
/// may later want to make "1 col of padding on each side" a style-guide
/// rule enforced by a layout helper (which would shift the budget to
/// `block_width - 4` and strip authored padding). For now, padding is a
/// design choice of the tier-list author. Tradeoffs either way:
///   - padding-in-string: self-documenting ("what you see is what renders")
///     and easy to vary per tier (e.g. drop padding at the tightest tier).
///   - padding-in-layout: centralized, uniform, lets the title be
///     right-aligned or centered without extra machinery.
///
/// Keeping this a free function for now — if a second caller wants the
/// same collapse behavior, promote to a `TitledCollapseBlock` widget that
/// owns the `Block` builder plus the tier list.
fn pick_title_that_fits<'a>(block_width: u16, tiers: &[&'a str]) -> &'a str {
    let available = block_width.saturating_sub(2) as usize;
    tiers
        .iter()
        .copied()
        .find(|t| text_layout::width(t) <= available)
        .unwrap_or("")
}

fn composer_title(view: &ComposerBlockView<'_>, block_width: u16) -> String {
    let picked = pick_composer_title_text(view, block_width);
    if picked.is_empty() {
        String::new()
    } else {
        format!("──{picked}")
    }
}

fn pick_composer_title_text(view: &ComposerBlockView<'_>, block_width: u16) -> String {
    match view.inert {
        ComposerInert::ZenTile => {
            return pick_title_that_fits(block_width, &[" watching ", ""]).to_string();
        }
        ComposerInert::No => {}
    }
    if !view.composing {
        return pick_title_that_fits(
            block_width,
            &[" Compose (press i) ", " (press i) ", " i ", ""],
        )
        .to_string();
    }

    if let Some(author) = view.reply_author {
        if view.keep_composer_focused {
            let long = format!(
                " Reply to @{author} (Enter send & stay, Alt+Enter/Ctrl+J newline, Esc cancel) "
            );
            let mid =
                format!(" Reply to @{author} (⏎ send & stay, Alt+⏎/Ctrl+J newline, Esc cancel) ");
            let short = format!(" Reply to @{author} (⏎ send, Esc cancel) ");
            let minimal = format!(" Reply to @{author} (Esc) ");
            let name_only = format!(" Reply to @{author} ");
            return pick_title_that_fits(
                block_width,
                &[
                    long.as_str(),
                    mid.as_str(),
                    short.as_str(),
                    minimal.as_str(),
                    name_only.as_str(),
                    " Reply ",
                    " Esc ",
                    "",
                ],
            )
            .to_string();
        }
        let long = format!(
            " Reply to @{author} (Enter send, Alt+S stay, Alt+Enter/Ctrl+J newline, Esc cancel) "
        );
        let mid =
            format!(" Reply to @{author} (⏎ send, Alt+S stay, Alt+⏎/Ctrl+J newline, Esc cancel) ");
        let short = format!(" Reply to @{author} (⏎ send, Esc cancel) ");
        let minimal = format!(" Reply to @{author} (Esc) ");
        let name_only = format!(" Reply to @{author} ");
        return pick_title_that_fits(
            block_width,
            &[
                long.as_str(),
                mid.as_str(),
                short.as_str(),
                minimal.as_str(),
                name_only.as_str(),
                " Reply ",
                " Esc ",
                "",
            ],
        )
        .to_string();
    }

    if view.is_editing {
        if view.keep_composer_focused {
            return pick_title_that_fits(
                block_width,
                &[
                    " Edit message (Enter save & stay, Alt+Enter/Ctrl+J newline, Esc cancel) ",
                    " Edit message (⏎ save & stay, Alt+⏎/Ctrl+J newline, Esc cancel) ",
                    " Edit message (⏎ save, Esc cancel) ",
                    " Edit message (Esc) ",
                    " Edit message ",
                    " Edit ",
                    " Esc ",
                    "",
                ],
            )
            .to_string();
        }
        return pick_title_that_fits(
            block_width,
            &[
                " Edit message (Enter save, Alt+S stay, Alt+Enter/Ctrl+J newline, Esc cancel) ",
                " Edit message (⏎ save, Alt+S stay, Alt+⏎/Ctrl+J newline, Esc cancel) ",
                " Edit message (⏎ save, Esc cancel) ",
                " Edit message (Esc) ",
                " Edit message ",
                " Edit ",
                " Esc ",
                "",
            ],
        )
        .to_string();
    }

    if view.keep_composer_focused {
        return pick_title_that_fits(
            block_width,
            &[
                " Compose (Enter send & stay, Alt+Enter/Ctrl+J newline, Esc cancel) ",
                " (Enter send & stay, Alt+Enter/Ctrl+J newline, Esc cancel) ",
                " (⏎ send & stay, Alt+⏎/Ctrl+J newline, Esc cancel) ",
                " Compose (Enter send, Esc cancel) ",
                " (⏎ send, Esc cancel) ",
                " (Esc cancel) ",
                " Esc ",
                "",
            ],
        )
        .to_string();
    }

    pick_title_that_fits(
        block_width,
        &[
            " Compose (Enter send, Alt+S stay, Alt+Enter/Ctrl+J newline, Esc cancel) ",
            " (Enter send, Alt+S stay, Alt+Enter/Ctrl+J newline, Esc cancel) ",
            " (⏎ send, Alt+S stay, Alt+⏎/Ctrl+J newline, Esc cancel) ",
            " Compose (Enter send, Esc cancel) ",
            " (⏎ send, Esc cancel) ",
            " (Esc cancel) ",
            " Esc ",
            "",
        ],
    )
    .to_string()
}

fn reaction_picker_choice_width(key: &str, kind: i16) -> usize {
    Span::raw(key).width() + 1 + Span::raw(reaction_label(kind)).width()
}

fn reaction_picker_custom_width() -> usize {
    Span::raw("0 icon").width()
}

fn push_reaction_picker_choice(
    reaction_spans: &mut Vec<Span<'static>>,
    dim: Style,
    key: &'static str,
    kind: i16,
) {
    reaction_spans.push(Span::styled(
        key,
        Style::default()
            .fg(theme::AMBER())
            .add_modifier(Modifier::BOLD),
    ));
    reaction_spans.push(Span::styled(" ", dim));
    reaction_spans.push(Span::styled(reaction_label(kind), dim));
}

fn reaction_picker_placeholder_lines(dim: Style, width: usize) -> Vec<Line<'static>> {
    let available_width = width.max(1);
    let mut lines = Vec::new();
    let mut current_spans = Vec::new();
    let mut current_width = 0usize;

    for (key, kind) in REACTION_PICKER_CHOICES {
        let separator_width = usize::from(!current_spans.is_empty()) * 2;
        let choice_width = reaction_picker_choice_width(key, kind);
        if !current_spans.is_empty()
            && current_width + separator_width + choice_width > available_width
        {
            lines.push(Line::from(std::mem::take(&mut current_spans)));
            current_width = 0;
        }
        if !current_spans.is_empty() {
            current_spans.push(Span::styled("  ", dim));
            current_width += 2;
        }
        push_reaction_picker_choice(&mut current_spans, dim, key, kind);
        current_width += choice_width;
    }

    let separator_width = usize::from(!current_spans.is_empty()) * 2;
    let custom_width = reaction_picker_custom_width();
    if !current_spans.is_empty() && current_width + separator_width + custom_width > available_width
    {
        lines.push(Line::from(std::mem::take(&mut current_spans)));
        current_width = 0;
    }
    if !current_spans.is_empty() {
        current_spans.push(Span::styled("  ", dim));
        current_width += 2;
    }
    current_spans.push(Span::styled(
        "0",
        Style::default()
            .fg(theme::AMBER())
            .add_modifier(Modifier::BOLD),
    ));
    current_spans.push(Span::styled(" icon", dim));
    current_width += custom_width;

    let owner_hint_width = 8;
    if !current_spans.is_empty() && current_width + owner_hint_width > available_width {
        lines.push(Line::from(std::mem::take(&mut current_spans)));
    } else if !current_spans.is_empty() {
        current_spans.push(Span::styled("  ", dim));
    }
    current_spans.push(Span::styled(
        "f",
        Style::default()
            .fg(theme::AMBER())
            .add_modifier(Modifier::BOLD),
    ));
    current_spans.push(Span::styled(" list", dim));

    lines.push(Line::from(current_spans));
    lines
}

fn empty_composer_placeholder(view: &ComposerBlockView<'_>, width: usize) -> Paragraph<'static> {
    let dim = Style::default().fg(theme::TEXT_DIM());

    match view.inert {
        ComposerInert::ZenTile => {
            return Paragraph::new(Line::from(Span::styled(
                "Alt+arrows or a click focus this tile · i writes",
                dim,
            )));
        }
        ComposerInert::No => {}
    }

    if view.composing {
        return Paragraph::new(Line::from(vec![
            Span::styled("T", theme::punch_through(theme::TEXT_DIM())),
            Span::styled("ype a message...", dim),
        ]));
    }

    let placeholder = if view.reaction_picker_active {
        reaction_picker_placeholder_lines(dim, width)
    } else if view.selected_image_message {
        vec![Line::from(Span::styled(
            "f react · r reply · e edit · d delete · p profile · c copy · Enter view image",
            dim,
        ))]
    } else if view.selected_message {
        vec![Line::from(Span::styled(
            "f react · r reply · e edit · d delete · g gild · p profile · t translate · Enter jump to reply",
            dim,
        ))]
    } else {
        let hint = match view.idle_hint {
            ComposerIdleHint::Room => {
                "Type a message · j/k select · Ctrl+] icon picker · or just ask @bot about anything"
            }
            ComposerIdleHint::Scene => "Press i to say something · Ctrl+] icon picker",
        };
        vec![Line::from(Span::styled(hint, dim))]
    };

    Paragraph::new(placeholder)
}

pub(crate) fn draw_composer_block(frame: &mut Frame, area: Rect, view: &ComposerBlockView<'_>) {
    let composer_title = composer_title(view, area.width);
    let composer_style = if view.composing {
        Style::default().fg(theme::BORDER_ACTIVE())
    } else {
        Style::default().fg(theme::BORDER())
    };
    let composer_block = Block::default()
        .title(composer_title.as_str())
        .borders(Borders::TOP | Borders::BOTTOM)
        .border_style(composer_style);
    let composer_inner = composer_block.inner(area);
    frame.render_widget(composer_block, area);

    let text_area = horizontal_inset(composer_inner, 1);

    if view.composer.is_empty() && !view.mention_active {
        frame.render_widget(
            empty_composer_placeholder(view, text_area.width as usize),
            text_area,
        );
    } else {
        frame.render_widget(view.composer, text_area);
    }

    if view.mention_active {
        draw_mention_autocomplete(frame, area, view.mention_matches, view.mention_selected);
    }
}

fn horizontal_inset(rect: Rect, pad: u16) -> Rect {
    let pad = pad.min(rect.width / 2);
    Rect {
        x: rect.x + pad,
        y: rect.y,
        width: rect.width.saturating_sub(pad * 2),
        height: rect.height,
    }
}

/// Replay of ratatui-textarea's `next_scroll_top` minimal-scroll rule: the
/// viewport only moves when the cursor would leave it, otherwise it keeps the
/// previous top. `prev_top` must come from the previous render of the same
/// composer (the slot persists across frames, see `ChatState`); feeding it a
/// fresh `None` every frame would bottom-anchor the result at the cursor and
/// drift from the widget's real viewport.
fn next_composer_viewport_top(
    prev_top: Option<usize>,
    cursor_row: usize,
    visible_rows: u16,
) -> usize {
    let prev_top = prev_top.unwrap_or(0);
    let visible_rows = usize::from(visible_rows).max(1);
    if cursor_row < prev_top {
        cursor_row
    } else if prev_top.saturating_add(visible_rows) <= cursor_row {
        cursor_row + 1 - visible_rows
    } else {
        prev_top
    }
}

fn record_composer_mouse_target(
    composer: &TextArea<'static>,
    composer_area: Rect,
    rect_slot: Option<&std::cell::Cell<Option<Rect>>>,
    viewport_top_slot: Option<&std::cell::Cell<Option<usize>>>,
) {
    if let Some(slot) = rect_slot {
        slot.set(Some(composer_area));
    }
    if let Some(slot) = viewport_top_slot {
        let visible_rows = composer_area.height.saturating_sub(2);
        let top =
            next_composer_viewport_top(slot.get(), composer.screen_cursor().row, visible_rows);
        slot.set(Some(top));
    }
}

pub(crate) fn chat_composer_lines_for_height(textarea: &TextArea<'static>, width: usize) -> usize {
    let text = textarea.lines().join("\n");
    composer_line_count(&text, width)
}

pub(crate) fn chat_composer_placeholder_lines(
    composer: &TextArea<'static>,
    mention_active: bool,
    reaction_picker_active: bool,
    width: usize,
) -> usize {
    if composer.is_empty() && !mention_active && reaction_picker_active {
        reaction_picker_placeholder_lines(Style::default(), width).len()
    } else {
        0
    }
}

pub(crate) fn composer_placeholder_lines(view: &ComposerBlockView<'_>, width: usize) -> usize {
    chat_composer_placeholder_lines(
        view.composer,
        view.mention_active,
        view.reaction_picker_active,
        width,
    )
}

/// Vertical layout for an embedded chat (Home's watching tiles, house tables,
/// daily boards): messages fill, one blank breather, then the composer. These
/// surfaces draw no activity ticker, so its row goes to the messages.
fn split_chat_and_composer(area: Rect, composer_height: u16) -> (Rect, Rect) {
    let layout = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(composer_height),
    ])
    .split(area);
    (layout[0], layout[2])
}

/// Vertical layout for a chat surface: messages fill, then a blank breather,
/// then the one-row activity ticker hugging the composer. Returns
/// `(messages, ticker, composer)`.
/// Messages, the ticker row, the lounge scene (`scene_height` rows, zero
/// when nothing is in the channel), and the composer, top to bottom.
fn split_chat_ticker_and_composer(
    area: Rect,
    scene_height: u16,
    composer_height: u16,
) -> (Rect, Rect, Rect, Rect) {
    let layout = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(CHAT_COMPOSER_GAP_HEIGHT.saturating_sub(1)),
        Constraint::Length(1),
        Constraint::Length(scene_height),
        Constraint::Length(composer_height),
    ])
    .split(area);
    (layout[0], layout[2], layout[3], layout[4])
}

/// The lounge's scene (`deadchannel/lounge`) in its rows above the
/// composer: the hitters against the spawn, and the words beside them.
fn draw_lounge_scene(
    frame: &mut Frame,
    area: Rect,
    scene: &crate::app::deadchannel::lounge::ui::LoungeScene,
) {
    if area.is_empty() {
        return;
    }
    frame.render_widget(Paragraph::new(scene.rows.to_vec()), area);
}

/// A room's pinned headline (`headline.rs`) as the room's tile title draws
/// it: the headline's first line, then its key on the tile where the key
/// works. The tile tree places it on the title row (`zen/ui.rs`); how it
/// reads is decided here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PinTitle<'a> {
    pub line: &'a str,
    /// Whether `o` goes to the message from here: on the page's chat only,
    /// the one tile whose keys are live. A tile that only watches a room
    /// shows the line without naming a key nothing answers.
    pub keyed: bool,
}

/// The fewest cells of a pinned line worth drawing: under it the cut says
/// nothing and the title is better left a plain rule.
const PIN_TITLE_MIN_COLS: usize = 12;

impl PinTitle<'_> {
    /// The pin fitted to `width` cells, a space of air on each side, the
    /// line cut with an ellipsis and the key never cut. `None` when the
    /// title has no room for a readable piece of it.
    pub(crate) fn fitted(&self, width: usize) -> Option<Line<'static>> {
        let key = match self.keyed {
            true => hint_line(&[("o", "open")]),
            false => Line::default(),
        };
        let room = width.checked_sub(2 + key.width())?;
        if room < PIN_TITLE_MIN_COLS {
            return None;
        }
        let mut spans = vec![
            Span::raw(" "),
            Span::styled(
                text_layout::ellipsize(self.line, room),
                Style::default().fg(theme::TEXT()),
            ),
        ];
        spans.extend(key.spans);
        spans.push(Span::raw(" "));
        Some(Line::from(spans))
    }
}

/// The one-row #lounge activity ticker rendered in the composer gap. The
/// queue packs left to right, newest first — each event as `text (5m)` with
/// faint `·` separators — until the row is full; whatever doesn't fit is
/// simply not shown (the queue is sized to outfill the row). It gets its own
/// one-row slot hugging the composer, with a blank breather higher up. The slot always exists, so the chrome
/// never moves; an empty queue just leaves it blank.
fn draw_activity_ticker(
    frame: &mut Frame,
    area: Rect,
    entries: &[super::state::ActivityTickerEntry],
) {
    if entries.is_empty() || area.is_empty() {
        return;
    }
    // Paint only the bottom row of the gap; the row(s) above stay blank.
    let area = Rect {
        y: area.bottom().saturating_sub(1),
        height: 1,
        ..area
    };
    let text_style = Style::default()
        .fg(theme::TEXT_DIM())
        .add_modifier(Modifier::ITALIC);
    let faint = Style::default().fg(theme::TEXT_FAINT());
    let width = area.width as usize;

    let mut spans = vec![Span::raw(" "), Span::styled("· ", faint)];
    let mut used = 3usize;
    for (i, entry) in entries.iter().enumerate() {
        let stamp = format!(
            " ({})",
            crate::app::common::primitives::format_relative_time_short(entry.at)
        );
        let cost = text_layout::width(&entry.text) + text_layout::width(&stamp);
        if i > 0 {
            if used + 3 + cost > width {
                break;
            }
            spans.push(Span::styled(" · ", faint)); // sep
            used += 3;
        }
        // The newest entry always shows, truncated to fit if it must.
        let budget = width.saturating_sub(used + text_layout::width(&stamp));
        let text = if i == 0 {
            text_layout::ellipsize(&entry.text, budget)
        } else {
            entry.text.clone()
        };
        used += text_layout::width(&text) + text_layout::width(&stamp);
        spans.push(Span::styled(text, text_style));
        spans.push(Span::styled(stamp, faint));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn split_poll_and_messages(area: Rect, poll: Option<&ActiveChatPoll>) -> (Option<Rect>, Rect) {
    let Some(poll) = poll else {
        return (None, area);
    };
    if area.width < 24 {
        return (None, area);
    }
    // One row per option, plus the top and bottom borders.
    let poll_height = poll.options.len().max(1) as u16 + 2;
    // Keep at least a few rows for the conversation itself.
    if area.height < poll_height + 3 {
        return (None, area);
    }
    let split = Layout::vertical([Constraint::Length(poll_height), Constraint::Min(1)]).split(area);
    (Some(split[0]), split[1])
}

fn draw_poll_strip(frame: &mut Frame, area: Rect, poll: &ActiveChatPoll) {
    let bg = Style::default().bg(theme::BG_CANVAS());
    let inner_width = area.width.saturating_sub(2) as usize;

    let total_votes = poll
        .options
        .iter()
        .map(|option| option.vote_count.max(0))
        .sum::<i64>();

    // Top border: question on the left, countdown + tally on the right.
    let remaining_secs = (poll.poll.ends_at - Utc::now()).num_seconds();
    let meta_spans = poll_meta_spans(remaining_secs, total_votes);
    let meta_width: usize = meta_spans
        .iter()
        .map(|span| text_layout::width(span.content.as_ref()))
        .sum();
    let (question, byline) = poll_title_parts(
        poll.poll.question.as_str(),
        poll.author_username.as_deref(),
        meta_width,
        inner_width,
    );
    let title_left = Line::from(vec![
        Span::styled(
            format!(" Poll · {question}"),
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(byline, Style::default().fg(theme::TEXT_DIM())),
        Span::styled(
            " ",
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        ),
    ]);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()))
        .style(bg)
        .title_top(title_left)
        .title_top(Line::from(meta_spans).right_aligned());
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if poll.options.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " No options yet ",
                Style::default().fg(theme::TEXT_DIM()),
            )))
            .style(bg),
            inner,
        );
        return;
    }

    // Shared column widths so every row's slider starts and ends in the
    // same place regardless of label length or vote tally.
    let max_label = poll
        .options
        .iter()
        .map(|option| text_layout::width(option.label.as_str()))
        .max()
        .unwrap_or(4);
    let stats: Vec<String> = poll
        .options
        .iter()
        .map(|option| poll_stat_text(option.vote_count.max(0), total_votes))
        .collect();
    let stats_width = stats
        .iter()
        .map(|stat| text_layout::width(stat.as_str()))
        .max()
        .unwrap_or(0);

    let (label_width, bar_width) = poll_row_widths(max_label, stats_width, inner_width);

    let lines: Vec<Line<'static>> = poll
        .options
        .iter()
        .zip(stats.iter())
        .map(|(option, stat)| {
            poll_option_row(
                option,
                stat,
                poll.my_vote_option_id == Some(option.id),
                total_votes,
                label_width,
                bar_width,
                stats_width,
            )
        })
        .collect();

    frame.render_widget(Paragraph::new(lines).style(bg), inner);
}

/// Right-aligned border meta: "ends in 9m · 2 votes".
fn poll_meta_spans(remaining_secs: i64, total_votes: i64) -> Vec<Span<'static>> {
    let dim = Style::default().fg(theme::TEXT_DIM());
    let faint = Style::default().fg(theme::TEXT_FAINT());
    let mut spans = vec![Span::styled(" ", dim)];
    if remaining_secs <= 0 {
        spans.push(Span::styled("ended", faint));
    } else {
        spans.push(Span::styled("ends in ", dim));
        spans.push(Span::styled(
            format_poll_remaining(remaining_secs),
            Style::default().fg(theme::AMBER()),
        ));
    }
    spans.push(Span::styled(" · ", faint));
    spans.push(Span::styled(
        format!(
            "{total_votes} vote{}",
            if total_votes == 1 { "" } else { "s" }
        ),
        dim,
    ));
    spans.push(Span::styled(" ", dim));
    spans
}

fn format_poll_remaining(secs: i64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", (secs + 59) / 60)
    } else {
        format!("{}h", (secs + 3599) / 3600)
    }
}

/// Split the poll strip's left title into the (possibly truncated) question and
/// the author byline, given the width the right-aligned countdown already took.
///
/// The byline says who started the poll, so it is answerable to someone rather
/// than arriving out of nowhere (user feedback). It is the half that gets
/// dropped when the strip cannot carry both: the question is what people have
/// to read in order to vote.
fn poll_title_parts(
    question: &str,
    author: Option<&str>,
    meta_width: usize,
    inner_width: usize,
) -> (String, String) {
    // Reserve the meta title, the " Poll · " + trailing-space chrome (9
    // cells), and a 1-cell gap so a long question never collides with the
    // right-aligned countdown.
    let chrome_width = meta_width + 10;
    let byline = author
        .map(|author| format!(" · @{author}"))
        .unwrap_or_default();
    let with_byline =
        inner_width.saturating_sub(chrome_width + text_layout::width(byline.as_str()));
    if !byline.is_empty() && with_byline >= MIN_POLL_QUESTION_CELLS {
        return (text_layout::ellipsize(question, with_byline), byline);
    }
    let budget = inner_width.saturating_sub(chrome_width).max(4);
    (text_layout::ellipsize(question, budget), String::new())
}

fn poll_stat_text(count: i64, total: i64) -> String {
    let pct = if total > 0 {
        ((count * 100 + total / 2) / total).clamp(0, 100)
    } else {
        0
    };
    format!("{count} · {pct}%")
}

fn poll_row_widths(
    max_label_width: usize,
    stats_width: usize,
    inner_width: usize,
) -> (usize, usize) {
    // pad(1) marker(1) key(2) sp(1) label sp(1) bar sp(1) stats pad(1).
    const FIXED: usize = 8;
    const MIN_LABEL: usize = 3;
    const MIN_BAR: usize = 1;

    let label_capacity = inner_width.saturating_sub(stats_width + FIXED + MIN_BAR);
    let label_width = max_label_width
        .max(MIN_LABEL)
        .min(label_capacity.max(MIN_LABEL));
    let bar_width = inner_width
        .saturating_sub(label_width + stats_width + FIXED)
        .max(MIN_BAR);

    (label_width, bar_width)
}

/// A single option as a labelled horizontal slider:
/// `▸ va yes        ███████░░░░░░░  2 · 100%`
fn poll_option_row(
    option: &ChatPollOptionSummary,
    stat: &str,
    selected: bool,
    total: i64,
    label_width: usize,
    bar_width: usize,
    stats_width: usize,
) -> Line<'static> {
    let count = option.vote_count.max(0);
    let filled = if total > 0 {
        (((count * bar_width as i64) + total / 2) / total).clamp(0, bar_width as i64) as usize
    } else {
        0
    };

    let accent = if selected {
        theme::SUCCESS()
    } else {
        theme::AMBER()
    };
    let fill_style = Style::default().fg(if selected {
        theme::SUCCESS()
    } else {
        theme::AMBER_GLOW()
    });
    let empty_style = Style::default().fg(theme::TEXT_FAINT());
    let label_style = if selected {
        Style::default()
            .fg(theme::TEXT_BRIGHT())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme::TEXT())
    };

    let marker = if selected {
        Span::styled(
            "▸",
            Style::default()
                .fg(theme::SUCCESS())
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::raw(" ")
    };

    let label = text_layout::pad_right(
        &text_layout::ellipsize(&option.label, label_width),
        label_width,
    );
    let stat_cell = text_layout::pad_left(stat, stats_width);

    Line::from(vec![
        Span::raw(" "),
        marker,
        Span::styled(
            poll_option_key(option.position),
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(label, label_style),
        Span::raw(" "),
        Span::styled("█".repeat(filled), fill_style),
        Span::styled("░".repeat(bar_width.saturating_sub(filled)), empty_style),
        Span::raw(" "),
        Span::styled(stat_cell, Style::default().fg(theme::TEXT_DIM())),
        Span::raw(" "),
    ])
}

fn poll_option_key(position: i32) -> String {
    match position {
        1 => "va".to_string(),
        2 => "vb".to_string(),
        3 => "vc".to_string(),
        4 => "vd".to_string(),
        _ => format!("v{position}"),
    }
}

pub fn draw_dashboard_chat_card(
    frame: &mut Frame,
    area: Rect,
    view: DashboardChatView<'_>,
    terminal_images: &mut TerminalImageFrame,
) {
    let composer_text_width = area.width.saturating_sub(2).max(1) as usize;
    let total_composer_lines = chat_composer_lines_for_height(view.composer, composer_text_width)
        .max(composer_placeholder_lines(
            &ComposerBlockView {
                composer: view.composer,
                composing: view.composing,
                selected_message: view.selected_message_id.is_some(),
                selected_image_message: view.selected_image_message,
                reaction_picker_active: view.reaction_picker_active,
                reply_author: view.reply_author,
                is_editing: view.is_editing,
                mention_active: view.mention_active,
                mention_matches: view.mention_matches,
                mention_selected: view.mention_selected,
                keep_composer_focused: view.keep_composer_focused,
                inert: ComposerInert::No,
                idle_hint: ComposerIdleHint::Room,
            },
            composer_text_width,
        ));
    let visible_composer_lines = total_composer_lines.min(5);
    let composer_height = visible_composer_lines as u16 + 2;
    let scene_height = match view.lounge {
        Some(_) => crate::app::deadchannel::lounge::ui::SCENE_HEIGHT,
        None => 0,
    };
    let (mut messages_area, ticker_area, scene_area, composer_area) =
        split_chat_ticker_and_composer(area, scene_height, composer_height);
    draw_activity_ticker(frame, ticker_area, view.activity_ticker);
    if let Some(scene) = &view.lounge {
        draw_lounge_scene(frame, scene_area, scene);
    }
    // The Lounge gets the same header block as every other room: voice state
    // and the topic in one place, rather than a bare voice strip.
    let room_stream = view.room.and_then(|room| {
        view.live_streams
            .iter()
            .find(|stream| stream.room_id == room.id)
    });
    let voice = view
        .voice_channel_id
        .map(|room_id| crate::app::voice::ui::VoiceRoomView {
            snapshot: view.voice_snapshot,
            room_id,
            current_user_id: view.current_user_id,
            paired_cli_supports_voice: view.voice_paired_cli_supports_voice,
            on_air: room_stream.map(stream_on_air_view),
        });
    messages_area = draw_room_header(
        frame,
        messages_area,
        RoomHeader {
            stream: view.room.and_then(|room| {
                view.live_streams
                    .iter()
                    .find(|stream| stream.room_id == room.id)
            }),
            drawn: view.stream_room_drawn,
            video: view
                .room
                .and_then(|room| view.stream_video?.in_room(room.id)),
            messages_in_use: view.overlay.is_some()
                || view.image_modal.is_some()
                || view.mention_active
                || view.selected_message_id.is_some(),
            keys: view.stream_keys,
            voice,
            row: view.room.and_then(room_topic).map(|text| TopicRow {
                text,
                has_rules: view.room.is_some_and(room_has_rules),
            }),
        },
    );
    let (poll_area, messages_area) = split_poll_and_messages(messages_area, view.active_poll);

    let lines: Vec<Line<'static>>;
    let mut chat_hits: Option<Vec<ChatRowHit>> = None;
    if view.messages.is_empty() {
        // The pad cell every message row opens with, so the placeholder
        // sits in the message text's column.
        lines = vec![Line::from(vec![
            Span::raw(" "),
            Span::styled("No messages yet.", Style::default().fg(theme::TEXT_DIM())),
        ])];
    } else {
        let height = messages_area.height.max(1) as usize;
        let width = messages_area.width.max(1) as usize;
        ensure_chat_rows_cache(
            view.rows_cache,
            view.messages.iter().collect(),
            width,
            ChatRowsContext {
                versions: view.rows_versions,
                current_user_id: view.current_user_id,
                live_user_ids: view.live_user_ids,
                show_flag_fallback: view.show_flag_fallback,
                usernames: view.usernames,
                countries: view.countries,
                friend_user_ids: view.friend_user_ids,
                bonsai_glyphs: view.bonsai_glyphs,
                ladder_marks: view.ladder_marks,
                chat_badges: view.chat_badges,
                profile_award_badges: view.profile_award_badges,
                message_reactions: view.message_reactions,
                message_gilds: view.message_gilds,
                message_bug_issues: view.message_bug_issues,
                inline_images: view.inline_images,
                news_cards: view.news_cards,
                news_pictures: view.news_pictures,
                gallery_cards: view.gallery_cards,
                spar_cards: view.spar_cards,
                artboard_gated: view.artboard_gated,
                dividers: view.dividers,
                drunk_levels: view.drunk_levels,
                name_flair: view.name_flair,
                away_user_ids: view.away_user_ids,
                name_flicker: view.name_flicker,
                translations: view.translations,
                translation_hidden: view.translation_hidden,
                spoilers_revealed: view.spoilers_revealed,
                runner_looks: view
                    .room
                    .filter(|room| super::state::room_shows_portraits(room))
                    .map(|_| view.runner_looks),
            },
        );
        let visible = visible_chat_rows(
            view.rows_cache,
            view.selected_message_id,
            view.highlighted_message_id,
            height,
            view.selection_scroll,
        );
        lines = visible.lines;
        chat_hits = Some(visible.hits);
    }

    if let Some(poll) = view.active_poll
        && let Some(poll_area) = poll_area
    {
        draw_poll_strip(frame, poll_area, poll);
    }
    frame.render_widget(Paragraph::new(lines), messages_area);
    // Only publish the chat-scroll hit layout when nothing is painted on
    // top of the messages (overlay or image modal) — those intercept
    // clicks via their own input paths, so a stale layout here would
    // route clicks to the wrong target.
    if let (Some(slot), Some(hits)) = (view.chat_hit_slot, chat_hits)
        && view.overlay.is_none()
        && view.image_modal.is_none()
    {
        slot.set(Some(ChatHitLayout {
            content: messages_area,
            rows: hits,
        }));
    }
    if let Some(overlay) = view.overlay {
        draw_overlay(frame, messages_area, overlay);
    }
    if let Some(image_modal) = view.image_modal {
        draw_image_modal(frame, messages_area, image_modal, terminal_images);
    }

    draw_composer_block(
        frame,
        composer_area,
        &ComposerBlockView {
            composer: view.composer,
            composing: view.composing,
            selected_message: view.selected_message_id.is_some(),
            selected_image_message: view.selected_image_message,
            reaction_picker_active: view.reaction_picker_active,
            reply_author: view.reply_author,
            is_editing: view.is_editing,
            mention_active: view.mention_active,
            mention_matches: view.mention_matches,
            mention_selected: view.mention_selected,
            keep_composer_focused: view.keep_composer_focused,
            inert: ComposerInert::No,
            idle_hint: ComposerIdleHint::Room,
        },
    );
    record_composer_mouse_target(
        view.composer,
        composer_area,
        view.composer_rect_slot,
        view.composer_viewport_top_slot,
    );
}

// ── Chat rows cache & scroll ────────────────────────────────

struct ChatRowsContext<'a> {
    versions: ChatRowsVersions,
    current_user_id: Uuid,
    /// Users whose stream is on air; painted as the LIVE presence tag.
    live_user_ids: &'a HashSet<Uuid>,
    show_flag_fallback: bool,
    usernames: &'a UsernameLookup<'a>,
    countries: &'a HashMap<Uuid, String>,
    friend_user_ids: &'a HashSet<Uuid>,
    bonsai_glyphs: &'a HashMap<Uuid, String>,
    ladder_marks: &'a HashMap<Uuid, String>,
    chat_badges: &'a HashMap<Uuid, String>,
    profile_award_badges: &'a HashMap<Uuid, String>,
    message_reactions: &'a HashMap<Uuid, Vec<ChatMessageReactionSummary>>,
    message_gilds: &'a HashMap<Uuid, ChatMessageGildSummary>,
    message_bug_issues: &'a HashMap<Uuid, BugIssueSummary>,
    inline_images: &'a HashMap<Uuid, InlinePreview>,
    /// News shares' #lounge cards by message id (`news::State::lounge_cards`):
    /// those messages draw as the card.
    news_cards: &'a HashMap<Uuid, ArticleFeedItem>,
    /// The cards' video thumbnails as this terminal paints them, by
    /// article id (`news::State::pictures`).
    news_pictures: &'a HashMap<Uuid, Vec<Line<'static>>>,
    /// Hung Artboard pieces' #lounge cards by message id: those messages
    /// draw as the piece.
    gallery_cards: &'a HashMap<Uuid, GalleryPiece>,
    spar_cards: &'a HashMap<Uuid, SparCard>,
    /// The viewer still has the Artboard content disclaimer on: a card
    /// names its piece without showing it.
    artboard_gated: bool,
    dividers: ChatDividers,
    /// Per-author drunk levels (1-4) for the tavern glow under usernames.
    drunk_levels: &'a HashMap<Uuid, u8>,
    /// Resolved 24h username-effect styles per author.
    name_flair: &'a HashMap<Uuid, ResolvedName>,
    away_user_ids: &'a HashSet<Uuid>,
    name_flicker: Option<(Uuid, u64)>,
    translations: &'a HashMap<Uuid, TranslationDisplay>,
    translation_hidden: &'a HashSet<Uuid>,
    spoilers_revealed: &'a HashSet<Uuid>,
    /// `Some` only while `state::room_shows_portraits` says so for the
    /// rendered room: the list keeps a portrait gutter on the right of
    /// every entry and paints each author's face beside their block
    /// (`app/deadchannel/runner`). The gutter code below is room-agnostic;
    /// `None` leaves the rows exactly what they were.
    runner_looks: Option<&'a HashMap<Uuid, crate::app::deadchannel::runner::svc::RunnerEntry>>,
}

// ── Mouse hit-test types ────────────────────────────────────
//
// These describe the geometry of the painted chat scroll so `app::input`
// can resolve a click coordinate into a concrete action (select a
// message, open a profile, open the shop on Badges/Flags, open an image
// modal, etc.) without re-running the row builder.
//
// `ChatHitLayout::rows` is aligned 1:1 with the painted screen rows
// returned by `visible_chat_rows` — including the leading blank padding
// rows it inserts when content is shorter than the viewport — so a
// click at screen-row `y - content.y` is a direct index.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeaderTarget {
    /// Username, friend badge, special badges, bonsai glyph, or BRB
    /// badge — anything author-identifying. Resolves to the profile modal
    /// (debounced; a fast second click instead inserts a mention).
    Profile,
    /// The currently equipped chat-shop badge. Resolves to the Hub
    /// Shop opened on the Badges sub-store.
    StoreBadge,
    /// The currently equipped chat flag. Resolves to the Hub Shop opened
    /// on the Flags sub-store.
    StoreFlag,
    /// The dearest burn milestone this author owns. Resolves to the Hub Shop
    /// opened on the Ultimates sub-store, where the ladder is sold.
    StoreMilestone,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct HeaderSegment {
    /// Inclusive start column relative to the painted line's first cell
    /// (i.e. column 0 is the leading pad cell).
    pub start_col: u16,
    /// Exclusive end column.
    pub end_col: u16,
    pub target: HeaderTarget,
}

impl HeaderSegment {
    /// `true` when `col` falls inside this segment's half-open
    /// `[start_col, end_col)` range. Used by the chat-scroll click
    /// dispatcher to map a click column onto a username/badge target.
    pub(crate) fn contains(&self, col: u16) -> bool {
        col >= self.start_col && col < self.end_col
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) enum ChatRowKind {
    /// Blank padding row (top viewport pad or the separator line
    /// between distinct authors). Clicks fall through.
    #[default]
    None,
    /// Body / reaction-footer row. Clicks select the message.
    Body,
    /// Inline image preview row. Clicks open the image modal.
    Image,
    /// Author header row. Segments tell which sub-region was clicked.
    Header(Vec<HeaderSegment>),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ChatRowHit {
    pub message_id: Option<Uuid>,
    pub kind: ChatRowKind,
}

#[derive(Clone, Debug)]
pub(crate) struct ChatHitLayout {
    /// The rect the message paragraph was painted into. For block-bordered
    /// surfaces this is the inner content rect, not the bordered frame.
    pub content: Rect,
    /// One entry per painted screen row, top to bottom.
    pub rows: Vec<ChatRowHit>,
}

/// Compact per-`all_rows` row classification used internally by
/// `ChatRowsCache`. Lifted into a full `ChatRowKind` (which carries the
/// header segments) when building the per-frame `ChatHitLayout`.
#[derive(Clone, Copy, Debug, Default)]
enum RowKindLite {
    #[default]
    Blank,
    Header,
    Body,
    Image,
}

/// Why a chat message is painted with a background wash: it mentions you,
/// it is a reply to a message you wrote, or it is a headline the house
/// posted (`headline.rs`). Messages you wrote yourself never qualify, so
/// talking about yourself does not light up the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChatAttention {
    Mention,
    Reply,
    Headline,
}

/// Counter inputs that decide chat row cache validity. `room_version` bumps
/// on any message-store change in the rendered room (new message, edit,
/// delete, tail merge, reactions); the two epochs bump when author context
/// (usernames, badges, glyphs, drunk levels, name styles, AFK, images)
/// changes on the chat state or the app respectively. Comparing these is the
/// whole per-frame validity check; nothing hashes message bodies anymore.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ChatRowsVersions {
    pub room_id: Option<Uuid>,
    pub room_version: u64,
    pub chat_ctx_epoch: u64,
    pub app_ctx_epoch: u64,
}

/// Full cache key: the counters plus the cheap render inputs that also shape
/// the painted rows. The minute stamp keeps relative timestamps ("5 mins
/// ago") fresh.
#[derive(Clone, Copy, PartialEq, Debug)]
struct ChatRowsCacheKey {
    versions: ChatRowsVersions,
    width: usize,
    theme: theme::ThemeKind,
    minute: i64,
    dividers: ChatDividers,
    current_user_id: Uuid,
    show_flag_fallback: bool,
    name_flicker: Option<(Uuid, u64)>,
    artboard_gated: bool,
}

#[derive(Default)]
pub struct ChatRowsCache {
    key: Option<ChatRowsCacheKey>,
    all_rows: Vec<Line<'static>>,
    selected_ranges: HashMap<Uuid, (usize, usize)>,
    highlighted_ranges: HashMap<Uuid, (usize, usize)>,
    /// Parallel to `all_rows`: the background wash each row should get, if
    /// any. `None` on rows belonging to messages that neither mention you nor
    /// reply to you, and on the blank separator and divider rows.
    row_attention: Vec<Option<ChatAttention>>,
    /// Parallel to `all_rows`: which message id owns each painted row.
    /// `None` on the blank separator inserted between distinct authors.
    row_message: Vec<Option<Uuid>>,
    /// Parallel to `all_rows`: row classification for hit-testing.
    row_kind: Vec<RowKindLite>,
    /// Per-message header column ranges. Only populated when the message
    /// emits a header row (non-news, non-continuation).
    header_segments: HashMap<Uuid, Vec<HeaderSegment>>,
}

fn chat_rows_cache_key(ctx: &ChatRowsContext<'_>, width: usize) -> ChatRowsCacheKey {
    ChatRowsCacheKey {
        versions: ctx.versions,
        width,
        theme: theme::current_kind(),
        // Current minute so relative timestamps ("5 mins ago") stay fresh.
        minute: chrono::Utc::now().timestamp() / 60,
        dividers: ctx.dividers,
        current_user_id: ctx.current_user_id,
        show_flag_fallback: ctx.show_flag_fallback,
        name_flicker: ctx.name_flicker,
        artboard_gated: ctx.artboard_gated,
    }
}

/// The `new messages` rule, one builder for every surface (live tail,
/// history modal) so the styles cannot drift. Heavy rule in the accent
/// colour, not a dim light one: the unread boundary is the row people scan
/// for, and the old faint `─` lost itself among the message bodies (user
/// feedback).
pub(crate) fn new_messages_divider_line(width: usize) -> Line<'static> {
    let label = " new messages ";
    let rule_width = width.saturating_sub(label.len()).max(2);
    let left = rule_width / 2;
    let right = rule_width.saturating_sub(left);
    let style = Style::default().fg(theme::AMBER());
    Line::from(vec![
        Span::styled("━".repeat(left), style),
        Span::styled(label, style.add_modifier(Modifier::BOLD)),
        Span::styled("━".repeat(right), style),
    ])
}

fn push_new_messages_divider(
    rows: &mut Vec<Line<'static>>,
    row_message: &mut Vec<Option<Uuid>>,
    row_kind: &mut Vec<RowKindLite>,
    width: usize,
) {
    rows.push(new_messages_divider_line(width));
    row_message.push(None);
    row_kind.push(RowKindLite::Blank);
}

/// The tip the `you left` rule carries, split so the command can be tinted
/// on its own: it is the part you type.
const LEFT_APP_HINT_LEAD: &str = "· ";
const LEFT_APP_HINT_COMMAND: &str = "/summary";
const LEFT_APP_HINT_TAIL: &str = " to catch up ";

/// Rule columns that must survive on either side of the label for the tip
/// to be worth carrying. Below that the row stops reading as a rule.
const LEFT_APP_MIN_RULE: usize = 4;

/// The `you left` rule: where the left-app mark falls in this room, the
/// same mark a bare `/summary` reads from. Thin and dim where the AFK rule
/// is heavy and amber: it is context ("this is what landed since you were
/// last on this machine"), not the row people scan for. The stamp is
/// relative, and the rows cache keys on the minute, so it stays fresh.
///
/// The rule carries the `/summary` tip because the two are one mark: this
/// row is exactly where a bare `/summary` starts reading, so the row that
/// shows the gap is the row that offers to close it. The command is tinted
/// while the rest stays dim, and a room too narrow to hold both drops the
/// tip and keeps the stamp.
pub(crate) fn left_app_divider_line(width: usize, left_at: DateTime<Utc>) -> Line<'static> {
    let stamp = format!(
        " you left {} ",
        crate::app::common::primitives::format_relative_time(left_at)
    );
    let stamp_width = text_layout::width(stamp.as_str());
    let hint_width = text_layout::width(LEFT_APP_HINT_LEAD)
        + text_layout::width(LEFT_APP_HINT_COMMAND)
        + text_layout::width(LEFT_APP_HINT_TAIL);
    let with_hint = stamp_width + hint_width + LEFT_APP_MIN_RULE <= width;

    let label_width = stamp_width + if with_hint { hint_width } else { 0 };
    let rule_width = width.saturating_sub(label_width).max(2);
    let left = rule_width / 2;
    let right = rule_width.saturating_sub(left);
    let style = Style::default().fg(theme::BORDER_DIM());

    let mut spans = vec![
        Span::styled("─".repeat(left), style),
        Span::styled(stamp, style),
    ];
    if with_hint {
        spans.push(Span::styled(LEFT_APP_HINT_LEAD, style));
        spans.push(Span::styled(
            LEFT_APP_HINT_COMMAND,
            Style::default().fg(theme::AMBER_DIM()),
        ));
        spans.push(Span::styled(LEFT_APP_HINT_TAIL, style));
    }
    spans.push(Span::styled("─".repeat(right), style));
    Line::from(spans)
}

fn push_left_app_divider(
    rows: &mut Vec<Line<'static>>,
    row_message: &mut Vec<Option<Uuid>>,
    row_kind: &mut Vec<RowKindLite>,
    width: usize,
    left_at: DateTime<Utc>,
) {
    rows.push(left_app_divider_line(width, left_at));
    row_message.push(None);
    row_kind.push(RowKindLite::Blank);
}

/// Whether a divider goes above `message`: the first message from someone
/// else past `marker`. Both marks use it. For the AFK line, your own
/// messages never trip it and posting one clears the line outright, so the
/// `new messages` divider can only ever sit above somebody else's words. For
/// the left-app mark nothing clears it, and your own message after it is
/// still not something you missed.
fn is_unread_boundary_message(
    marker: Option<DateTime<Utc>>,
    message: &ChatMessage,
    current_user_id: Uuid,
) -> bool {
    marker.is_some_and(|marker| message.created > marker && message.user_id != current_user_id)
}

/// Whether `message` is a reply to a message written by `user_id`. Human
/// replies carry only the target message id, so the target's author is looked
/// up in `message_authors`; bot replies carry the target user id directly.
fn replies_to_user(
    message: &ChatMessage,
    user_id: Uuid,
    message_authors: &HashMap<Uuid, Uuid>,
) -> bool {
    if message.reply_to_user_id == Some(user_id) {
        return true;
    }
    message
        .reply_to_message_id
        .and_then(|target_id| message_authors.get(&target_id))
        .copied()
        == Some(user_id)
}

/// A YouTube link's preview rows in the chat, in `width` columns: the
/// video's title behind the watch mark when YouTube named it, one line on
/// what it is about once there is one, the picture, then the hint row.
/// Folded (`news::state::card_form`, the News card's own clock) it goes
/// without the picture. Built with the rows cache, so their colours follow
/// the theme. All are `Image` rows, so a click on any is the image click,
/// which watches.
fn video_preview_lines(video: &VideoPreview, form: CardForm, width: usize) -> InlineImagePreview {
    let mut lines = Vec::with_capacity(video.picture.len() + 3);
    if let Some(title) = &video.title {
        lines.push(Line::from(Span::styled(
            text_layout::ellipsize(&format!("{WATCH_MARK}{title}"), width),
            Style::default()
                .fg(theme::AMBER())
                .add_modifier(Modifier::BOLD),
        )));
    }
    if let Some(blurb) = &video.blurb {
        lines.push(Line::from(Span::styled(
            text_layout::ellipsize(blurb, width),
            Style::default().fg(theme::CHAT_BODY()),
        )));
    }
    match form {
        CardForm::Fresh => lines.extend(video.picture.iter().cloned()),
        CardForm::Folded => {}
    }
    // The mark leads the preview: the title's row, or this one without it.
    let hint = match &video.title {
        Some(_) => "YouTube · Enter to watch".to_string(),
        None => format!("{WATCH_MARK}YouTube · Enter to watch"),
    };
    lines.push(Line::from(Span::styled(
        text_layout::ellipsize(&hint, width),
        Style::default().fg(theme::AMBER_DIM()),
    )));
    lines
}

fn ensure_chat_rows_cache(
    cache: &mut ChatRowsCache,
    messages: Vec<&ChatMessage>,
    width: usize,
    ctx: ChatRowsContext<'_>,
) {
    let key = chat_rows_cache_key(&ctx, width);
    if cache.key == Some(key) {
        return;
    }

    let our_username_lower = ctx
        .usernames
        .get(&ctx.current_user_id)
        .map(|name| name.to_ascii_lowercase());
    // Reply targets are stored as a message id, so resolving "is this a reply
    // to me" needs the author of every message currently loaded. A reply whose
    // target has scrolled out of the loaded window cannot be resolved and gets
    // no wash.
    let message_authors: HashMap<Uuid, Uuid> =
        messages.iter().map(|msg| (msg.id, msg.user_id)).collect();
    let mut attention_by_message: HashMap<Uuid, ChatAttention> = HashMap::new();
    let mut all_rows: Vec<Line> = Vec::new();
    let mut row_message: Vec<Option<Uuid>> = Vec::new();
    let mut row_kind: Vec<RowKindLite> = Vec::new();
    let mut selected_ranges = HashMap::new();
    let mut highlighted_ranges = HashMap::new();
    let mut header_segments: HashMap<Uuid, Vec<HeaderSegment>> = HashMap::new();
    let mut first = true;
    let mut prev_user_id: Option<Uuid> = None;
    let mut prev_created: Option<chrono::DateTime<chrono::Utc>> = None;
    let mut prev_was_system = false;
    let mut unread_divider_inserted = false;
    let mut left_app_divider_inserted = false;
    // A coat the last entry had no row for: a runner's one-liner wears the
    // head only, and the coat waits for the next entry to seat it.
    let mut pending_coat: Option<Span<'static>> = None;

    for msg in messages.into_iter().rev() {
        let is_own = msg.user_id == ctx.current_user_id;
        // A bumped `updated` marks a message that's been edited; there is no
        // dedicated edited flag.
        let is_edited = msg.updated > msg.created;
        // An edit always breaks the run. "(edited)" rides in the author
        // header's stamp and a continuation has no header, so grouping an
        // edited message under the one above it hid the marker completely.
        let is_continuation = prev_user_id == Some(msg.user_id)
            && !is_edited
            && prev_created.is_some_and(|prev| {
                (msg.created - prev).num_seconds().abs() < super::state::MESSAGE_GROUP_WINDOW_SECS
            });
        let mut stamp = format!(
            "[{}]",
            crate::app::common::primitives::format_relative_time(msg.created)
        );
        if is_edited {
            stamp.push_str(" (edited)");
        }
        let raw_author = ctx
            .usernames
            .get(&msg.user_id)
            .map(|name| name.trim())
            .filter(|name| !name.is_empty())
            .unwrap_or("");
        let author = if raw_author.is_empty() {
            short_user_id(msg.user_id)
        } else {
            format_username_with_country(msg.user_id, raw_author, ctx.countries)
        };
        // First contact, stage 2 (`app/deadchannel/haunt`): while a hit is
        // live, this one message's author label renders with glyph-alphabet
        // characters, then heals. The label, never the body.
        let author = match ctx.name_flicker {
            Some((flicker_id, burst_seed)) if flicker_id == msg.id => {
                crate::app::deadchannel::haunt::ui::glitched_name(&author, burst_seed)
            }
            _ => author,
        };
        let is_bot = is_bot_author(raw_author);
        let is_friend = ctx.friend_user_ids.contains(&msg.user_id);
        let author_style = if is_own {
            Style::default()
                .fg(theme::AMBER())
                .add_modifier(Modifier::BOLD)
        } else if is_friend {
            Style::default()
                .fg(theme::BADGE_GOLD())
                .add_modifier(Modifier::BOLD)
        } else if is_bot {
            Style::default().fg(theme::BOT())
        } else {
            Style::default().fg(theme::CHAT_AUTHOR())
        };
        let body_style = Style::default().fg(theme::CHAT_BODY());

        let special_list = super::special_badges::special_badges(&author);
        let raw_chat_badge_opt = ctx
            .chat_badges
            .get(&msg.user_id)
            .map(String::as_str)
            .filter(|s| !s.is_empty());
        let chat_badges = raw_chat_badge_opt.map_or_else(Vec::new, |badge| {
            chat_badge_display_parts(badge, ctx.show_flag_fallback)
        });
        let chat_badge_refs = chat_badges
            .iter()
            .map(|(target, text)| (*target, text.as_ref()))
            .collect::<Vec<_>>();
        let bonsai_opt = ctx
            .bonsai_glyphs
            .get(&msg.user_id)
            .map(String::as_str)
            .filter(|s| !s.is_empty());
        let profile_award_badges = ctx
            .profile_award_badges
            .get(&msg.user_id)
            .map(String::as_str)
            .filter(|s| !s.is_empty());
        // Presence badges trail every earned badge: the LIVE stream tag
        // first (an invitation, the louder of the two), then the away glyph,
        // the only away marker there is.
        let mut presence_badges: Vec<&str> = Vec::new();
        if ctx.live_user_ids.contains(&msg.user_id) {
            presence_badges.push(LIVE_BADGE);
        }
        if ctx.away_user_ids.contains(&msg.user_id) {
            presence_badges.push(crate::app::common::away::AWAY_GLYPH);
        }
        let flair = ctx.name_flair.get(&msg.user_id);
        // The wire only: a runner's mark and level lead their badge stack,
        // in the band color of the level (`app/deadchannel/runner/ui.rs`).
        let runner = ctx.runner_looks.and_then(|looks| looks.get(&msg.user_id));
        let runner_badge = runner.map(crate::app::deadchannel::runner::ui::badge_text);
        let AuthorPrefix {
            prefix,
            segments,
            author_range,
            marks_range,
            title_range,
            runner_range,
        } = build_author_prefix_and_segments_with_chat_badges(AuthorPrefixInput {
            is_friend,
            author: &author,
            title: flair.and_then(|flair| flair.title.as_deref()),
            milestone: flair.and_then(|flair| flair.milestone.as_deref()),
            ladder_marks: ctx.ladder_marks.get(&msg.user_id).map(String::as_str),
            special_badges: special_list,
            chat_badges: &chat_badge_refs,
            bonsai_glyph: bonsai_opt,
            profile_award_badges,
            presence_badges: &presence_badges,
            runner_badge: runner_badge.as_deref(),
        });
        let drunk_word = ctx.drunk_levels.get(&msg.user_id).and_then(|level| {
            late_core::models::drinks::drunk_label_word(*level)
                .map(|word| (word, theme::DRUNK_WORD_FG(*level)))
        });
        let name_style = flair.and_then(|flair| flair.style);
        let runner_tint = match (runner, runner_range) {
            (Some(entry), Some(range)) => Some((
                range,
                crate::app::deadchannel::runner::ui::level_color(entry.level),
            )),
            (None, _) | (_, None) => None,
        };
        let author_tint = (drunk_word.is_some()
            || name_style.is_some()
            || marks_range.is_some()
            || title_range.is_some()
            || runner_tint.is_some())
        .then_some(AuthorTint {
            range: author_range,
            marks_range,
            title_range,
            runner: runner_tint,
            word: drunk_word,
            name_style,
        });

        let reactions = ctx
            .message_reactions
            .get(&msg.id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        // Plain glyphs (`show_flag_fallback`) also drops Nerd Font icons from
        // the body and the reaction chips, the only places they arrive. A
        // chip whose icon was nothing but Nerd Font keeps its count behind a
        // `?` rather than vanishing.
        let plain_reactions: Vec<ChatMessageReactionSummary>;
        let reactions = if ctx.show_flag_fallback
            && reactions
                .iter()
                .any(|reaction| reaction.icon.chars().any(is_nerd_font_glyph))
        {
            plain_reactions = reactions
                .iter()
                .map(|reaction| {
                    let icon = without_nerd_font_glyphs(&reaction.icon);
                    ChatMessageReactionSummary {
                        icon: if icon.trim().is_empty() {
                            "?".to_string()
                        } else {
                            icon.into_owned()
                        },
                        count: reaction.count,
                    }
                })
                .collect();
            plain_reactions.as_slice()
        } else {
            reactions
        };
        // Spoilers are read off the stored body, before the plain-glyphs
        // pass: dropping an icon at a spoiler's edge would leave whitespace
        // there, and the markers would stop reading as a spoiler.
        let spoilers_revealed = ctx.spoilers_revealed.contains(&msg.id);
        let spoilers_hidden = has_spoiler(&msg.body) && !spoilers_revealed;
        let body = spoiler::shown(&msg.body, spoilers_revealed);
        let body = if ctx.show_flag_fallback {
            Cow::Owned(without_nerd_font_glyphs(&body).into_owned())
        } else {
            body
        };
        let gild = ctx.message_gilds.get(&msg.id).copied();

        // A reply is checked before a mention because the composer prepends a
        // `> @author: …` quote line to every reply, which would otherwise make
        // every reply to you look like a plain mention.
        let attention = if is_own {
            None
        } else if replies_to_user(msg, ctx.current_user_id, &message_authors) {
            Some(ChatAttention::Reply)
        } else if mentions_user(&msg.body, our_username_lower.as_deref()) {
            Some(ChatAttention::Mention)
        // A headline keeps its color for good, long after its pin ran
        // out, so the house's news is findable scrolling back. One that
        // names you reads as your mention first.
        } else if msg.pinned_until.is_some() {
            Some(ChatAttention::Headline)
        } else {
            None
        };
        if let Some(attention) = attention {
            attention_by_message.insert(msg.id, attention);
        }
        let mentions_us = attention.is_some();

        // Activity lines (`ChatMessage::is_activity`) render as one
        // authorless row; consecutive ones stack with no blank row between
        // them, however far apart in time.
        let system_text = super::ui_text::activity_line_text(msg);
        let is_system = system_text.is_some();

        let needs_separator = !(first || is_continuation || is_system && prev_was_system);
        if needs_separator {
            all_rows.push(Line::from(""));
            row_message.push(None);
            row_kind.push(RowKindLite::Blank);
        }
        first = false;

        let left_app_here = ctx.dividers.left_app.filter(|_| {
            !left_app_divider_inserted
                && is_unread_boundary_message(ctx.dividers.left_app, msg, ctx.current_user_id)
        });
        let afk_here = !unread_divider_inserted
            && is_unread_boundary_message(ctx.dividers.afk_line, msg, ctx.current_user_id);
        match (left_app_here, afk_here) {
            (Some(left_at), false) => {
                push_left_app_divider(
                    &mut all_rows,
                    &mut row_message,
                    &mut row_kind,
                    width,
                    left_at,
                );
            }
            // Both marks land above the same message: the AFK line says
            // everything the left-app one would, so it draws alone.
            (Some(_), true) | (None, true) => {
                push_new_messages_divider(&mut all_rows, &mut row_message, &mut row_kind, width);
            }
            (None, false) => {}
        }
        left_app_divider_inserted |= left_app_here.is_some();
        unread_divider_inserted |= afk_here;
        // The waiting coat seats only on a continuation that sits right
        // under the one-liner: a divider between them splits the block.
        let carried_coat = pending_coat
            .take()
            .filter(|_| is_continuation && left_app_here.is_none() && !afk_here);

        let row_start = all_rows.len();
        let text_width = match ctx.runner_looks {
            Some(_) => width.saturating_sub(PORTRAIT_GUTTER).max(1),
            None => width,
        };
        // The rows sit behind the message's pad cell. The cache is keyed on
        // the minute, so a fold needs nothing to call it.
        let video_lines;
        let image_lines = match ctx.inline_images.get(&msg.id) {
            Some(InlinePreview::Video(video)) => {
                video_lines = video_preview_lines(
                    video,
                    card_form(msg.created, Utc::now()),
                    text_width.saturating_sub(1),
                );
                Some(video_lines.as_slice())
            }
            Some(InlinePreview::Image(picture)) => Some(picture.as_slice()),
            None => None,
        }
        // A preview fetched before an edit wrapped its link in a spoiler
        // would show the secret as a picture.
        .filter(|_| !spoilers_hidden);
        let translation = ctx
            .translations
            .get(&msg.id)
            .filter(|_| !ctx.translation_hidden.contains(&msg.id))
            // The translation would carry the hidden words in clear.
            .filter(|_| !spoilers_hidden);
        // The #deadchannel portrait gutter (`app/deadchannel/runner`): in
        // the wire every author is a runner, and the message list keeps
        // `PORTRAIT_GUTTER` cells on the right where the author's face sits
        // beside their message. Every entry in the room wraps short of the
        // gutter so the column stays straight; the face itself paints only
        // on an entry that opens a block (a continuation shares the face
        // above it, the way it shares the header), never on a system line.
        let portrait = ctx.runner_looks.and_then(|looks| {
            (!is_continuation && !is_system)
                .then(|| looks.get(&msg.user_id))
                .flatten()
                .map(|entry| crate::app::deadchannel::runner::ui::portrait_spans(&entry.look))
        });
        let mut wrapped = wrap_chat_entry_to_lines(
            &body,
            &stamp,
            &prefix,
            text_width,
            author_style,
            author_tint,
            body_style,
            mentions_us,
            is_continuation,
            system_text,
            image_lines,
            match (
                ctx.news_cards.get(&msg.id),
                ctx.gallery_cards.get(&msg.id),
                ctx.spar_cards.get(&msg.id),
            ) {
                (Some(item), _, _) => Some(LoungeCard::News {
                    item,
                    picture: ctx.news_pictures.get(&item.article.id).map(Vec::as_slice),
                    now_utc: Utc::now(),
                }),
                (None, Some(piece), _) => Some(LoungeCard::Piece {
                    piece,
                    gated: ctx.artboard_gated,
                }),
                (None, None, Some(card)) => Some(LoungeCard::Spar {
                    card,
                    now_utc: Utc::now(),
                }),
                (None, None, None) => None,
            },
            reactions,
            gild,
            translation,
            ctx.message_bug_issues.get(&msg.id),
        );
        // The face starts level with the header and wears as much as the
        // block has rows for: a one-liner (the header and one body row)
        // shows the head only and hands the coat to the continuation right
        // under it, anything taller wears the coat itself, so no message
        // grows a row for its face. The blank separator above the block
        // stays blank on purpose: with the hood seated there, faces down
        // the wire read as one stuck column.
        match (portrait, carried_coat) {
            (Some([hood, eyes, coat]), _) => match wrapped.lines.len() {
                0..=2 => {
                    attach_portrait(&mut wrapped.lines, vec![hood, eyes], text_width);
                    pending_coat = Some(coat);
                }
                _ => attach_portrait(&mut wrapped.lines, vec![hood, eyes, coat], text_width),
            },
            (None, Some(coat)) => attach_portrait(&mut wrapped.lines, vec![coat], text_width),
            (None, None) => {}
        }
        let line_count = wrapped.lines.len();
        all_rows.extend(wrapped.lines);

        // Classify each row this message contributed, in lockstep with
        // `all_rows`. Reaction-footer rows fall through to `Body`, which
        // means a click on a reaction chip still selects the message —
        // acceptable since reactions are keyboard-only today.
        for i in 0..line_count {
            row_message.push(Some(msg.id));
            let kind = if wrapped.header_line_index == Some(i) {
                RowKindLite::Header
            } else if wrapped
                .image_line_range
                .is_some_and(|(s, e)| i >= s && i < e)
            {
                RowKindLite::Image
            } else {
                RowKindLite::Body
            };
            row_kind.push(kind);
        }

        if wrapped.header_line_index.is_some() && !segments.is_empty() {
            header_segments.insert(msg.id, segments);
        }

        // Skip the author header (when there is one) so selection paints
        // body rows only. Headerless entries (system lines, report cards,
        // /me actions, continuations) select from their first row;
        // deriving this from `is_continuation` alone left the first system
        // line after a normal message with an empty selection range.
        let body_start = if wrapped.header_line_index == Some(0) {
            row_start + 1
        } else {
            row_start
        };
        selected_ranges.insert(msg.id, (body_start, all_rows.len()));
        highlighted_ranges.insert(msg.id, (row_start, all_rows.len()));

        prev_user_id = Some(msg.user_id);
        prev_created = Some(msg.created);
        prev_was_system = is_system;
    }

    debug_assert_eq!(all_rows.len(), row_message.len());
    debug_assert_eq!(all_rows.len(), row_kind.len());

    // Derived from `row_message` rather than pushed alongside it, so the blank
    // separator rows and the "new messages" divider need no special handling.
    let row_attention = row_message
        .iter()
        .map(|owner| owner.and_then(|message_id| attention_by_message.get(&message_id).copied()))
        .collect::<Vec<_>>();

    cache.key = Some(key);
    cache.all_rows = all_rows;
    cache.row_attention = row_attention;
    cache.row_message = row_message;
    cache.row_kind = row_kind;
    cache.selected_ranges = selected_ranges;
    cache.highlighted_ranges = highlighted_ranges;
    cache.header_segments = header_segments;
}

/// Cells the wire reserves on the right of every entry: the portrait plus
/// one cell of air between it and the text.
const PORTRAIT_GUTTER: usize = PORTRAIT_WIDTH + 1;

/// Seat portrait rows in the gutter beside an entry's first rows, one span
/// per row, the first level with the header. An entry shorter than the rows
/// it is handed grows blank body rows so no row is cut.
fn attach_portrait(lines: &mut Vec<Line<'static>>, rows: Vec<Span<'static>>, text_width: usize) {
    while lines.len() < rows.len() {
        lines.push(Line::from(""));
    }
    for (line, span) in lines.iter_mut().zip(rows) {
        seat_portrait_row(line, span, text_width);
    }
}

/// Right-align one portrait row to `text_width + PORTRAIT_GUTTER`. A row
/// already wider than the text column keeps its text and gets no face (the
/// header's stamp can run long on a narrow card).
fn seat_portrait_row(line: &mut Line<'static>, span: Span<'static>, text_width: usize) {
    let used = line.width();
    if used > text_width {
        return;
    }
    line.spans
        .push(Span::raw(" ".repeat(text_width - used + 1)));
    line.spans.push(span);
}

/// Output of `visible_chat_rows`: the painted screen lines and a parallel
/// per-row hit vector. `hits.len() == lines.len()`, top-aligned to the
/// viewport (so any leading padding rows added when content is shorter
/// than `height` have matching `ChatRowHit { message_id: None, kind:
/// ChatRowKind::None }` entries). Callers feed `hits` into the
/// `ChatHitLayout` cell so `app::input` can map clicks back to messages.
pub(crate) struct VisibleChatRows {
    pub lines: Vec<Line<'static>>,
    pub hits: Vec<ChatRowHit>,
}

fn visible_chat_rows(
    cache: &ChatRowsCache,
    selected_message_id: Option<Uuid>,
    highlighted_message_id: Option<Uuid>,
    height: usize,
    selection_scroll: Option<&SelectionScroll>,
) -> VisibleChatRows {
    let total_rows = cache.all_rows.len();
    if total_rows == 0 {
        return VisibleChatRows {
            lines: Vec::new(),
            hits: Vec::new(),
        };
    }

    let selected_row_range =
        selected_message_id.and_then(|id| cache.selected_ranges.get(&id).copied());
    let highlighted_row_range =
        highlighted_message_id.and_then(|id| cache.highlighted_ranges.get(&id).copied());
    let focus_range = selected_row_range.or(highlighted_row_range);
    let offset = selection_scroll.map_or(0, |cells| cells.rows.get());
    let (scroll, overflow) = effective_chat_scroll(total_rows, height, focus_range, offset);
    if let Some(cells) = selection_scroll {
        // Publish this frame's measurement for the input layer, and pull a
        // stale offset back inside a range a resize or rewrap just shrank.
        cells.overflow.set(overflow);
        if cells.rows.get() > overflow {
            cells.rows.set(overflow);
        }
    }
    let visible_end = total_rows.saturating_sub(scroll);
    let visible_start = visible_end.saturating_sub(height);
    let mut lines = cache.all_rows[visible_start..visible_end].to_vec();
    let mut hits: Vec<ChatRowHit> = (visible_start..visible_end)
        .map(|idx| {
            let kind = match cache.row_kind.get(idx).copied().unwrap_or_default() {
                RowKindLite::Blank => ChatRowKind::None,
                RowKindLite::Body => ChatRowKind::Body,
                RowKindLite::Image => ChatRowKind::Image,
                RowKindLite::Header => {
                    let segs = cache
                        .row_message
                        .get(idx)
                        .and_then(|maybe| maybe.as_ref())
                        .and_then(|id| cache.header_segments.get(id).cloned())
                        .unwrap_or_default();
                    ChatRowKind::Header(segs)
                }
            };
            ChatRowHit {
                message_id: cache.row_message.get(idx).copied().flatten(),
                kind,
            }
        })
        .collect();

    // Messages that mention you or reply to you, and the house's headlines,
    // get a background wash across the full row width. Painted before the jump-highlight and the selection
    // marker so both of those still win on the rows they cover. The rows were
    // laid out at the key's width, so the wash fills out to that same width
    // instead of stopping where the text ends; no key means no cached rows,
    // and the loop is empty anyway.
    let row_width = cache.key.map_or(0, |key| key.width);
    for (offset, idx) in (visible_start..visible_end).enumerate() {
        let Some(attention) = cache.row_attention.get(idx).copied().flatten() else {
            continue;
        };
        let (background, accent) = match attention {
            ChatAttention::Mention => (theme::CHAT_MENTION_BG(), theme::MENTION()),
            ChatAttention::Reply => (theme::CHAT_REPLY_BG(), theme::CHAT_AUTHOR()),
            ChatAttention::Headline => (theme::CHAT_HEADLINE_BG(), theme::SUCCESS()),
        };
        let row = &mut lines[offset];
        for span in &mut row.spans {
            span.style = span.style.bg(background);
        }
        // The left margin bar is drawn in the mention color by `ui_text`;
        // recolor it here so a reply reads as a reply and a headline as a
        // headline.
        if let Some(first_span) = row.spans.first_mut()
            && first_span.content == "│"
        {
            first_span.style = first_span.style.fg(accent);
        }
        let used: usize = row
            .spans
            .iter()
            .map(|span| text_layout::width(span.content.as_ref()))
            .sum();
        if used < row_width {
            row.spans.push(Span::styled(
                " ".repeat(row_width - used),
                Style::default().bg(background),
            ));
        }
    }

    if let Some((start, end)) = highlighted_row_range {
        let start = start.max(visible_start);
        let end = end.min(visible_end);
        for idx in start..end {
            for span in &mut lines[idx - visible_start].spans {
                span.style = span.style.patch(theme::selection_style());
            }
        }
    }

    if let Some((start, end)) = selected_row_range {
        let start = start.max(visible_start);
        let end = end.min(visible_end);
        for idx in start..end {
            let row = &mut lines[idx - visible_start];
            if let Some(first_span) = row.spans.first()
                && Gutter::is_glyph(&first_span.content)
            {
                // Keep the row's whole treatment (the mention or reply wash,
                // or the highlight inversion), so the marker does not punch
                // a hole in it; only the glyph color is the marker's own.
                row.spans[0] = Span::styled("▸", first_span.style.fg(theme::AMBER()));
            }
        }
    }

    if lines.len() < height {
        let pad = height - lines.len();
        // Leading blank rows pad the top of the viewport, so prepend
        // matching "no-op" hit entries to keep the vectors aligned 1:1.
        let mut padded_lines = vec![Line::from(""); pad];
        padded_lines.append(&mut lines);
        let mut padded_hits = vec![ChatRowHit::default(); pad];
        padded_hits.append(&mut hits);
        return VisibleChatRows {
            lines: padded_lines,
            hits: padded_hits,
        };
    }

    VisibleChatRows { lines, hits }
}

fn draw_image_modal(
    frame: &mut Frame,
    anchor: Rect,
    view: ImageModalView<'_>,
    terminal_images: &mut TerminalImageFrame,
) {
    if anchor.width < 16 || anchor.height < 7 {
        return;
    }

    // Maximize the preview: fill almost the whole chat pane (small margin for
    // the border) instead of the old 132-col cap, which left big images tiny.
    let max_popup_width = anchor.width.saturating_sub(2).max(12);
    let max_popup_height = anchor.height.saturating_sub(1).max(5);
    let modal_bg = Style::default().bg(theme::BG_CANVAS());

    // Report the modal's image capacity so the next Sixel fetch encodes to a
    // size that fits; oversized Sixel payloads are dropped by the filter
    // below because Sixel has no terminal-side scaling.
    terminal_images.set_modal_capacity(
        max_popup_width.saturating_sub(4).max(1),
        max_popup_height.saturating_sub(4).max(1),
    );

    let terminal_image = view.terminal_image.filter(|data| {
        if view.terminal_image_protocol != Some(TerminalImageProtocol::Sixel) {
            return true;
        }
        let max_image_width = max_popup_width.saturating_sub(4).max(1);
        let max_image_height = max_popup_height.saturating_sub(4).max(1);
        data.display_cols <= max_image_width && data.display_rows <= max_image_height
    });

    if let Some(data) = terminal_image {
        let max_image_width = max_popup_width.saturating_sub(4).max(1);
        let max_image_height = max_popup_height.saturating_sub(4).max(1);
        let (image_width, image_height) = fit_terminal_image_cells(
            data.display_cols,
            data.display_rows,
            max_image_width,
            max_image_height,
        );
        let popup_width = image_width
            .saturating_add(4)
            .max(18)
            .min(max_popup_width)
            .max(1);
        let popup_height = image_height
            .saturating_add(3)
            .max(5)
            .min(max_popup_height)
            .max(1);
        let title = pick_title_that_fits(popup_width, &[" Image Preview ", " Image ", ""]);
        let popup = centered_rect_in(anchor, popup_width, popup_height);
        frame.render_widget(Clear, popup);

        let block = Block::default()
            .title(title)
            .title_style(
                Style::default()
                    .fg(theme::AMBER_GLOW())
                    .add_modifier(Modifier::BOLD),
            )
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme::BORDER_ACTIVE()));
        // Kitty images sit behind text cells; keep this block background-free
        // or the modal will paint over the native image.
        let inner = block.inner(popup);
        frame.render_widget(block, popup);

        let footer_area = Rect::new(inner.x, inner.bottom().saturating_sub(1), inner.width, 1);
        let image_slots_height = inner.height.saturating_sub(1);
        let image_area = Rect::new(
            inner.x + inner.width.saturating_sub(image_width) / 2,
            inner.y + image_slots_height.saturating_sub(image_height) / 2,
            image_width.min(inner.width),
            image_height.min(image_slots_height),
        );

        if image_area.width > 0 && image_area.height > 0 {
            terminal_images.push(TerminalImagePlacement {
                message_id: view.message_id,
                area: image_area,
                data: data.clone(),
            });
        }

        frame.render_widget(
            Paragraph::new(image_modal_footer(footer_area.width)),
            footer_area,
        );
        return;
    }

    let fallback_lines = image_modal_fallback_lines(view);
    let widest = fallback_lines
        .iter()
        .map(line_display_width)
        .max()
        .unwrap_or(0) as u16;
    let popup_width = widest.saturating_add(4).max(34).min(max_popup_width).max(1);
    let content_height = (fallback_lines.len() as u16)
        .min(max_popup_height.saturating_sub(3).max(1))
        .max(1);
    let popup_height = content_height
        .saturating_add(3)
        .max(5)
        .min(max_popup_height)
        .max(1);
    let title = pick_title_that_fits(popup_width, &[" Image Preview ", " Image ", ""]);
    let popup = centered_rect_in(anchor, popup_width, popup_height);
    frame.render_widget(Clear, popup);

    let block = Block::default()
        .title(title)
        .title_style(
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()))
        .style(modal_bg);
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let footer_area = Rect::new(inner.x, inner.bottom().saturating_sub(1), inner.width, 1);
    let content_area = Rect::new(
        inner.x,
        inner.y,
        inner.width,
        inner.height.saturating_sub(1),
    );
    frame.render_widget(Paragraph::new(fallback_lines).style(modal_bg), content_area);
    frame.render_widget(
        Paragraph::new(image_modal_footer(footer_area.width)).style(modal_bg),
        footer_area,
    );
}

fn fit_terminal_image_cells(cols: u16, rows: u16, max_cols: u16, max_rows: u16) -> (u16, u16) {
    if cols == 0 || rows == 0 || max_cols == 0 || max_rows == 0 {
        return (1, 1);
    }

    let mut fitted_cols = cols.min(max_cols).max(1);
    let mut fitted_rows = ((u32::from(fitted_cols) * u32::from(rows))
        .div_ceil(u32::from(cols))
        .max(1)) as u16;
    if fitted_rows > max_rows {
        fitted_rows = max_rows.max(1);
        fitted_cols = ((u32::from(fitted_rows) * u32::from(cols))
            .div_ceil(u32::from(rows))
            .max(1) as u16)
            .min(max_cols)
            .max(1);
    }

    (fitted_cols, fitted_rows)
}

fn centered_rect_in(anchor: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(anchor.width);
    let height = height.min(anchor.height);
    Rect::new(
        anchor.x + anchor.width.saturating_sub(width) / 2,
        anchor.y + anchor.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

fn image_modal_fallback_lines(view: ImageModalView<'_>) -> Vec<Line<'static>> {
    if let Some(preview) = view.preview {
        return preview.picture().clone();
    }

    vec![
        Line::from(Span::styled(
            "Loading image preview...",
            Style::default().fg(theme::TEXT_DIM()),
        )),
        Line::from(Span::styled(
            view.url.to_string(),
            Style::default().fg(theme::TEXT_FAINT()),
        )),
    ]
}

fn image_modal_footer(width: u16) -> Line<'static> {
    let dim = Style::default().fg(theme::TEXT_DIM());
    let key = Style::default().fg(theme::AMBER_DIM());
    if width >= 32 {
        return Line::from(vec![
            Span::styled(" Enter/c", key),
            Span::styled(" copy", dim),
            Span::styled("  · ", Style::default().fg(theme::BORDER())),
            Span::styled("Esc/q", key),
            Span::styled(" close", dim),
        ]);
    }
    if width >= 20 {
        return Line::from(vec![
            Span::styled(" Enter", key),
            Span::styled(" copy ", dim),
            Span::styled("Esc", key),
            Span::styled(" close", dim),
        ]);
    }
    Line::from(vec![Span::styled("Esc", key), Span::styled(" close", dim)])
}

fn line_display_width(line: &Line<'_>) -> usize {
    line.spans
        .iter()
        .map(|span| text_layout::width(span.content.as_ref()))
        .sum()
}

/// Where the chat viewport sits, derived from the focused message. Returns
/// `(scroll, overflow)`: `scroll` counts rows hidden below the viewport
/// (0 = bottom-anchored), and `overflow` is how many more rows of a
/// focused message taller than the pane can still be walked into view by
/// `selection_offset` (0 whenever the focus fits). The caller publishes
/// `overflow` back to `ChatState::selection_scroll` so `j`/`k` know when
/// to scroll rows instead of moving the selection.
fn effective_chat_scroll(
    total_rows: usize,
    height: usize,
    selected_row_range: Option<(usize, usize)>,
    selection_offset: usize,
) -> (usize, usize) {
    const SELECTED_SCROLL_MARGIN: usize = 2;

    let max_scroll = total_rows.saturating_sub(height);

    let Some((start, end)) = selected_row_range else {
        return (0, 0);
    };

    let visible_end = total_rows;
    let visible_start = visible_end.saturating_sub(height);
    let selected_end = end.min(total_rows);
    let selected_len = selected_end.saturating_sub(start);
    let margin = SELECTED_SCROLL_MARGIN.min(height.saturating_sub(1) / 2);

    let (target_end, overflow) = if selected_len >= height {
        // Taller than the pane: pin the top, then let the row offset walk
        // the rest of the message (plus the usual margin) into view.
        let target_start = start.saturating_sub(margin);
        let base_end = (target_start + height).min(total_rows);
        let max_end = (selected_end + margin).min(total_rows);
        let overflow = max_end.saturating_sub(base_end);
        ((base_end + selection_offset.min(overflow)), overflow)
    } else if start < visible_start {
        let target_start = start.saturating_sub(margin);
        ((target_start + height).min(total_rows), 0)
    } else if selected_end > visible_end.saturating_sub(margin) {
        ((selected_end + margin).min(total_rows), 0)
    } else {
        (visible_end, 0)
    };

    (
        total_rows.saturating_sub(target_end).min(max_scroll),
        overflow,
    )
}

/// Scroll the rooms sidebar so the selected row lands near the vertical
/// center when the list is longer than the visible rail.
fn rooms_scroll_for_selection(
    total_rows: usize,
    visible_height: usize,
    selected_row_index: Option<usize>,
) -> usize {
    if visible_height == 0 {
        return 0;
    }
    let max_scroll = total_rows.saturating_sub(visible_height);
    let Some(idx) = selected_row_index else {
        return 0;
    };
    let anchor = visible_height / 2;
    idx.saturating_sub(anchor).min(max_scroll)
}

// ── Small helpers ───────────────────────────────────────────

fn short_user_id(user_id: Uuid) -> String {
    let id = user_id.to_string();
    id[..id.len().min(8)].to_string()
}

fn format_username_with_country(
    _user_id: Uuid,
    username: &str,
    _countries: &HashMap<Uuid, String>,
) -> String {
    username.to_string()
}

fn chat_badge_display(badge: &str, show_flag_fallback: bool) -> Cow<'_, str> {
    if show_flag_fallback {
        if let Some((label, rest)) = regional_flag_label_prefix(badge) {
            return Cow::Owned(format!(
                "{label}{}",
                crate::app::common::emoji::badge_presentation(rest)
            ));
        }
        if let Some((label, rest)) = subdivision_flag_label_prefix(badge) {
            return Cow::Owned(format!(
                "{label}{}",
                crate::app::common::emoji::badge_presentation(rest)
            ));
        }
    }
    crate::app::common::emoji::badge_presentation(badge)
}

fn chat_badge_display_parts(
    badge: &str,
    show_flag_fallback: bool,
) -> Vec<(HeaderTarget, Cow<'_, str>)> {
    let Some((flag, rest)) = chat_flag_display_prefix(badge, show_flag_fallback) else {
        return vec![(
            HeaderTarget::StoreBadge,
            chat_badge_display(badge, show_flag_fallback),
        )];
    };
    let mut parts = Vec::new();
    let rest = rest.trim_start();
    if !rest.is_empty() {
        parts.push((
            HeaderTarget::StoreBadge,
            crate::app::common::emoji::badge_presentation(rest),
        ));
    }
    parts.push((HeaderTarget::StoreFlag, flag));
    parts
}

fn chat_flag_display_prefix(badge: &str, show_flag_fallback: bool) -> Option<(Cow<'_, str>, &str)> {
    if show_flag_fallback {
        if let Some((label, rest)) = regional_flag_label_prefix(badge) {
            return Some((Cow::Owned(label), rest));
        }
        if let Some((label, rest)) = subdivision_flag_label_prefix(badge) {
            return Some((Cow::Borrowed(label), rest));
        }
        return None;
    }
    if let Some((flag, rest)) = regional_flag_prefix(badge) {
        return Some((Cow::Borrowed(flag), rest));
    }
    subdivision_flag_prefix(badge).map(|(flag, rest)| (Cow::Borrowed(flag), rest))
}

fn regional_flag_prefix(badge: &str) -> Option<(&str, &str)> {
    let mut chars = badge.char_indices();
    let (_, a) = chars.next()?;
    regional_indicator_letter(a)?;
    let (b_idx, b) = chars.next()?;
    regional_indicator_letter(b)?;
    let end = b_idx + b.len_utf8();
    Some((&badge[..end], &badge[end..]))
}

fn regional_flag_label_prefix(badge: &str) -> Option<(String, &str)> {
    let mut chars = badge.chars();
    let a = regional_indicator_letter(chars.next()?)?;
    let b = regional_indicator_letter(chars.next()?)?;
    let rest = chars.as_str();
    Some((format!("{a}{b}"), rest))
}

fn regional_indicator_letter(ch: char) -> Option<char> {
    let code = ch as u32;
    (0x1F1E6..=0x1F1FF)
        .contains(&code)
        .then(|| char::from_u32(('A' as u32) + code - 0x1F1E6))
        .flatten()
}

fn subdivision_flag_label_prefix(badge: &str) -> Option<(&'static str, &str)> {
    let (tag, rest) = subdivision_flag_tag_prefix(badge)?;
    match tag.as_str() {
        "gbeng" => Some(("england", rest)),
        "gbsct" => Some(("scotland", rest)),
        "gbwls" => Some(("wales", rest)),
        _ => None,
    }
}

fn subdivision_flag_tag_prefix(badge: &str) -> Option<(String, &str)> {
    let mut chars = badge.chars();
    (chars.next()? == '🏴').then_some(())?;
    let mut tag = String::new();
    while let Some(ch) = chars.next() {
        let code = ch as u32;
        if code == 0xE007F {
            return Some((tag, chars.as_str()));
        }
        if (0xE0061..=0xE007A).contains(&code) {
            tag.push(char::from_u32(('a' as u32) + code - 0xE0061)?);
        }
    }
    None
}

fn subdivision_flag_prefix(badge: &str) -> Option<(&str, &str)> {
    let mut chars = badge.char_indices();
    let (_, first) = chars.next()?;
    (first == '🏴').then_some(())?;
    for (idx, ch) in chars {
        let code = ch as u32;
        if code == 0xE007F {
            let end = idx + ch.len_utf8();
            return Some((&badge[..end], &badge[end..]));
        }
        if !(0xE0061..=0xE007A).contains(&code) {
            return None;
        }
    }
    None
}

/// Build the chat-author prefix string and matching per-segment column
/// ranges for mouse hit-testing in one pass. The returned `prefix` is
/// Returned column ranges are relative to the start of the painted
/// line, where column 0 is the leading pad cell (`" "` or `"│"`) and
/// the prefix begins at column 1. Badges render in the canonical order:
/// `[last-month awards]`, special badges, bonsai stage, chat badge, chat
/// flag, then AFK, with a rented title printed between the name and that
/// stack. Award badges, special badges, the
/// bonsai glyph, and the AFK badge map to `HeaderTarget::Profile`;
/// equipped chat-shop badges map to `HeaderTarget::StoreBadge`, and
/// equipped chat flags map to `HeaderTarget::StoreFlag`. The trailing
/// `[stamp]` span and the gap spaces between badges are intentionally
/// omitted — clicks there fall through to body-select.
#[cfg(test)]
fn build_author_prefix_and_segments(
    is_friend: bool,
    author: &str,
    special_badges: &[&str],
    chat_badge: Option<&str>,
    bonsai_glyph: Option<&str>,
    profile_award_badges: Option<&str>,
    presence_badges: &[&str],
) -> (String, Vec<HeaderSegment>) {
    let mut chat_badges = Vec::new();
    if let Some(chat_badge) = chat_badge {
        chat_badges.push((HeaderTarget::StoreBadge, chat_badge));
    }
    let built = build_author_prefix_and_segments_with_chat_badges(AuthorPrefixInput {
        is_friend,
        author,
        title: None,
        milestone: None,
        ladder_marks: None,
        special_badges,
        chat_badges: &chat_badges,
        bonsai_glyph,
        profile_award_badges,
        presence_badges,
        runner_badge: None,
    });
    (built.prefix, built.segments)
}

/// Everything the author header prefix is painted from: one named field per
/// decoration class, so a call site reads as a list of what the author is
/// wearing rather than a run of positional arguments.
struct AuthorPrefixInput<'a> {
    is_friend: bool,
    author: &'a str,
    title: Option<&'a str>,
    /// The dearest burn milestone this author owns. A badge, not a mark on
    /// the name, so it joins the badge stack rather than trailing the
    /// username the way the title does.
    milestone: Option<&'a str>,
    /// The ladder's marks, the streak's moon and today's star, one space
    /// after the name and ahead of the title: a mark on who this is, not
    /// a badge.
    ladder_marks: Option<&'a str>,
    special_badges: &'a [&'a str],
    chat_badges: &'a [(HeaderTarget, &'a str)],
    bonsai_glyph: Option<&'a str>,
    profile_award_badges: Option<&'a str>,
    presence_badges: &'a [&'a str],
    /// The runner's level badge (`app/deadchannel/runner/ui.rs`), only on
    /// the wire: the first badge of the stack, so it sits right after the
    /// name and its decorations and the painter can tint it in its band.
    runner_badge: Option<&'a str>,
}

/// The built author header prefix: the string, the clickable column
/// segments, the bare username's byte range, and the byte ranges of the
/// decorations that trail it. The title follows the username directly, and
/// the runner badge opens the badge stack after the title, so all three
/// runs are adjacent and the painter can walk them in order.
struct AuthorPrefix {
    prefix: String,
    segments: Vec<HeaderSegment>,
    author_range: (usize, usize),
    /// The ladder's marks right after the name (the moon and the star), for
    /// the painter to give them the name's own color.
    marks_range: Option<(usize, usize)>,
    title_range: Option<(usize, usize)>,
    /// The ` ▚7` run: the space that opens the badge stack and the badge.
    runner_range: Option<(usize, usize)>,
}

/// Builds the author header prefix.
fn build_author_prefix_and_segments_with_chat_badges(input: AuthorPrefixInput<'_>) -> AuthorPrefix {
    let AuthorPrefixInput {
        is_friend,
        author,
        title,
        milestone,
        ladder_marks,
        special_badges,
        chat_badges,
        bonsai_glyph,
        profile_award_badges,
        presence_badges,
        runner_badge,
    } = input;
    let mut prefix = String::new();
    let mut segments: Vec<HeaderSegment> = Vec::new();
    // The painted line is `[pad (1 cell)][prefix][ stamp]`, so prefix
    // begins at column 1. Pad width is fixed at 1 across both the
    // `" "` and `"│"` mention variants.
    let mut col: u16 = 1;

    if is_friend {
        let glyph_w = text_layout::width(FRIEND_BADGE) as u16;
        if glyph_w > 0 {
            segments.push(HeaderSegment {
                start_col: col,
                end_col: col + glyph_w,
                target: HeaderTarget::Profile,
            });
        }
        prefix.push_str(FRIEND_BADGE);
        col += glyph_w;
        prefix.push(' ');
        col += 1;
    }

    // The ladder's marks widen the name's own click target: they are part
    // of who this is, and the profile is where their numbers live.
    let ladder_marks = ladder_marks.filter(|marks| !marks.is_empty());
    let author_w = text_layout::width(author) as u16;
    // The space between the name and its marks is theirs.
    let marks_w = ladder_marks.map_or(0, |marks| 1 + text_layout::width(marks) as u16);
    if author_w + marks_w > 0 {
        segments.push(HeaderSegment {
            start_col: col,
            end_col: col + author_w + marks_w,
            target: HeaderTarget::Profile,
        });
    }
    // Byte range of the bare username inside `prefix`, so the drunk glow
    // can tint exactly the name and leave badges alone.
    let author_range_start = prefix.len();
    prefix.push_str(author);
    let author_range = (author_range_start, prefix.len());
    col += author_w;
    let marks_range = ladder_marks.map(|marks| {
        let start = prefix.len();
        prefix.push(' ');
        prefix.push_str(marks);
        col += marks_w;
        (start, prefix.len())
    });

    // The rented title reads as an aside on the name (`mira, the
    // insufferable`), so it sits between the name and the badge stack and is
    // painted in the dim label color rather than taking the name's effect.
    // It carries no clickable segment of its own; the name beside it already
    // opens the profile.
    let title_range = title
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(|title| {
            let title_start = prefix.len();
            prefix.push_str(", ");
            prefix.push_str(title);
            col += text_layout::width(", ") as u16 + text_layout::width(title) as u16;
            (title_start, prefix.len())
        });

    let mut typed_badges: Vec<(HeaderTarget, &str)> = Vec::with_capacity(
        runner_badge.is_some() as usize
            + special_badges.len()
            + chat_badges.len()
            + milestone.is_some() as usize
            + bonsai_glyph.is_some() as usize
            + profile_award_badges.is_some() as usize
            + presence_badges.len(),
    );
    // The runner badge leads the stack: what the wire knows about a person
    // comes before what they bought upstairs, and the painter needs it
    // adjacent to the name's decorations to tint it.
    if let Some(s) = runner_badge.filter(|s| !s.is_empty()) {
        typed_badges.push((HeaderTarget::Profile, s));
    }
    let award_group = profile_award_badges
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("[{s}]"));
    if let Some(s) = award_group.as_deref() {
        typed_badges.push((HeaderTarget::Profile, s));
    }
    for s in special_badges.iter().copied().filter(|s| !s.is_empty()) {
        typed_badges.push((HeaderTarget::Profile, s));
    }
    if let Some(s) = bonsai_glyph.filter(|s| !s.is_empty()) {
        typed_badges.push((HeaderTarget::Profile, s));
    }
    for (target, s) in chat_badges.iter().copied().filter(|(_, s)| !s.is_empty()) {
        typed_badges.push((target, s));
    }
    // On top of the rentals, never in place of one: a rented badge and flag
    // cost a hundred chips each and a milestone costs fifty thousand, so
    // nothing a player rents may hide one.
    if let Some(s) = milestone.filter(|s| !s.is_empty()) {
        typed_badges.push((HeaderTarget::StoreMilestone, s));
    }
    for s in presence_badges.iter().copied().filter(|s| !s.is_empty()) {
        typed_badges.push((HeaderTarget::Profile, s));
    }
    let mut runner_range = None;
    if !typed_badges.is_empty() {
        let stack_start = prefix.len();
        prefix.push(' ');
        col += 1;
        let sep_w = text_layout::width(AUTHOR_BADGE_SEPARATOR) as u16;
        for (i, (target, text)) in typed_badges.iter().enumerate() {
            if i > 0 {
                prefix.push_str(AUTHOR_BADGE_SEPARATOR);
                col += sep_w;
            }
            let w = text_layout::width(text) as u16;
            if w > 0 {
                segments.push(HeaderSegment {
                    start_col: col,
                    end_col: col + w,
                    target: *target,
                });
            }
            prefix.push_str(text);
            col += w;
            if i == 0 && runner_badge.is_some_and(|badge| !badge.is_empty()) {
                runner_range = Some((stack_start, prefix.len()));
            }
        }
    }

    AuthorPrefix {
        prefix,
        segments,
        author_range,
        marks_range,
        title_range,
        runner_range,
    }
}

/// Legacy badge-suffix formatter. Production code now builds the author
/// prefix piece-by-piece in `build_author_prefix_and_segments` so it can
/// capture per-segment column ranges for mouse hit-testing, but the
/// existing unit tests for the badge-ordering invariant still call this
/// helper — they double as a regression check that the inline build
/// keeps the same `" {joined}"` shape.
#[cfg(test)]
fn format_author_badge_suffix(
    special_badges: &[&str],
    chat_badge: Option<&str>,
    bonsai_badge: Option<&str>,
) -> String {
    let extra_badge = usize::from(chat_badge.is_some()) + usize::from(bonsai_badge.is_some());
    let mut badges = Vec::with_capacity(special_badges.len() + extra_badge);
    badges.extend(
        special_badges
            .iter()
            .copied()
            .filter(|badge| !badge.is_empty()),
    );
    if let Some(badge) = bonsai_badge.filter(|badge| !badge.is_empty()) {
        badges.push(badge);
    }
    if let Some(badge) = chat_badge.filter(|badge| !badge.is_empty()) {
        badges.push(badge);
    }

    if badges.is_empty() {
        String::new()
    } else {
        format!(" {}", badges.join(AUTHOR_BADGE_SEPARATOR))
    }
}

// ── Mention autocomplete popup ──────────────────────────────

pub(crate) fn draw_mention_autocomplete(
    frame: &mut Frame,
    anchor: Rect,
    matches: &[MentionMatch],
    selected: usize,
) {
    if matches.is_empty() {
        return;
    }

    let visible_count = matches.len().min(8);
    let visible = visible_count as u16;
    let first_prefix = matches.first().map(|m| m.prefix).unwrap_or("@");
    let is_commands = first_prefix == "/";
    // Commands carry descriptions, so size the popup to the longest visible
    // row (selection marker + padded name column + description) instead of a
    // fixed width that clips long descriptions.
    let width = if is_commands {
        let content = matches
            .iter()
            .map(|m| {
                let name_width = text_layout::width(m.prefix) + text_layout::width(&m.name);
                let pad = 16usize.saturating_sub(name_width).max(2);
                3 + name_width + pad + m.description.map_or(0, text_layout::width)
            })
            .max()
            .unwrap_or(50);
        content as u16 + 3 // borders + right pad
    } else {
        26
    }
    .min(anchor.width);
    let height = visible + 2; // borders
    let x = anchor.x + 1;
    let y = anchor.y.saturating_sub(height);
    let popup = Rect::new(x, y, width, height);

    frame.render_widget(Clear, popup);

    let title = match first_prefix {
        "/" => " /commands ",
        "#" => " #rooms ",
        _ => " @mentions ",
    };
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()));

    let items: Vec<Line> = matches
        .iter()
        .enumerate()
        .skip(selected.saturating_sub(visible_count.saturating_sub(1)))
        .take(8)
        .map(|(i, m)| {
            let is_selected = i == selected;
            let style = match (is_selected, m.presence) {
                (true, _) => Style::default()
                    .fg(theme::AMBER())
                    .add_modifier(Modifier::BOLD),
                (false, MatchPresence::Here | MatchPresence::Away) => {
                    Style::default().fg(theme::TEXT())
                }
                (false, MatchPresence::Offline) => Style::default().fg(theme::TEXT_FAINT()),
            };
            let prefix = if is_selected { " > " } else { "   " };
            let mut spans = vec![Span::styled(
                format!("{prefix}{}{}", m.prefix, m.name),
                style,
            )];
            // An away user reads before you ping them.
            if m.presence == MatchPresence::Away {
                spans.push(Span::raw(format!(
                    " {}",
                    crate::app::common::away::AWAY_GLYPH
                )));
            }
            if let Some(description) = m.description {
                let name_width = text_layout::width(m.prefix) + text_layout::width(&m.name);
                let pad = " ".repeat(16usize.saturating_sub(name_width).max(2));
                spans.push(Span::styled(pad, Style::default().fg(theme::TEXT_DIM())));
                spans.push(Span::styled(
                    description,
                    Style::default().fg(theme::TEXT_DIM()),
                ));
            }
            Line::from(spans)
        })
        .collect();

    frame.render_widget(Paragraph::new(items).block(block), popup);
}

// ── Main chat screen ────────────────────────────────────────

pub struct ChatRenderInput<'a> {
    /// Recent #lounge system-feed lines (newest first), packed left to
    /// right into the composer-gap row.
    pub activity_ticker: &'a [super::state::ActivityTickerEntry],
    pub feeds_selected: bool,
    pub feeds_processing: bool,
    pub feeds_unread_count: i64,
    pub feeds_view: super::feeds::ui::FeedListView<'a>,
    pub cyberspace_selected: bool,
    pub cyberspace_notifications_selected: bool,
    /// Unread entries, the `feeds` row's badge.
    pub cyberspace_feeds_unread: i64,
    /// Their notification counter, the `notifications` row's badge.
    pub cyberspace_notifications_unread: i64,
    /// The entry count is a floor, not a total: their probe page was full.
    pub cyberspace_unread_saturated: bool,
    pub cyberspace_rooms: &'a [String],
    pub cyberspace_room_selected: Option<usize>,
    pub cyberspace_mail: &'a [late_core::models::cyberspace_account::CmailThread],
    pub cyberspace_mail_selected: Option<usize>,
    /// `None` only in pure render tests; the app always passes the state.
    pub cyberspace: Option<&'a super::cyberspace::state::State>,
    pub news_selected: bool,
    pub news_unread_count: i64,
    pub news_view: super::news::ui::ArticleListView<'a>,
    pub discover_selected: bool,
    pub discover_view: super::discover::ui::DiscoverListView<'a>,
    pub rows_cache: &'a mut ChatRowsCache,
    pub room_versions: &'a HashMap<Uuid, u64>,
    pub chat_ctx_epoch: u64,
    pub app_ctx_epoch: u64,
    pub chat_rooms: &'a [(
        late_core::models::chat_room::ChatRoom,
        Vec<late_core::models::chat_message::ChatMessage>,
    )],
    pub overlay: Option<&'a Overlay>,
    pub image_modal: Option<ImageModalView<'a>>,
    pub usernames: &'a UsernameLookup<'a>,
    pub countries: &'a HashMap<Uuid, String>,
    pub friend_user_ids: &'a HashSet<Uuid>,
    pub message_reactions: &'a HashMap<Uuid, Vec<ChatMessageReactionSummary>>,
    pub message_gilds: &'a HashMap<Uuid, ChatMessageGildSummary>,
    pub message_bug_issues: &'a HashMap<Uuid, BugIssueSummary>,
    pub inline_images: &'a HashMap<Uuid, InlinePreview>,
    /// News shares' #lounge cards by message id: those messages draw as
    /// the card.
    pub news_cards: &'a HashMap<Uuid, ArticleFeedItem>,
    /// The cards' video thumbnails as this terminal paints them, by
    /// article id (`news::State::pictures`).
    pub news_pictures: &'a HashMap<Uuid, Vec<Line<'static>>>,
    /// Hung Artboard pieces' #lounge cards by message id: those messages
    /// draw as the piece.
    pub gallery_cards: &'a HashMap<Uuid, GalleryPiece>,
    /// Pet spar `#lounge` cards by message id.
    pub spar_cards: &'a HashMap<Uuid, SparCard>,
    /// The viewer still has the Artboard content disclaimer on: a card
    /// names its piece without showing it.
    pub artboard_gated: bool,
    /// This session's AFK line per room; the `new messages` divider
    /// draws before the first message from someone else past it.
    pub afk_lines: &'a HashMap<Uuid, DateTime<Utc>>,
    /// When you last left the app on this device; the `you left` divider
    /// draws before the first message from someone else past it, in every
    /// room, since the mark is about the device rather than a room.
    pub device_left_at: Option<DateTime<Utc>>,
    pub unread_counts: &'a HashMap<Uuid, i64>,
    pub room_last_message_at: &'a HashMap<Uuid, Option<DateTime<Utc>>>,
    pub favorite_room_ids: &'a [Uuid],
    pub active_room_effects: &'a HashMap<Uuid, Vec<ActiveChatRoomEffect>>,
    pub active_poll: Option<&'a ActiveChatPoll>,
    pub collapsed_sections: &'a HashSet<RoomSection>,
    pub selected_room_id: Option<Uuid>,
    pub room_jump_active: bool,
    pub room_section_prefix_armed: bool,
    /// `ChatState::rail_scroll_nudge`: rows the rail sits off the selection.
    pub rail_scroll_nudge: isize,
    pub selected_message_id: Option<Uuid>,
    pub selected_image_message: bool,
    pub reaction_picker_active: bool,
    pub highlighted_message_id: Option<Uuid>,
    pub composer: &'a TextArea<'static>,
    pub composing: bool,
    pub current_user_id: Uuid,
    /// Users whose stream is on air; painted as the LIVE presence tag.
    pub live_user_ids: &'a HashSet<Uuid>,
    pub ignored_user_ids: &'a HashSet<Uuid>,
    /// The DM held in the promoted unread group while it is being read (see
    /// `ChatState::note_sticky_unread_dm`).
    pub sticky_unread_dm: Option<Uuid>,
    pub show_flag_fallback: bool,
    pub cursor_visible: bool,
    pub mention_matches: &'a [MentionMatch],
    pub mention_selected: usize,
    pub mention_active: bool,
    pub reply_author: Option<&'a str>,
    pub is_editing: bool,
    pub bonsai_glyphs: &'a HashMap<Uuid, String>,
    pub ladder_marks: &'a HashMap<Uuid, String>,
    pub chat_badges: &'a HashMap<Uuid, String>,
    pub profile_award_badges: &'a HashMap<Uuid, String>,
    pub drunk_levels: &'a HashMap<Uuid, u8>,
    /// Resolved 24h username-effect styles per author (see
    /// `common/username_effect.rs`); fg painted over the bare name only.
    pub name_flair: &'a HashMap<Uuid, ResolvedName>,
    /// Every standing runner's look and level (`app/deadchannel/runner`),
    /// for the portrait gutter and the level badge beside messages;
    /// consulted only when `room` is #deadchannel.
    pub runner_looks: &'a HashMap<Uuid, crate::app::deadchannel::runner::svc::RunnerEntry>,
    /// Away users (`common/away.rs`, resolved once a second in `tick.rs`);
    /// painted as the trailing presence badge.
    pub away_user_ids: &'a HashSet<Uuid>,
    /// Stage-2 name-flicker hit this frame (first contact,
    /// `app/deadchannel/haunt`): the message whose author label is
    /// corrupted, plus its burst seed.
    pub name_flicker: Option<(Uuid, u64)>,
    pub translations: &'a HashMap<Uuid, TranslationDisplay>,
    pub translation_hidden: &'a HashSet<Uuid>,
    pub spoilers_revealed: &'a HashSet<Uuid>,
    pub news_composer: &'a TextArea<'static>,
    pub news_composing: bool,
    pub news_processing: bool,
    pub notifications_selected: bool,
    pub notifications_unread_count: i64,
    pub notifications_view: super::notifications::ui::NotificationListView<'a>,
    pub voice_channels_by_room_id:
        &'a HashMap<Uuid, late_core::models::voice_channel::VoiceChannel>,
    pub voice_snapshot: &'a crate::app::voice::svc::VoiceSnapshot,
    pub voice_paired_cli_supports_voice: bool,
    /// Registered "watch me" streams (see `ChatState::live_streams`): the
    /// rail's `stream` section, the LIVE author tag, and the stream header
    /// block all read from this.
    pub live_streams: &'a [crate::app::stream::registry::LiveStreamView],
    pub showcase_selected: bool,
    pub showcase_unread_count: i64,
    pub showcase_view: super::showcase::ui::ShowcaseListView<'a>,
    pub showcase_state: Option<&'a super::showcase::state::State>,
    pub work_selected: bool,
    pub work_unread_count: i64,
    pub work_view: super::work::ui::WorkListView<'a>,
    pub work_state: Option<&'a super::work::state::State>,
    /// Receives the room whose live stream row this frame drew: where a
    /// stream may start playing by itself (`video::svc::auto_watch`).
    pub stream_room_drawn: Option<&'a std::cell::Cell<Option<Uuid>>>,
    /// The stream playing inline, when one is: the pane reserves the
    /// picture's rows under its header, whatever room it shows.
    pub stream_video: Option<crate::app::video::state::InlineSlot<'a>>,
    /// What F4 and F5 do for this session, for the stream row.
    pub stream_keys: crate::app::video::state::StreamKeys,
    /// The room whose stream this session is playing, seen or only heard:
    /// its rail row says so, since the sound may come from another room.
    pub stream_playing: Option<Uuid>,
    pub keep_composer_focused: bool,
    /// Cell that, when present, receives the composer block rect so mouse
    /// hit-testing in `app::input` can detect double-clicks into the bar.
    pub composer_rect_slot: Option<&'a std::cell::Cell<Option<Rect>>>,
    /// Cell that, when present, receives the top visible wrapped row for the
    /// same composer render. Click-to-cursor uses this when long drafts scroll.
    pub composer_viewport_top_slot: Option<&'a std::cell::Cell<Option<usize>>>,
    /// Cell that, when present, receives this frame's chat-scroll hit
    /// layout — only set in the real-room message branch (synthetic
    /// entries like Discover/News/Showcase don't produce one).
    pub(crate) chat_hit_slot: Option<&'a std::cell::Cell<Option<ChatHitLayout>>>,
    /// Row offset inside a selected too-tall message, plus the overflow
    /// measurement written back for the input layer.
    pub selection_scroll: Option<&'a SelectionScroll>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ChatSelectionMode {
    Compact,
    Composer { lines: usize, max_lines: usize },
}

impl ChatSelectionMode {
    fn composer_height(self) -> u16 {
        let lines = match self {
            Self::Compact => 1,
            Self::Composer { lines, max_lines } => lines.min(max_lines),
        };
        lines as u16 + 2
    }
}

/// A room paired with the messages loaded for it, as the room rail sees it.
type RoomEntry = (ChatRoom, Vec<ChatMessage>);

pub(crate) struct ChatRoomListView<'a> {
    pub chat_rooms: &'a [RoomEntry],
    /// Away users (`common/away.rs`): a DM row whose peer is away carries
    /// the away glyph.
    pub away_user_ids: &'a HashSet<Uuid>,
    /// Registered "watch me" streams driving the rail's `stream` section.
    pub live_streams: &'a [crate::app::stream::registry::LiveStreamView],
    /// The room whose stream this session is playing, for its row's marker.
    pub stream_playing: Option<Uuid>,
    pub usernames: &'a UsernameLookup<'a>,
    pub unread_counts: &'a HashMap<Uuid, i64>,
    pub room_last_message_at: &'a HashMap<Uuid, Option<DateTime<Utc>>>,
    /// The moment the rail is drawn for: a room's unread goes stale against
    /// it (`rail_unread`).
    pub now: DateTime<Utc>,
    pub favorite_room_ids: &'a [Uuid],
    pub active_room_effects: &'a HashMap<Uuid, Vec<ActiveChatRoomEffect>>,
    pub collapsed_sections: &'a HashSet<RoomSection>,
    pub selected_room_id: Option<Uuid>,
    pub room_jump_active: bool,
    pub room_section_prefix_armed: bool,
    /// `ChatState::rail_scroll_nudge`: rows the rail sits off the selection.
    pub rail_scroll_nudge: isize,
    pub current_user_id: Uuid,
    pub ignored_user_ids: &'a HashSet<Uuid>,
    pub sticky_unread_dm: Option<Uuid>,
    pub feeds_available: bool,
    pub feeds_selected: bool,
    pub feeds_unread_count: i64,
    /// Gates the whole section: unlinked users reach the pane through `/cs` only.
    pub cyberspace_linked: bool,
    pub cyberspace_selected: bool,
    pub cyberspace_notifications_selected: bool,
    /// Unread entries, the `feeds` row's badge.
    pub cyberspace_feeds_unread: i64,
    /// Their notification counter, the `notifications` row's badge.
    pub cyberspace_notifications_unread: i64,
    /// The entry count is a floor, not a total: their probe page was full.
    pub cyberspace_unread_saturated: bool,
    /// Pinned cyberspace chat rooms, in rail order. Slots carry the index.
    pub cyberspace_rooms: &'a [String],
    pub cyberspace_room_selected: Option<usize>,
    /// One flag per pinned room, aligned with `cyberspace_rooms`: the rail
    /// dot for "messages since this user last sat in the room".
    pub cyberspace_room_unread: Vec<bool>,
    /// Pinned C-Mail conversations, in rail order, after the rooms.
    pub cyberspace_mail: &'a [late_core::models::cyberspace_account::CmailThread],
    pub cyberspace_mail_selected: Option<usize>,
    /// One unread count per pinned conversation, aligned with
    /// `cyberspace_mail`. Theirs, so these are real numbers.
    pub cyberspace_mail_unread: Vec<i64>,
    pub news_selected: bool,
    pub news_unread_count: i64,
    pub notifications_selected: bool,
    pub notifications_unread_count: i64,
    pub discover_selected: bool,
    pub showcase_selected: bool,
    pub showcase_unread_count: i64,
    pub work_selected: bool,
    pub work_unread_count: i64,
}

pub struct EmbeddedRoomChatView<'a> {
    /// Columns kept clear on each side of the messages. A surface that
    /// draws its own border around the chat (a boxed Home tile) passes 0, so the
    /// text sits one column in, as on Home; a bare panel passes 1.
    pub messages_inset: u16,
    pub title: &'a str,
    pub messages: &'a [ChatMessage],
    pub overlay: Option<&'a Overlay>,
    pub image_modal: Option<ImageModalView<'a>>,
    pub rows_cache: &'a mut ChatRowsCache,
    pub rows_versions: ChatRowsVersions,
    pub usernames: &'a UsernameLookup<'a>,
    pub countries: &'a HashMap<Uuid, String>,
    pub friend_user_ids: &'a HashSet<Uuid>,
    /// Users whose stream is on air; painted as the LIVE presence tag.
    pub live_user_ids: &'a HashSet<Uuid>,
    pub message_reactions: &'a HashMap<Uuid, Vec<ChatMessageReactionSummary>>,
    pub message_gilds: &'a HashMap<Uuid, ChatMessageGildSummary>,
    pub message_bug_issues: &'a HashMap<Uuid, BugIssueSummary>,
    pub inline_images: &'a HashMap<Uuid, InlinePreview>,
    /// News shares' #lounge cards by message id: those messages draw as
    /// the card.
    pub news_cards: &'a HashMap<Uuid, ArticleFeedItem>,
    /// The cards' video thumbnails as this terminal paints them, by
    /// article id (`news::State::pictures`).
    pub news_pictures: &'a HashMap<Uuid, Vec<Line<'static>>>,
    /// Hung Artboard pieces' #lounge cards by message id: those messages
    /// draw as the piece.
    pub gallery_cards: &'a HashMap<Uuid, GalleryPiece>,
    /// Pet spar `#lounge` cards by message id.
    pub spar_cards: &'a HashMap<Uuid, SparCard>,
    /// The viewer still has the Artboard content disclaimer on: a card
    /// names its piece without showing it.
    pub artboard_gated: bool,
    pub dividers: ChatDividers,
    pub current_user_id: Uuid,
    /// Voice channel for this view, drawn as a strip at the top when present.
    pub voice_channel_id: Option<Uuid>,
    pub voice_snapshot: &'a crate::app::voice::svc::VoiceSnapshot,
    pub voice_paired_cli_supports_voice: bool,
    pub show_flag_fallback: bool,
    pub selected_message_id: Option<Uuid>,
    pub selected_image_message: bool,
    pub highlighted_message_id: Option<Uuid>,
    pub reaction_picker_active: bool,
    pub composer: &'a TextArea<'static>,
    /// Whether the composer strip takes keys, and if not, what focuses it
    /// (the strip stays either way, so the rows never jump).
    pub composer_inert: ComposerInert,
    pub composing: bool,
    pub mention_matches: &'a [MentionMatch],
    pub mention_selected: usize,
    pub mention_active: bool,
    pub reply_author: Option<&'a str>,
    pub is_editing: bool,
    pub bonsai_glyphs: &'a HashMap<Uuid, String>,
    pub ladder_marks: &'a HashMap<Uuid, String>,
    pub chat_badges: &'a HashMap<Uuid, String>,
    pub profile_award_badges: &'a HashMap<Uuid, String>,
    pub drunk_levels: &'a HashMap<Uuid, u8>,
    /// Resolved 24h username-effect styles per author (see
    /// `common/username_effect.rs`); fg painted over the bare name only.
    pub name_flair: &'a HashMap<Uuid, ResolvedName>,
    /// Away users (`common/away.rs`, resolved once a second in `tick.rs`);
    /// painted as the trailing presence badge.
    pub away_user_ids: &'a HashSet<Uuid>,
    /// Stage-2 name-flicker hit this frame (first contact,
    /// `app/deadchannel/haunt`): the message whose author label is
    /// corrupted, plus its burst seed.
    pub name_flicker: Option<(Uuid, u64)>,
    pub translations: &'a HashMap<Uuid, TranslationDisplay>,
    pub translation_hidden: &'a HashSet<Uuid>,
    pub spoilers_revealed: &'a HashSet<Uuid>,
    pub keep_composer_focused: bool,
    /// Cell that, when present, receives the composer block rect so mouse
    /// hit-testing in `app::input` can detect double-clicks into the bar.
    pub composer_rect_slot: Option<&'a std::cell::Cell<Option<Rect>>>,
    /// Cell that, when present, receives the top visible wrapped row for the
    /// same composer render. Click-to-cursor uses this when long drafts scroll.
    pub composer_viewport_top_slot: Option<&'a std::cell::Cell<Option<usize>>>,
    /// Cell that, when present, receives this frame's chat-scroll hit
    /// layout (with `content` set to the painted text area, not the
    /// bordered frame).
    pub(crate) chat_hit_slot: Option<&'a std::cell::Cell<Option<ChatHitLayout>>>,
    /// Row offset inside a selected too-tall message, plus the overflow
    /// measurement written back for the input layer.
    pub selection_scroll: Option<&'a SelectionScroll>,
}

/// Where an embedded chat's pieces go inside its messages area: the voice
/// strip (when the chat has a voice channel) on the top row, the messages
/// below it. Both sit inside the same `messages_inset`, and the strip also
/// skips the rows' pad cell, so its text starts in the message text's column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EmbeddedChatLayout {
    pub voice_strip: Option<Rect>,
    pub messages: Rect,
}

pub(crate) fn embedded_chat_layout(
    area: Rect,
    messages_inset: u16,
    has_voice: bool,
) -> EmbeddedChatLayout {
    let area = horizontal_inset(area, messages_inset);
    let strip_height = match has_voice {
        true => crate::app::voice::ui::VOICE_STRIP_HEIGHT.min(area.height),
        false => 0,
    };
    // The strip's text skips the pad cell message rows open with, and
    // keeps the same cell clear on the right.
    let voice_strip = has_voice.then_some(horizontal_inset(
        Rect {
            height: strip_height,
            ..area
        },
        1,
    ));
    let messages_area = Rect {
        y: area.y + strip_height,
        height: area.height.saturating_sub(strip_height),
        ..area
    };
    EmbeddedChatLayout {
        voice_strip,
        messages: messages_area,
    }
}

/// An embedded room chat: messages above, the composer block at the bottom.
/// Returns the composer block's rect, for a surface that joins its own rules
/// into the block's borders.
pub fn draw_embedded_room_chat(
    frame: &mut Frame,
    area: Rect,
    mut view: EmbeddedRoomChatView<'_>,
    terminal_images: &mut TerminalImageFrame,
) -> Rect {
    let composer_text_width = area.width.saturating_sub(2).max(1) as usize;
    let total_composer_lines = chat_composer_lines_for_height(view.composer, composer_text_width)
        .max(composer_placeholder_lines(
            &ComposerBlockView {
                composer: view.composer,
                composing: view.composing,
                selected_message: view.selected_message_id.is_some(),
                selected_image_message: view.selected_image_message,
                reaction_picker_active: view.reaction_picker_active,
                reply_author: view.reply_author,
                is_editing: view.is_editing,
                mention_active: view.mention_active,
                mention_matches: view.mention_matches,
                mention_selected: view.mention_selected,
                keep_composer_focused: view.keep_composer_focused,
                inert: view.composer_inert,
                idle_hint: ComposerIdleHint::Room,
            },
            composer_text_width,
        ));
    let composer_height = total_composer_lines.min(4) as u16 + 2;
    let (messages_area, composer_area) = split_chat_and_composer(area, composer_height);
    draw_embedded_messages(frame, messages_area, &mut view, terminal_images);

    draw_composer_block(
        frame,
        composer_area,
        &ComposerBlockView {
            composer: view.composer,
            composing: view.composing,
            selected_message: view.selected_message_id.is_some(),
            selected_image_message: view.selected_image_message,
            reaction_picker_active: view.reaction_picker_active,
            reply_author: view.reply_author,
            is_editing: view.is_editing,
            mention_active: view.mention_active,
            mention_matches: view.mention_matches,
            mention_selected: view.mention_selected,
            keep_composer_focused: view.keep_composer_focused,
            inert: view.composer_inert,
            idle_hint: ComposerIdleHint::Room,
        },
    );
    record_composer_mouse_target(
        view.composer,
        composer_area,
        view.composer_rect_slot,
        view.composer_viewport_top_slot,
    );
    composer_area
}

/// The message half of an embedded room chat: the voice strip when the room
/// has one, then the message rows, the overlay and the image modal.
fn draw_embedded_messages(
    frame: &mut Frame,
    messages_area: Rect,
    view: &mut EmbeddedRoomChatView<'_>,
    terminal_images: &mut TerminalImageFrame,
) {
    let layout = embedded_chat_layout(
        messages_area,
        view.messages_inset,
        view.voice_channel_id.is_some(),
    );

    // A voice channel shows the compact voice strip at the top of the chat
    // panel; text-only views render unchanged.
    if let (Some(voice_channel_id), Some(strip)) = (view.voice_channel_id, layout.voice_strip) {
        let voice_view = crate::app::voice::ui::VoiceRoomView {
            snapshot: view.voice_snapshot,
            room_id: voice_channel_id,
            current_user_id: view.current_user_id,
            // Embedded game chats (house tables, daily boards) are never
            // stream rooms.
            on_air: None,
            paired_cli_supports_voice: view.voice_paired_cli_supports_voice,
        };
        crate::app::voice::ui::draw_voice_strip(frame, strip, &voice_view);
    }

    let messages_text_area = layout.messages;

    let height = messages_text_area.height.max(1) as usize;
    let width = messages_text_area.width.max(1) as usize;
    ensure_chat_rows_cache(
        view.rows_cache,
        view.messages.iter().collect(),
        width,
        ChatRowsContext {
            versions: view.rows_versions,
            current_user_id: view.current_user_id,
            live_user_ids: view.live_user_ids,
            show_flag_fallback: view.show_flag_fallback,
            usernames: view.usernames,
            countries: view.countries,
            friend_user_ids: view.friend_user_ids,
            bonsai_glyphs: view.bonsai_glyphs,
            ladder_marks: view.ladder_marks,
            chat_badges: view.chat_badges,
            profile_award_badges: view.profile_award_badges,
            message_reactions: view.message_reactions,
            message_gilds: view.message_gilds,
            message_bug_issues: view.message_bug_issues,
            inline_images: view.inline_images,
            news_cards: view.news_cards,
            news_pictures: view.news_pictures,
            gallery_cards: view.gallery_cards,
            spar_cards: view.spar_cards,
            artboard_gated: view.artboard_gated,
            dividers: view.dividers,
            drunk_levels: view.drunk_levels,
            name_flair: view.name_flair,
            away_user_ids: view.away_user_ids,
            name_flicker: view.name_flicker,
            translations: view.translations,
            translation_hidden: view.translation_hidden,
            spoilers_revealed: view.spoilers_revealed,
            // Embedded game chats are house tables and daily boards, never
            // the wire.
            runner_looks: None,
        },
    );
    let visible = visible_chat_rows(
        view.rows_cache,
        view.selected_message_id,
        view.highlighted_message_id,
        height,
        view.selection_scroll,
    );
    let chat_hits = visible.hits;
    let lines = if visible.lines.is_empty() {
        // The pad cell every message row opens with, so the placeholder
        // sits in the message text's column.
        vec![Line::from(vec![
            Span::raw(" "),
            Span::styled("No messages yet", Style::default().fg(theme::TEXT_DIM())),
        ])]
    } else {
        visible.lines
    };

    frame.render_widget(Paragraph::new(lines), messages_text_area);
    if let (Some(slot), false, false) = (
        view.chat_hit_slot,
        view.overlay.is_some(),
        view.image_modal.is_some(),
    ) {
        slot.set(Some(ChatHitLayout {
            content: messages_text_area,
            rows: chat_hits,
        }));
    }
    if let Some(overlay) = view.overlay {
        draw_overlay(frame, messages_text_area, overlay);
    }
    if let Some(image_modal) = view.image_modal {
        draw_image_modal(frame, messages_text_area, image_modal, terminal_images);
    }
}

struct RoomListRows {
    lines: Vec<Line<'static>>,
    hit_slots: Vec<Option<RoomSlot>>,
    selected_row_index: Option<usize>,
}

fn room_section_key_prefix(section: RoomSection, active: bool) -> String {
    if active {
        format!("[{}] ", section.shortcut() as char)
    } else {
        String::new()
    }
}

fn strip_room_section_header_prefix(mut text: &str) -> &str {
    loop {
        let trimmed = text.trim_start();
        if let Some(rest) = trimmed
            .strip_prefix("+ ")
            .or_else(|| trimmed.strip_prefix("- "))
        {
            text = rest;
            continue;
        }
        let bytes = trimmed.as_bytes();
        if bytes.len() >= 4
            && bytes[0] == b'['
            && bytes[2] == b']'
            && bytes[3].is_ascii_whitespace()
        {
            text = &trimmed[4..];
            continue;
        }
        return trimmed;
    }
}

/// Whether the cyberspace pane owns the center: its feeds row, its
/// notifications row, or an open chat room. All three draw through
/// `cyberspace::ui::draw_pane`, so they answer as one.
fn cyberspace_pane_selected(view: &ChatRenderInput<'_>) -> bool {
    view.cyberspace_selected
        || view.cyberspace_notifications_selected
        || view.cyberspace_room_selected.is_some()
        || view.cyberspace_mail_selected.is_some()
}

fn chat_selection_mode(view: &ChatRenderInput<'_>, area: Rect) -> ChatSelectionMode {
    let composer_text_width = area.width.saturating_sub(2).max(1) as usize;
    if view.notifications_selected
        || view.discover_selected
        || view.feeds_selected
        || cyberspace_pane_selected(view)
    {
        ChatSelectionMode::Compact
    } else if view.news_selected {
        ChatSelectionMode::Composer {
            lines: chat_composer_lines_for_height(view.news_composer, composer_text_width),
            max_lines: 8,
        }
    } else if view.showcase_selected || view.work_selected {
        ChatSelectionMode::Composer {
            lines: 1,
            max_lines: 1,
        }
    } else {
        ChatSelectionMode::Composer {
            lines: chat_composer_lines_for_height(view.composer, composer_text_width).max(
                composer_placeholder_lines(
                    &ComposerBlockView {
                        composer: view.composer,
                        composing: view.composing,
                        selected_message: view.selected_message_id.is_some(),
                        selected_image_message: view.selected_image_message,
                        reaction_picker_active: view.reaction_picker_active,
                        reply_author: view.reply_author,
                        is_editing: view.is_editing,
                        mention_active: view.mention_active,
                        mention_matches: view.mention_matches,
                        mention_selected: view.mention_selected,
                        keep_composer_focused: view.keep_composer_focused,
                        inert: ComposerInert::No,
                        idle_hint: ComposerIdleHint::Room,
                    },
                    composer_text_width,
                ),
            ),
            max_lines: 8,
        }
    }
}

#[cfg(test)]
fn chat_layout_for_selection(
    area: Rect,
    selection_mode: ChatSelectionMode,
) -> (Rect, Rect, Rect, Rect) {
    let composer_height = selection_mode.composer_height();
    let layout =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(composer_height)]).split(area);
    let body = layout[0];
    let composer_area = layout[1];
    let body_layout = Layout::horizontal([Constraint::Length(26), Constraint::Fill(1)]).split(body);
    (body, body_layout[0], body_layout[1], composer_area)
}

#[cfg(test)]
pub(crate) fn room_list_area(area: Rect, selection_mode: ChatSelectionMode) -> Rect {
    let (_, rooms_area, _, _) = chat_layout_for_selection(area, selection_mode);
    rooms_area
}

fn room_list_view_from_render_input<'a>(view: &'a ChatRenderInput<'a>) -> ChatRoomListView<'a> {
    ChatRoomListView {
        chat_rooms: view.chat_rooms,
        away_user_ids: view.away_user_ids,
        live_streams: view.live_streams,
        stream_playing: view.stream_playing,
        usernames: view.usernames,
        unread_counts: view.unread_counts,
        room_last_message_at: view.room_last_message_at,
        now: Utc::now(),
        favorite_room_ids: view.favorite_room_ids,
        active_room_effects: view.active_room_effects,
        collapsed_sections: view.collapsed_sections,
        selected_room_id: view.selected_room_id,
        room_jump_active: view.room_jump_active,
        room_section_prefix_armed: view.room_section_prefix_armed,
        rail_scroll_nudge: view.rail_scroll_nudge,
        current_user_id: view.current_user_id,
        ignored_user_ids: view.ignored_user_ids,
        sticky_unread_dm: view.sticky_unread_dm,
        feeds_available: view.feeds_view.has_feeds,
        feeds_selected: view.feeds_selected,
        feeds_unread_count: view.feeds_unread_count,
        cyberspace_linked: view
            .cyberspace
            .is_some_and(super::cyberspace::state::State::is_linked),
        cyberspace_selected: view.cyberspace_selected,
        cyberspace_notifications_selected: view.cyberspace_notifications_selected,
        cyberspace_feeds_unread: view.cyberspace_feeds_unread,
        cyberspace_notifications_unread: view.cyberspace_notifications_unread,
        cyberspace_unread_saturated: view.cyberspace_unread_saturated,
        cyberspace_rooms: view.cyberspace_rooms,
        cyberspace_room_selected: view.cyberspace_room_selected,
        cyberspace_room_unread: view
            .cyberspace
            .map(super::cyberspace::state::State::room_unread_flags)
            .unwrap_or_default(),
        cyberspace_mail: view.cyberspace_mail,
        cyberspace_mail_selected: view.cyberspace_mail_selected,
        cyberspace_mail_unread: view
            .cyberspace
            .map(super::cyberspace::state::State::cmail_unread_counts)
            .unwrap_or_default(),
        news_selected: view.news_selected,
        news_unread_count: view.news_unread_count,
        notifications_selected: view.notifications_selected,
        notifications_unread_count: view.notifications_unread_count,
        discover_selected: view.discover_selected,
        showcase_selected: view.showcase_selected,
        showcase_unread_count: view.showcase_unread_count,
        work_selected: view.work_selected,
        work_unread_count: view.work_unread_count,
    }
}

pub(crate) fn home_title_room_label(view: &ChatRenderInput<'_>) -> Option<String> {
    if view.feeds_selected {
        return Some("rss".to_string());
    }
    if view.cyberspace_selected {
        return Some("cyberspace feeds".to_string());
    }
    if view.cyberspace_notifications_selected {
        return Some("cyberspace notifications".to_string());
    }
    if let Some(index) = view.cyberspace_room_selected {
        return view
            .cyberspace_rooms
            .get(index)
            .map(|slug| format!("#{slug}"));
    }
    if view.news_selected {
        return Some("news".to_string());
    }
    if view.notifications_selected {
        return Some("mentions".to_string());
    }
    if view.discover_selected {
        return Some("browse rooms".to_string());
    }
    if view.showcase_selected {
        return Some("showcase".to_string());
    }
    if view.work_selected {
        return Some("work".to_string());
    }

    let room_id = view.selected_room_id?;
    let (room, _) = view
        .chat_rooms
        .iter()
        .find(|(room, _)| room.id == room_id)?;
    Some(room_display_label(
        room,
        view.usernames,
        view.current_user_id,
        view.away_user_ids,
    ))
}

pub(crate) fn room_list_hit_test(
    rooms_area: Rect,
    view: &ChatRoomListView<'_>,
    x: u16,
    y: u16,
) -> Option<RoomSlot> {
    if view.chat_rooms.is_empty() {
        return None;
    }

    let (list_area, _) = room_rail_split(rooms_area);
    if x < list_area.x || x >= list_area.right() || y < list_area.y || y >= list_area.bottom() {
        return None;
    }

    let room_rows = build_cozy_room_rail_rows(view, rooms_area.width.saturating_sub(2));
    let scroll = room_rail_scroll(
        &room_rows,
        list_area.height as usize,
        view.rail_scroll_nudge,
    );
    let row_index = scroll + (y - list_area.y) as usize;
    if let Some(slot) = room_rows.hit_slots.get(row_index).copied().flatten() {
        return Some(slot);
    }

    let clicked_line = room_rows
        .lines
        .get(row_index)
        .map(line_text)
        .unwrap_or_default();
    let clicked_line = strip_room_section_header_prefix(clicked_line.trim());
    let search_start = if clicked_line == "channels" {
        row_index + 1
    } else if clicked_line.is_empty()
        && room_rows
            .lines
            .get(row_index + 1)
            .map(line_text)
            .is_some_and(|line| strip_room_section_header_prefix(line.trim()) == "channels")
    {
        row_index + 2
    } else {
        return None;
    };

    room_rows
        .lines
        .iter()
        .zip(room_rows.hit_slots.iter())
        .skip(search_start)
        .take_while(|(line, _)| !line_text(line).trim().is_empty())
        .find_map(|(_, slot)| *slot)
}

/// If the click at `(x, y)` landed on a room in the rail's `bumped` strip,
/// return its slug: the row has no slot (the room is not yet one of the
/// user's), so the click opens it by name, the way `/join #slug` does.
pub(crate) fn room_list_bumped_hit_test(
    rooms_area: Rect,
    view: &ChatRoomListView<'_>,
    x: u16,
    y: u16,
) -> Option<String> {
    if view.chat_rooms.is_empty() {
        return None;
    }

    let (list_area, _) = room_rail_split(rooms_area);
    if x < list_area.x || x >= list_area.right() || y < list_area.y || y >= list_area.bottom() {
        return None;
    }

    let room_rows = build_cozy_room_rail_rows(view, rooms_area.width.saturating_sub(2));
    let scroll = room_rail_scroll(
        &room_rows,
        list_area.height as usize,
        view.rail_scroll_nudge,
    );
    let row_index = scroll + (y - list_area.y) as usize;
    if room_rows
        .hit_slots
        .get(row_index)
        .copied()
        .flatten()
        .is_some()
    {
        return None;
    }
    let text = room_rows.lines.get(row_index).map(line_text)?;
    let slug = text.trim().strip_prefix('#')?;
    bumped_join_room_slugs(view.active_room_effects)
        .into_iter()
        .find(|bumped| bumped == slug)
}

/// If the click at `(x, y)` landed on a collapsible section header in the
/// room rail, return that section. Used to toggle collapse on header click.
/// Checked before `room_list_hit_test` so header clicks toggle rather than
/// select a room.
pub(crate) fn room_list_section_hit_test(
    rooms_area: Rect,
    view: &ChatRoomListView<'_>,
    x: u16,
    y: u16,
) -> Option<RoomSection> {
    if view.chat_rooms.is_empty() {
        return None;
    }

    let (list_area, _) = room_rail_split(rooms_area);
    if x < list_area.x || x >= list_area.right() || y < list_area.y || y >= list_area.bottom() {
        return None;
    }

    let room_rows = build_cozy_room_rail_rows(view, rooms_area.width.saturating_sub(2));
    let scroll = room_rail_scroll(
        &room_rows,
        list_area.height as usize,
        view.rail_scroll_nudge,
    );
    let row_index = scroll + (y - list_area.y) as usize;
    // Header rows carry no slot; strip display affordances back to the section
    // label so clicks keep working while keyboard hints are visible.
    if room_rows
        .hit_slots
        .get(row_index)
        .copied()
        .flatten()
        .is_some()
    {
        return None;
    }
    let text = room_rows.lines.get(row_index).map(line_text)?;
    let label = strip_room_section_header_prefix(text.trim());
    RoomSection::from_label(label)
}

pub(crate) fn room_list_panel_contains(
    rooms_area: Rect,
    view: &ChatRoomListView<'_>,
    x: u16,
    y: u16,
) -> bool {
    if view.chat_rooms.is_empty() {
        return false;
    }

    x >= rooms_area.x && x < rooms_area.right() && y >= rooms_area.y && y < rooms_area.bottom()
}

/// Cozy room rail for the merged shell. Anchored by a single thin vertical
/// separator on its RIGHT edge; the rest is borderless. Quiet section labels,
/// left-bar accent on the active row, dim trailing unread numbers.
pub fn draw_room_list_rail(frame: &mut Frame, area: Rect, view: &ChatRenderInput<'_>) {
    // The gutter beside the rail tile is its separator (`zen::ui`); the
    // rail keeps a column of air on its right.
    let room_list_view = room_list_view_from_render_input(view);
    let room_rows = build_cozy_room_rail_rows(&room_list_view, area.width.saturating_sub(2));

    let hint_lines = build_rail_nav_hint_lines();
    let (list_area, hint_area) = room_rail_split(area);

    let scroll = room_rail_scroll(
        &room_rows,
        list_area.height as usize,
        room_list_view.rail_scroll_nudge,
    );
    let visible_height = list_area.height as usize;

    // Repaint any active-row accent bar in the list area's leftmost gutter.
    let buf = frame.buffer_mut();
    for (i, line) in room_rows
        .lines
        .iter()
        .skip(scroll)
        .take(visible_height)
        .enumerate()
    {
        let y = list_area.y + i as u16;
        if y >= list_area.bottom() {
            break;
        }
        if line
            .spans
            .first()
            .is_some_and(|s| s.content.as_ref() == "▌")
            && let Some(cell) = buf.cell_mut((area.x + 1, y))
        {
            cell.set_symbol("▌").set_fg(theme::AMBER());
        }
    }

    // Strip the sentinel marker span before rendering text.
    let display_lines: Vec<Line<'static>> = room_rows
        .lines
        .into_iter()
        .skip(scroll)
        .take(visible_height)
        .map(|line| {
            if line
                .spans
                .first()
                .is_some_and(|s| s.content.as_ref() == "▌")
            {
                Line::from(line.spans.into_iter().skip(1).collect::<Vec<_>>())
            } else {
                line
            }
        })
        .collect();

    frame.render_widget(Paragraph::new(display_lines), list_area);

    if let Some(hint_area) = hint_area {
        let buf = frame.buffer_mut();
        for dx in 0..hint_area.width {
            if let Some(cell) = buf.cell_mut((hint_area.x + dx, hint_area.y)) {
                cell.set_symbol("─").set_fg(theme::BORDER_DIM());
            }
            if let Some(cell) =
                buf.cell_mut((hint_area.x + dx, hint_area.bottom().saturating_sub(1)))
            {
                cell.set_symbol("─").set_fg(theme::BORDER_DIM());
            }
        }

        // Render the hint lines between the footer separators.
        let hint_render_area = Rect {
            x: hint_area.x,
            y: hint_area.y + 1,
            width: hint_area.width,
            height: hint_area.height.saturating_sub(2),
        };
        frame.render_widget(Paragraph::new(hint_lines), hint_render_area);
    }
}

/// The rail's room list and, when the rail is tall enough, its pinned
/// nav-hint footer. Content lives inside: 2 cols left padding, 2 cols right
/// (separator + 1). The footer reserves a top border, the hint rows and a
/// bottom border; a rail too short for that gets no hints.
fn room_rail_split(area: Rect) -> (Rect, Option<Rect>) {
    let inner = room_rail_inner_area(area);
    let footer_reserve = build_rail_nav_hint_lines().len() as u16 + 2;
    if inner.height > footer_reserve + 2 {
        let split = Layout::vertical([Constraint::Fill(1), Constraint::Length(footer_reserve)])
            .split(inner);
        (split[0], Some(split[1]))
    } else {
        (inner, None)
    }
}

/// First visible rail row: the selection-centred position moved by the
/// user's scroll nudge, clamped to the rows there are.
fn room_rail_scroll(room_rows: &RoomListRows, visible_height: usize, nudge: isize) -> usize {
    let (base, max_scroll) = room_rail_scroll_base(room_rows, visible_height);
    base.saturating_add_signed(nudge).min(max_scroll)
}

fn room_rail_scroll_base(room_rows: &RoomListRows, visible_height: usize) -> (usize, usize) {
    let total = room_rows.lines.len();
    (
        rooms_scroll_for_selection(total, visible_height, room_rows.selected_row_index),
        total.saturating_sub(visible_height),
    )
}

/// `(selection-centred scroll, max scroll)` for the rail drawn in
/// `rooms_area`, so input can keep the nudge inside the rows there are
/// instead of letting it run past either end.
pub(crate) fn room_rail_scroll_bounds(
    rooms_area: Rect,
    view: &ChatRoomListView<'_>,
) -> (usize, usize) {
    let (list_area, _) = room_rail_split(rooms_area);
    let room_rows = build_cozy_room_rail_rows(view, rooms_area.width.saturating_sub(2));
    room_rail_scroll_base(&room_rows, list_area.height as usize)
}

fn room_rail_inner_area(area: Rect) -> Rect {
    Rect {
        x: area.x + 2,
        y: area.y + 1,
        width: area.width.saturating_sub(4),
        height: area.height.saturating_sub(1),
    }
}

fn line_text(line: &Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

/// Builds the cozy rail rows. Active rows are tagged with a sentinel `▌` span
/// at index 0 so the renderer can paint a one-column accent bar in the gutter.
/// That sentinel is stripped before final paint.
fn build_cozy_room_rail_rows(view: &ChatRoomListView<'_>, width: u16) -> RoomListRows {
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut hit_slots: Vec<Option<RoomSlot>> = Vec::new();
    let mut selected_row_index = None;
    let inner_width = width.saturating_sub(3) as usize; // 2 left gutter + 1 right margin
    // Cells a row label may use: the jump-key prefix (`k ` or two blanks)
    // when room-jump is active, plus four for the badge and its gap.
    let key_width = if view.room_jump_active { 2 } else { 0 };
    let label_max = inner_width.saturating_sub(key_width + 4);
    let order = visual_order_for_rooms(RoomVisualOrderInput {
        rooms: view.chat_rooms,
        user_id: view.current_user_id,
        usernames: view.usernames,
        unread_counts: view.unread_counts,
        room_last_message_at: view.room_last_message_at,
        feeds_available: view.feeds_available,
        cyberspace_linked: view.cyberspace_linked,
        cyberspace_rooms: view.cyberspace_rooms,
        cyberspace_mail: view.cyberspace_mail,
        favorite_room_ids: view.favorite_room_ids,
        collapsed_sections: view.collapsed_sections,
        ignored_user_ids: view.ignored_user_ids,
        sticky_unread_dm: view.sticky_unread_dm,
        live_streams: view.live_streams,
    });
    // Bumped rooms are advertised at the top of the rail; they are not part
    // of `order`, so they take no jump key and never participate in
    // selection or navigation. A click opens one (`room_list_bumped_hit_test`).
    let bumped_slugs = bumped_join_room_slugs(view.active_room_effects);
    let jump_targets: HashMap<RoomSlot, u8> = order
        .iter()
        .copied()
        .zip(ROOM_JUMP_KEYS.iter().copied())
        .collect();

    let blank = || Line::raw("");
    // Collapsible-section header: a leading `+`/`-` toggle drawn in
    // TEXT_BRIGHT so it stays legible against every theme background, then
    // the faint italic label. Clicking anywhere on this row toggles it.
    let collapsed_set = view.collapsed_sections;
    let section_header = |section: RoomSection| -> Line<'static> {
        let collapsed = collapsed_set.contains(&section);
        let toggle = if collapsed { "+ " } else { "- " };
        let mut spans = Vec::new();
        if view.room_section_prefix_armed {
            spans.push(Span::styled(
                room_section_key_prefix(section, true),
                Style::default()
                    .fg(theme::AMBER_DIM())
                    .add_modifier(Modifier::BOLD),
            ));
        }
        spans.extend([
            Span::styled(
                toggle,
                Style::default()
                    .fg(theme::TEXT_BRIGHT())
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                section.label().to_string(),
                Style::default()
                    .fg(theme::TEXT_FAINT())
                    .add_modifier(Modifier::ITALIC),
            ),
        ]);
        Line::from(spans)
    };
    // Header for the groups that carry no collapse toggle: the bumped-room
    // strip and the promoted unread DMs.
    let plain_section_header = |label: &'static str| -> Line<'static> {
        Line::from(Span::styled(
            label,
            Style::default()
                .fg(theme::AMBER_DIM())
                .add_modifier(Modifier::ITALIC),
        ))
    };

    let item_row = |label: String,
                    unread: RailUnread,
                    badge: String,
                    active: bool,
                    jump_key: Option<u8>|
     -> Line<'static> {
        let key_prefix = if view.room_jump_active {
            jump_key
                .map(|key| format!("{} ", key as char))
                .unwrap_or_else(|| "  ".to_string())
        } else {
            String::new()
        };
        let display_label = text_layout::ellipsize(&label, label_max);
        let display = format!("{key_prefix}{display_label}");
        let used = text_layout::width(display.as_str());
        // A stale row keeps its count and gives up its light: the name
        // reads like a read room and the badge fades.
        let (unread_name_color, badge) = match unread {
            RailUnread::Read => (theme::TEXT_DIM(), None),
            RailUnread::Fresh => (theme::TEXT(), Some((badge, theme::AMBER_DIM()))),
            RailUnread::Stale => (theme::TEXT_DIM(), Some((badge, theme::TEXT_FAINT()))),
        };
        let mut spans = Vec::new();
        if active {
            spans.push(Span::raw("▌"));
        }
        let name_color = if active {
            theme::AMBER()
        } else {
            unread_name_color
        };
        let name_modifier = if active {
            Modifier::BOLD
        } else {
            Modifier::empty()
        };
        spans.push(Span::styled(
            display,
            Style::default().fg(name_color).add_modifier(name_modifier),
        ));
        if let Some((badge, badge_color)) = badge {
            let pad = inner_width.saturating_sub(used + text_layout::width(badge.as_str()));
            spans.push(Span::raw(" ".repeat(pad)));
            spans.push(Span::styled(badge, Style::default().fg(badge_color)));
        }
        Line::from(spans)
    };

    let mut push_row = |line: Line<'static>, slot: Option<RoomSlot>, selected: bool| {
        lines.push(line);
        hit_slots.push(slot);
        if selected {
            selected_row_index = Some(lines.len() - 1);
        }
    };
    let push_slot =
        |slot: RoomSlot, push_row: &mut dyn FnMut(Line<'static>, Option<RoomSlot>, bool)| {
            let active = cozy_slot_selected(view, slot);
            let (label, unread) = room_slot_label_and_unread(view, slot, label_max);
            let badge = room_slot_badge(view, slot, unread);
            push_row(
                item_row(
                    label,
                    rail_unread(view, slot, unread),
                    badge,
                    active,
                    jump_targets.get(&slot).copied(),
                ),
                Some(slot),
                active,
            );
        };

    // `order` already excludes collapsed sections' rooms, so `favorite_slots`
    // is empty when Favorites is collapsed. `favorite_ids` is derived from the
    // raw favorite list instead — collapse must not change which rooms count
    // as favorites for the Core/Channels/DM exclusions below.
    let favorite_slots: Vec<RoomSlot> = view
        .favorite_room_ids
        .iter()
        .copied()
        .map(|id| synthetic_slot_for_favorite_id(id).unwrap_or(RoomSlot::Room(id)))
        .filter(|slot| order.contains(slot))
        .collect();
    let favorite_ids: std::collections::HashSet<Uuid> = view
        .favorite_room_ids
        .iter()
        .copied()
        .filter(|id| match synthetic_slot_for_favorite_id(*id) {
            Some(RoomSlot::Feeds) => view.feeds_available,
            Some(_) => true,
            None => view
                .chat_rooms
                .iter()
                .any(|(r, _)| r.id == *id && is_rail_room(r, view.favorite_room_ids)),
        })
        .collect();
    let favorited = |slot: RoomSlot| -> bool {
        synthetic_favorite_id(slot).is_some_and(|id| favorite_ids.contains(&id))
    };
    if !bumped_slugs.is_empty() {
        push_row(plain_section_header("bumped"), None, false);
        for slug in &bumped_slugs {
            push_row(
                Line::from(Span::styled(
                    format!("#{slug}"),
                    Style::default().fg(theme::AMBER_DIM()),
                )),
                None,
                false,
            );
        }
        push_row(blank(), None, false);
    }

    if !favorite_ids.is_empty() {
        push_row(section_header(RoomSection::Favorites), None, false);
        for slot in favorite_slots {
            push_slot(slot, &mut push_row);
        }
        push_row(blank(), None, false);
    }

    // Lounge first, then what is new in the house (News, RSS when
    // available), then the other permanent rooms and Mentions. Mirrors
    // `state.rs::visual_order_for_rooms`.
    let core_order = ["lounge", "announcements", "suggestions", "bugs"];
    let [lounge, core_rest @ ..] = core_order;
    let core_room = |slug: &str| {
        view.chat_rooms
            .iter()
            .find(|(r, _)| {
                is_chat_list_room(r)
                    && r.permanent
                    && r.slug.as_deref() == Some(slug)
                    && !favorite_ids.contains(&r.id)
            })
            .map(|(room, _)| room.id)
    };
    let core_collapsed = collapsed_set.contains(&RoomSection::Core);
    push_row(section_header(RoomSection::Core), None, false);
    if !core_collapsed {
        if let Some(room_id) = core_room(lounge) {
            push_slot(RoomSlot::Room(room_id), &mut push_row);
        }
        if !favorited(RoomSlot::News) {
            push_slot(RoomSlot::News, &mut push_row);
        }
        if view.feeds_available && !favorited(RoomSlot::Feeds) {
            push_slot(RoomSlot::Feeds, &mut push_row);
        }
        for slug in core_rest {
            if let Some(room_id) = core_room(slug) {
                push_slot(RoomSlot::Room(room_id), &mut push_row);
            }
        }
        if !favorited(RoomSlot::Notifications) {
            push_slot(RoomSlot::Notifications, &mut push_row);
        }
        // Voice sits directly above Discover ("+ browse rooms") at the bottom of Core.
        if let Some((room, _)) = view.chat_rooms.iter().find(|(r, _)| {
            is_chat_list_room(r)
                && r.permanent
                && r.slug.as_deref() == Some("voice")
                && !favorite_ids.contains(&r.id)
        }) {
            push_slot(RoomSlot::Room(room.id), &mut push_row);
        }
        // The haunted channel, once invited in: the last room in Core.
        if let Some((room, _)) = view
            .chat_rooms
            .iter()
            .find(|(r, _)| is_deadchannel_room(r) && !favorite_ids.contains(&r.id))
        {
            push_slot(RoomSlot::Room(room.id), &mut push_row);
        }
        // Discover ("+ browse rooms") is the last entry in Core.
        if !favorited(RoomSlot::Discover) {
            push_slot(RoomSlot::Discover, &mut push_row);
        }
    }

    // Stream: live "watch me" streams, directly under Core, mirroring
    // `visual_order_for_rooms`. The section only exists while somebody is
    // live; a pending stream gets no row. A favorited stream room keeps its
    // Favorites row instead, live or not.
    let section_streams: Vec<Uuid> = view
        .live_streams
        .iter()
        .filter(|stream| stream.live && !favorite_ids.contains(&stream.room_id))
        .map(|stream| stream.room_id)
        .collect();
    if !section_streams.is_empty() {
        push_row(blank(), None, false);
        push_row(section_header(RoomSection::Stream), None, false);
        if !collapsed_set.contains(&RoomSection::Stream) {
            for room_id in section_streams {
                push_slot(RoomSlot::Room(room_id), &mut push_row);
            }
        }
    }

    // Cyberspace: the feeds pane plus this user's pinned chat rooms, under a
    // header of their own. Linked accounts only, mirroring
    // `visual_order_for_rooms`. A row here that the navigation order does not
    // have (or the reverse) is a slot the user can land on but never see.
    if view.cyberspace_linked {
        push_row(blank(), None, false);
        push_row(section_header(RoomSection::Cyberspace), None, false);
        if !collapsed_set.contains(&RoomSection::Cyberspace) {
            push_slot(RoomSlot::Cyberspace, &mut push_row);
            push_slot(RoomSlot::CyberspaceNotifications, &mut push_row);
            for index in 0..view.cyberspace_rooms.len() {
                push_slot(RoomSlot::CyberspaceRoom(index), &mut push_row);
            }
            for index in 0..view.cyberspace_mail.len() {
                push_slot(RoomSlot::CyberspaceMail(index), &mut push_row);
            }
        }
    }

    // DMs split in two: the ones wanting an answer ride directly under Core,
    // the rest keep the bottom of the rail. Favorited DMs stay in Favorites,
    // and an ignored peer's DM shows in neither (same rule as
    // `visual_order_for_rooms`, which is the navigation half of this mirror).
    let (mut unread_dms, mut dms): (Vec<&RoomEntry>, Vec<&RoomEntry>) = view
        .chat_rooms
        .iter()
        .filter(|(r, _)| {
            let dm = match r.kind {
                RoomKind::Dm => true,
                RoomKind::Lounge
                | RoomKind::Language
                | RoomKind::Topic(_)
                | RoomKind::Game(_)
                | RoomKind::Deadchannel
                | RoomKind::Nightcap => false,
            };
            dm && !favorite_ids.contains(&r.id)
                && !dm_peer_is_ignored(r, view.current_user_id, view.ignored_user_ids)
        })
        .partition(|(r, _)| dm_is_promoted_unread(r.id, view.unread_counts, view.sticky_unread_dm));
    let sort_dms = |dms: &mut [&RoomEntry]| {
        dms.sort_by(|(a_room, _), (b_room, _)| {
            compare_dm_rooms_for_nav(
                a_room,
                b_room,
                view.current_user_id,
                view.usernames,
                view.unread_counts,
                view.room_last_message_at,
            )
        });
    };
    sort_dms(&mut unread_dms);
    sort_dms(&mut dms);

    if !unread_dms.is_empty() {
        push_row(blank(), None, false);
        push_row(plain_section_header("unread dms"), None, false);
        for (room, _) in &unread_dms {
            push_slot(RoomSlot::Room(room.id), &mut push_row);
        }
    }

    let channels: Vec<&RoomEntry> = view
        .chat_rooms
        .iter()
        .filter(|(r, _)| {
            let channel = match r.kind {
                RoomKind::Lounge | RoomKind::Language | RoomKind::Topic(_) => true,
                RoomKind::Dm | RoomKind::Game(_) | RoomKind::Deadchannel | RoomKind::Nightcap => {
                    false
                }
            };
            channel
                && !core_order.contains(&r.slug.as_deref().unwrap_or(""))
                && r.slug.as_deref() != Some("voice")
                && !favorite_ids.contains(&r.id)
        })
        .collect();
    if !channels.is_empty() {
        push_row(blank(), None, false);
        push_row(section_header(RoomSection::Channels), None, false);
        if !collapsed_set.contains(&RoomSection::Channels) {
            for (room, _) in channels {
                push_slot(RoomSlot::Room(room.id), &mut push_row);
            }
        }
    }

    if !dms.is_empty() {
        push_row(blank(), None, false);
        push_row(section_header(RoomSection::Dms), None, false);
        if !collapsed_set.contains(&RoomSection::Dms) {
            for (room, _) in dms {
                push_slot(RoomSlot::Room(room.id), &mut push_row);
            }
        }
    }

    RoomListRows {
        lines,
        hit_slots,
        selected_row_index,
    }
}

/// How long after a room's newest message its unread still counts as news.
/// A week, because the house moves slowly: a channel can go days between
/// messages and still be alive.
const STALE_UNREAD_AFTER: chrono::Duration = chrono::Duration::days(7);

/// What a rail row says about unread messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RailUnread {
    Read,
    /// Bright name, amber badge: something is waiting.
    Fresh,
    /// Unread, but the room has been silent for `STALE_UNREAD_AFTER`: the
    /// badge stays and the row draws like a read one, so a bright row always
    /// means something happened lately.
    Stale,
}

/// Only a room nobody wrote to you in can go stale. A DM is addressed to
/// you however old it is, and the synthetic rows count things that carry
/// no room activity time.
fn rail_unread(view: &ChatRoomListView<'_>, slot: RoomSlot, unread: i64) -> RailUnread {
    if unread <= 0 {
        return RailUnread::Read;
    }
    let room_id = match slot {
        RoomSlot::Room(room_id) => room_id,
        RoomSlot::Feeds
        | RoomSlot::News
        | RoomSlot::Cyberspace
        | RoomSlot::CyberspaceNotifications
        | RoomSlot::CyberspaceRoom(_)
        | RoomSlot::CyberspaceMail(_)
        | RoomSlot::Notifications
        | RoomSlot::Discover
        | RoomSlot::Showcase
        | RoomSlot::Work => return RailUnread::Fresh,
    };
    let Some((room, _)) = view.chat_rooms.iter().find(|(room, _)| room.id == room_id) else {
        return RailUnread::Fresh;
    };
    match room.kind {
        RoomKind::Dm => RailUnread::Fresh,
        RoomKind::Lounge
        | RoomKind::Language
        | RoomKind::Topic(_)
        | RoomKind::Game(_)
        | RoomKind::Deadchannel
        | RoomKind::Nightcap => match room_activity_at(room_id, view.room_last_message_at) {
            Some(last) if view.now - last >= STALE_UNREAD_AFTER => RailUnread::Stale,
            Some(_) | None => RailUnread::Fresh,
        },
    }
}

/// Unread badge text. Counts are capped in SQL at
/// `ChatRoomMember::UNREAD_COUNT_CAP`, so anything at the cap means "at least
/// this many" and renders as `99+` rather than a misleading exact number.
/// Applies to feed badges too, which are uncapped in the DB but read the same
/// way on screen.
fn format_unread_badge(unread: i64) -> String {
    if unread >= ChatRoomMember::UNREAD_COUNT_CAP {
        format!("{}+", ChatRoomMember::UNREAD_COUNT_CAP - 1)
    } else {
        unread.to_string()
    }
}

/// The badge text for a slot. Rooms saturate at their SQL cap (`99+`), while
/// the cyberspace feeds row and the news row saturate far earlier: each counts
/// unread entries out of a bounded page (ten probed entries, the twenty-article
/// news snapshot), so a full page means "at least this many" and the badge has
/// to read as a floor rather than name a total it cannot stand behind.
fn room_slot_badge(view: &ChatRoomListView<'_>, slot: RoomSlot, unread: i64) -> String {
    match slot {
        // The notifications count comes from its own counter endpoint and is
        // exact.
        RoomSlot::Cyberspace if view.cyberspace_unread_saturated => "9+".to_string(),
        // Counted from the shared news snapshot, so it saturates at that
        // snapshot's size.
        RoomSlot::News => super::news::state::news_unread_label(unread),
        // A dot, never a number: their roster names a room's last_message_at
        // but counting would take a per-room history fetch every poll.
        RoomSlot::CyberspaceRoom(_) => "●".to_string(),
        _ => format_unread_badge(unread),
    }
}

fn room_slot_label_and_unread(
    view: &ChatRoomListView<'_>,
    slot: RoomSlot,
    label_max: usize,
) -> (String, i64) {
    match slot {
        RoomSlot::Room(room_id) => {
            // A stream row carries the show, not the room: the streamer and
            // the bracketed watcher count; the title lives in the room's
            // stream header. It also renders before this user is a member
            // (the room may be missing from `chat_rooms` entirely).
            if let Some(stream) = view
                .live_streams
                .iter()
                .find(|stream| stream.room_id == room_id)
            {
                let unread = view.unread_counts.get(&room_id).copied().unwrap_or(0);
                let playing_here = view.stream_playing == Some(room_id);
                return (stream_rail_label(stream, playing_here, label_max), unread);
            }
            let Some((room, _)) = view.chat_rooms.iter().find(|(room, _)| room.id == room_id)
            else {
                return ("room".to_string(), 0);
            };
            let label = room_display_label(
                room,
                view.usernames,
                view.current_user_id,
                view.away_user_ids,
            );
            let unread = view.unread_counts.get(&room.id).copied().unwrap_or(0);
            (label, unread)
        }
        RoomSlot::Feeds => ("rss".to_string(), view.feeds_unread_count),
        RoomSlot::News => ("news".to_string(), view.news_unread_count),
        // Under the `cyberspace` header this row is their feed, not the whole
        // site: the chat rooms beside it are cyberspace too.
        RoomSlot::Cyberspace => ("feeds".to_string(), view.cyberspace_feeds_unread),
        RoomSlot::CyberspaceNotifications => (
            "notifications".to_string(),
            view.cyberspace_notifications_unread,
        ),
        // Bare slugs, like every other room row in this rail. The "unread" is
        // a flag, not a count: the roster's last_message_at against this
        // user's read cursor, rendered as a dot by `room_slot_badge`.
        RoomSlot::CyberspaceRoom(index) => (
            match view.cyberspace_rooms.get(index) {
                Some(slug) => slug.clone(),
                None => "room".to_string(),
            },
            i64::from(
                view.cyberspace_room_unread
                    .get(index)
                    .copied()
                    .unwrap_or(false),
            ),
        ),
        // `@name`, like a DM row: a conversation is a person, not a place.
        // The count is real, straight off their conversation list.
        RoomSlot::CyberspaceMail(index) => (
            match view.cyberspace_mail.get(index) {
                Some(thread) => format!("@{}", thread.username),
                None => "@?".to_string(),
            },
            view.cyberspace_mail_unread.get(index).copied().unwrap_or(0),
        ),
        RoomSlot::Notifications => ("mentions".to_string(), view.notifications_unread_count),
        RoomSlot::Discover => ("+ browse rooms".to_string(), 0),
        RoomSlot::Showcase => ("showcase".to_string(), view.showcase_unread_count),
        RoomSlot::Work => ("work".to_string(), view.work_unread_count),
    }
}

/// The voice strip's ON AIR view for a room with a registered stream.
fn stream_on_air_view(
    stream: &crate::app::stream::registry::LiveStreamView,
) -> crate::app::voice::ui::OnAirView {
    crate::app::voice::ui::OnAirView { live: stream.live }
}

/// A stream's watcher count in brackets, `[3]` (zero included), or `[…]`
/// while it is pending: the watch count only means something once frames
/// flow. Shared by the rail row and the Home chat tile title, so the two
/// surfaces read the same number the same way.
pub(crate) fn stream_count_badge(stream: &crate::app::stream::registry::LiveStreamView) -> String {
    match stream.live {
        true => format!("[{}]", stream.watching),
        false => "[…]".to_string(),
    }
}

/// The rail row label for one stream: `▶ mat [3]`, the bracket being the
/// watcher count (zero included). The title lives in the room's stream
/// header, not here: the row already carries the unread badge on its right,
/// and a second bare number would read as the same thing. A pending stream
/// (registered, no media yet) shows `[…]` in the count's slot; the watch
/// count only means something once frames flow.
///
/// The stream this session is playing leads with `♪` instead of `▶`: its
/// sound follows the user into other rooms, and this is where it says
/// which stream that is.
///
/// The label fits `max_width` by shortening the username, never the bracket:
/// the row renderer clips labels from the right, which would drop the count
/// first and end the row in the same `…` a pending stream shows. A username
/// can run 32 characters while the rail leaves the label 17 cells or fewer,
/// so a long name is the ordinary case, not a corner.
fn stream_rail_label(
    stream: &crate::app::stream::registry::LiveStreamView,
    playing_here: bool,
    max_width: usize,
) -> String {
    let count = stream_count_badge(stream);
    // The marker and a space before the name, one space before the count.
    let name_budget = max_width.saturating_sub(3 + text_layout::width(count.as_str()));
    let name = text_layout::ellipsize(&stream.username, name_budget);
    let marker = match playing_here {
        true => '♪',
        false => '▶',
    };
    format!("{marker} {name} {count}")
}

/// Slugs of public topic rooms currently carrying a `room_bump` effect,
/// sorted alphabetically. These are advertised as text rows at the top
/// of the rail (no slot, no selection, no jump key).
pub(crate) fn bumped_join_room_slugs(
    active_room_effects: &HashMap<Uuid, Vec<ActiveChatRoomEffect>>,
) -> Vec<String> {
    let mut slugs = active_room_effects
        .values()
        .filter_map(|effects| {
            let first = effects.first()?;
            let public_topic = match first.room_kind {
                RoomKind::Topic(RoomVisibility::Public) => true,
                RoomKind::Lounge
                | RoomKind::Language
                | RoomKind::Topic(RoomVisibility::Private)
                | RoomKind::Dm
                | RoomKind::Game(_)
                | RoomKind::Deadchannel
                | RoomKind::Nightcap => false,
            };
            (has_room_effect(effects, "room_bump")
                && public_topic
                && !first.room_permanent
                && first
                    .room_slug
                    .as_deref()
                    .is_some_and(|slug| !slug.is_empty()))
            .then(|| first.room_slug.clone().unwrap_or_default())
        })
        .collect::<Vec<_>>();
    slugs.sort();
    slugs
}

fn has_room_effect(effects: &[ActiveChatRoomEffect], effect_kind: &str) -> bool {
    effects
        .iter()
        .any(|effect| effect.effect_kind == effect_kind)
}

fn room_display_label(
    room: &ChatRoom,
    usernames: &UsernameLookup<'_>,
    current_user_id: Uuid,
    away_user_ids: &HashSet<Uuid>,
) -> String {
    let base_label = || {
        room.slug
            .as_deref()
            .map(str::to_string)
            .unwrap_or_else(|| room.kind.as_str().to_string())
    };
    match room.kind {
        RoomKind::Dm => dm_display_label(room, usernames, current_user_id, away_user_ids),
        RoomKind::Topic(RoomVisibility::Private) | RoomKind::Game(RoomVisibility::Private) => {
            format!("🔒 {}", base_label())
        }
        RoomKind::Lounge
        | RoomKind::Language
        | RoomKind::Topic(RoomVisibility::Public)
        | RoomKind::Game(RoomVisibility::Public)
        | RoomKind::Deadchannel
        | RoomKind::Nightcap => base_label(),
    }
}

/// Nav-hint footer. Caller pins this to the bottom of the rail so the
/// hints stay anchored regardless of how long the room list is.
fn build_rail_nav_hint_lines() -> Vec<Line<'static>> {
    let key = |k: &str| -> Span<'static> {
        Span::styled(
            k.to_string(),
            Style::default()
                .fg(theme::AMBER_DIM())
                .add_modifier(Modifier::BOLD),
        )
    };
    let hint = |s: &str| -> Span<'static> {
        Span::styled(s.to_string(), Style::default().fg(theme::TEXT_FAINT()))
    };
    // Three rows, 20 columns: keys that share a verb share a row, and the
    // hint column lines up at column 10 on every row.
    vec![
        Line::from(vec![key("h l sp ^/"), hint(" jump room")]),
        Line::from(vec![key("^h ^l f"), hint("   scroll/fav")]),
        Line::from(vec![key("[ ]/z"), hint("     sort/fold")]),
    ]
}

fn cozy_slot_selected(view: &ChatRoomListView<'_>, slot: RoomSlot) -> bool {
    is_selected_slot(
        slot,
        SelectedRoomSlotState {
            selected_room_id: view.selected_room_id,
            feeds_selected: view.feeds_selected,
            news_selected: view.news_selected,
            cyberspace_selected: view.cyberspace_selected,
            cyberspace_notifications_selected: view.cyberspace_notifications_selected,
            cyberspace_room_selected: view.cyberspace_room_selected,
            cyberspace_mail_selected: view.cyberspace_mail_selected,
            notifications_selected: view.notifications_selected,
            discover_selected: view.discover_selected,
            showcase_selected: view.showcase_selected,
            work_selected: view.work_selected,
        },
    )
}

/// `@ name`, with the away glyph after it while the peer is away.
fn dm_display_label(
    room: &ChatRoom,
    usernames: &UsernameLookup<'_>,
    current_user_id: Uuid,
    away_user_ids: &HashSet<Uuid>,
) -> String {
    let other = if room.dm_user_a == Some(current_user_id) {
        room.dm_user_b
    } else {
        room.dm_user_a
    };
    let name = other
        .and_then(|id| usernames.get(&id).cloned())
        .unwrap_or_else(|| "?".to_string());
    match other.is_some_and(|id| away_user_ids.contains(&id)) {
        true => format!("@ {name} {}", crate::app::common::away::AWAY_GLYPH),
        false => format!("@ {name}"),
    }
}

/// What the header's last row says: the room's topic.
struct TopicRow<'a> {
    text: &'a str,
    has_rules: bool,
}

/// The header block above a room's messages: the voice row (when the room has a
/// voice channel), a divider, then the topic row. Each row pairs live state on
/// the left with the keys or commands that act on it flushed to the right edge,
/// so the eye finds status in one column and actions in another.
struct RoomHeader<'a> {
    /// The room's registered stream, drawn as the first header row: title,
    /// watcher count, and the watch-URL nudge (a terminal-only person in
    /// the room is otherwise missing the show).
    stream: Option<&'a crate::app::stream::registry::LiveStreamView>,
    /// Told the room whose live stream row is drawn this frame: a stream
    /// starts playing by itself only where its room is on screen.
    drawn: Option<&'a std::cell::Cell<Option<Uuid>>>,
    /// The stream playing inline, this room's or one that followed the
    /// user here: the picture's rows go under the header block, above the
    /// messages.
    video: Option<crate::app::video::state::StreamSeat<'a>>,
    /// Whether this frame needs the messages' rows: something is drawn
    /// over them (an overlay, an image, the composer's suggestions) or a
    /// message is selected. A stream that has the whole pane (F4's `full`)
    /// shares it for as long as that lasts.
    messages_in_use: bool,
    /// What F4 and F5 do, for the stream's hints.
    keys: crate::app::video::state::StreamKeys,
    voice: Option<crate::app::voice::ui::VoiceRoomView<'a>>,
    row: Option<TopicRow<'a>>,
}

impl RoomHeader<'_> {
    /// Rows this header wants: one per present row (stream, voice, topic),
    /// a divider between each adjacent pair, and the closing rule that
    /// separates the whole block from the messages.
    fn height(&self) -> u16 {
        let rows = u16::from(self.stream.is_some())
            + u16::from(self.voice.is_some())
            + u16::from(self.row.is_some());
        if rows == 0 {
            return 0;
        }
        rows + (rows - 1) + 1
    }
}

/// The stream row of the header: `● LIVE title · 3 watching` on the left,
/// and flushed right what to do about it: the two keys for a session that
/// can play the stream in its terminal, then the watch URL. While one
/// plays here the keys read as the state they hold, `F4 picture: mid` and
/// `F5 sound: stream`: `picture` is this room's stream seated in this
/// pane (F4 walks small, mid, full, off), and the sound shows when the
/// paired CLI can switch it. A CLI that cannot gets `/watch to stop` in
/// F5's place, since the two keys together are what stop a stream. With
/// nothing playing they read `F4 watch · F5 listen`; a pending stream has
/// nothing to play. A row too tight for both keeps F4's part (the
/// command's, for a playing CLI with no F5). When the keys and the URL do not both
/// fit, such a session keeps the keys and loses the URL: the stream is
/// already in front of it.
///
/// The link is the point of the row, so it is measured first and everything
/// else is fitted around it: the title clips to what is left, and the watcher
/// count drops when even that is not enough. A budget guessed ahead of the
/// hint would let the rest of the row push the URL off entirely, since
/// `row_with_hint` drops a hint it cannot fit rather than wrapping it, and
/// here the hint *is* the URL. A live stream's `watch: https://…/live/<id>`
/// runs 51 cells, so at ordinary chat-pane widths something has to give for
/// the link to show at all.
fn stream_header_line(
    stream: &crate::app::stream::registry::LiveStreamView,
    keys: crate::app::video::state::StreamKeys,
    picture: Option<crate::app::video::state::StreamPicture>,
    width: usize,
) -> Line<'static> {
    use crate::app::video::state::{StreamKeys, sound_label};
    let status = if stream.live {
        Span::styled(
            "● LIVE ",
            Style::default()
                .fg(theme::ERROR())
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled("○ starting… ", Style::default().fg(theme::TEXT_DIM()))
    };
    let status_width = status.width();
    let switch = match (keys, stream.live) {
        (StreamKeys::Playing(sound), true) => {
            let last = match sound {
                Some(sound) => format!("F5 {}", sound_label(sound)),
                None => "/watch to stop".to_string(),
            };
            let (both, tight) = match (picture.map(picture_key), sound) {
                (Some(picture), Some(_)) => (format!("{picture} · {last}"), picture),
                (Some(picture), None) => (format!("{picture} · {last}"), last),
                (None, _) => (last.clone(), last),
            };
            Some(
                match status_width + text_layout::width(&both) + 2 <= width {
                    true => both,
                    false => tight,
                },
            )
        }
        (StreamKeys::Stopped, true) => {
            let both = "F4 watch · F5 listen";
            Some(
                match status_width + text_layout::width(both) + 2 <= width {
                    true => both,
                    false => "F4 watch",
                }
                .to_string(),
            )
        }
        (StreamKeys::Unavailable, _) | (StreamKeys::Playing(_) | StreamKeys::Stopped, false) => {
            None
        }
    }
    .map(|text| Span::styled(text, Style::default().fg(theme::TEXT_DIM())));
    let link = if stream.watch_url.is_empty() {
        Vec::new()
    } else {
        vec![
            Span::styled(
                format!("watch: {}", stream.watch_url),
                Style::default().fg(theme::TEXT_FAINT()),
            ),
            // Load-bearing trailing space: terminal link detection (kitty and
            // friends) runs over the cell grid, so a URL flush against the
            // right edge swallows whatever sits in the next cell: the pane
            // border `│`, or the `────` rule on the row below when the
            // terminal treats a full row as wrapped. Clicking the link then
            // opens a 404. One space ends the token where the URL ends.
            Span::raw(" "),
        ]
    };

    let watching = stream.live.then(|| {
        Span::styled(
            format!(" · {} watching", stream.watching),
            Style::default().fg(theme::TEXT_DIM()),
        )
    });

    let width_of = |spans: &[Span<'static>]| spans.iter().map(Span::width).sum::<usize>();
    let hint = match (switch, link.is_empty()) {
        (None, _) => link,
        (Some(switch), true) => vec![switch],
        (Some(switch), false) => {
            let mut both = vec![
                switch.clone(),
                Span::styled(" · ", Style::default().fg(theme::TEXT_FAINT())),
            ];
            both.extend(link);
            match status_width + width_of(&both) + 2 <= width {
                true => both,
                false => vec![switch],
            }
        }
    };
    // What the rest of the row may not eat into: the hint (its own trailing
    // cell included) plus the two cells `row_with_hint` keeps between the two
    // sides. Nothing to reserve when there is no hint to flush right.
    let hint_width = width_of(&hint);
    let reserved = if hint_width == 0 { 0 } else { hint_width + 2 };
    let watching = watching.filter(|count| status_width + count.width() + reserved <= width);
    let title_budget =
        width.saturating_sub(status_width + watching.as_ref().map_or(0, Span::width) + reserved);

    let mut left = vec![status];
    let title = stream.title.trim();
    if !title.is_empty() && title_budget > 0 {
        left.push(Span::styled(
            text_layout::ellipsize(title, title_budget),
            Style::default().fg(theme::TEXT()),
        ));
    }
    left.extend(watching);

    row_with_hint(left, hint, width)
}

/// Draw the header and return the area left for messages. A room with neither
/// voice nor a topic (most of them) is left untouched, and the header yields
/// entirely rather than squeeze the message area below one row.
fn draw_room_header(frame: &mut Frame, area: Rect, header: RoomHeader<'_>) -> Rect {
    use crate::app::video::state::StreamPlace;
    let rule_width = area.width.max(1) as usize;
    let rule = || {
        Line::from(Span::styled(
            "\u{2500}".repeat(rule_width),
            Style::default().fg(theme::BORDER_DIM()),
        ))
    };
    let height = header.height();
    if height == 0 || area.height <= height {
        // No header rows (or no room for them): the stream still gets its
        // seat, straight under the pane's top.
        return match header.video {
            Some(seat) => draw_inline_stream(
                frame,
                area,
                seat,
                header.keys,
                header.messages_in_use,
                rule(),
            ),
            None => area,
        };
    }
    // Text rows keep the messages' side padding: they skip the pad cell
    // every message row opens with (the selection bar's column) and leave
    // the same one cell clear on the right. The rules run edge to edge.
    let width = rule_width.saturating_sub(2).max(1);
    let padded = |line: Line<'static>| {
        let mut spans = vec![Span::raw(" ")];
        spans.extend(line.spans);
        Line::from(spans)
    };

    let mut lines: Vec<Line> = Vec::new();
    if let Some(stream) = header.stream {
        if let (Some(drawn), true) = (header.drawn, stream.live) {
            drawn.set(Some(stream.room_id));
        }
        // The picture's size reads on this row only for this room's own
        // stream; one that followed the user here has its line under it.
        let picture = header.video.and_then(|seat| match seat.place() {
            StreamPlace::OwnRoom => Some(seat.picture()),
            StreamPlace::Elsewhere => None,
        });
        lines.push(padded(stream_header_line(
            stream,
            header.keys,
            picture,
            width,
        )));
    }
    if header.stream.is_some() && (header.voice.is_some() || header.row.is_some()) {
        lines.push(rule());
    }
    if let Some(voice) = &header.voice {
        lines.push(padded(crate::app::voice::ui::voice_strip_line(
            voice, width,
        )));
    }
    if header.voice.is_some() && header.row.is_some() {
        lines.push(rule());
    }
    if let Some(TopicRow { text, has_rules }) = header.row {
        let hint = if has_rules {
            vec![Span::styled(
                "/rules",
                Style::default().fg(theme::TEXT_FAINT()),
            )]
        } else {
            Vec::new()
        };
        // The topic is clipped to whatever the hint leaves, so a long
        // topic never pushes `/rules` off the row.
        let room_for_topic = width.saturating_sub(if has_rules { 8 } else { 0 });
        lines.push(padded(row_with_hint(
            vec![Span::styled(
                text_layout::ellipsize(text, room_for_topic),
                Style::default().fg(theme::TEXT_DIM()),
            )],
            hint,
            width,
        )));
    }
    // Closes the block off from the conversation below it.
    lines.push(rule());

    frame.render_widget(Paragraph::new(lines), Rect { height, ..area });
    let below = Rect {
        y: area.y + height,
        height: area.height.saturating_sub(height),
        ..area
    };
    match header.video {
        Some(seat) => draw_inline_stream(
            frame,
            below,
            seat,
            header.keys,
            header.messages_in_use,
            rule(),
        ),
        None => below,
    }
}

/// The fewest rows a stream's picture is worth drawing in.
const INLINE_STREAM_MIN_ROWS: u16 = 6;
/// The fewest message rows the picture leaves under it.
const INLINE_STREAM_MIN_CHAT_ROWS: u16 = 6;
/// The rows of a small picture (F4), where the pane has them: about twice
/// the height of the YouTube helper's window.
const INLINE_STREAM_SMALL_ROWS: u16 = 10;

/// Rows for a stream's picture in a pane of `width` by `height` cells: a
/// 16:9 picture as wide as the pane (a cell is about twice as tall as it
/// is wide, so that is `width * 9 / 32` rows), held to three fifths of the
/// pane and to what leaves the chat its floor. Zero when no picture worth
/// drawing fits.
fn inline_stream_rows(width: u16, height: u16) -> u16 {
    let wanted = (u32::from(width) * 9 / 32) as u16;
    let rows = wanted
        .min((u32::from(height) * 3 / 5) as u16)
        .min(height.saturating_sub(INLINE_STREAM_MIN_CHAT_ROWS + 1));
    match rows >= INLINE_STREAM_MIN_ROWS {
        true => rows,
        false => 0,
    }
}

/// Rows for a picture at F4's `picture` in `area`, `under` of whose rows
/// the line under the picture keeps. `mid` is `inline_stream_rows`, and
/// `small` never more than that. `full` is every row left, so it fits
/// where a shared pane has no room for a picture (under
/// `INLINE_STREAM_MIN_ROWS` neither does); it falls back to `mid` in a
/// frame that needs the messages' rows (`messages_in_use`).
fn stream_picture_rows(
    picture: crate::app::video::state::StreamPicture,
    area: Rect,
    under: u16,
    messages_in_use: bool,
) -> u16 {
    use crate::app::video::state::StreamPicture;
    let mid = inline_stream_rows(area.width, area.height);
    let full = area.height.saturating_sub(under);
    match (picture, messages_in_use) {
        (StreamPicture::Off, _) => 0,
        (StreamPicture::Small, _) => mid.min(INLINE_STREAM_SMALL_ROWS),
        (StreamPicture::Full, false) if full >= INLINE_STREAM_MIN_ROWS => full,
        (StreamPicture::Mid | StreamPicture::Full, _) => mid,
    }
}

/// `F4 picture: mid`, the state F4 holds for a stream seated in a pane.
fn picture_key(picture: crate::app::video::state::StreamPicture) -> String {
    format!("F4 picture: {}", picture.label())
}

/// The line under a stream that followed the user into another room,
/// where no header row speaks for it: a rule carrying whose stream it is
/// and the state of the two keys, `── ● @neb live · F4 picture: small · F5
/// sound: stream ──`. F5's part shows when the paired CLI can switch the
/// sound, and is the first to go in a narrow pane, then F4's; a pane too
/// narrow for the name gets a plain rule.
fn followed_stream_line(
    seat: crate::app::video::state::StreamSeat<'_>,
    keys: crate::app::video::state::StreamKeys,
    width: usize,
) -> Line<'static> {
    use crate::app::video::state::{StreamKeys, sound_label};
    const LEAD: &str = "\u{2500}\u{2500} ";
    const MARK: &str = "● ";
    let name = format!("@{} live", seat.streamer());
    let with_picture = format!("{name} · {}", picture_key(seat.picture()));
    let with_sound = match keys {
        StreamKeys::Playing(Some(sound)) => {
            Some(format!("{with_picture} · F5 {}", sound_label(sound)))
        }
        StreamKeys::Playing(None) | StreamKeys::Stopped | StreamKeys::Unavailable => None,
    };
    // The lead, the mark, the text, and one cell before the rule resumes.
    let taken =
        |text: &str| LEAD.chars().count() + MARK.chars().count() + text_layout::width(text) + 1;
    let text = with_sound
        .into_iter()
        .chain([with_picture, name])
        .find(|text| taken(text) <= width);
    let rule = Style::default().fg(theme::BORDER_DIM());
    match text {
        Some(text) => {
            let rest = width - taken(&text);
            Line::from(vec![
                Span::styled(LEAD, rule),
                Span::styled(MARK, Style::default().fg(theme::ERROR())),
                Span::styled(text, Style::default().fg(theme::TEXT_DIM())),
                Span::styled(format!(" {}", "\u{2500}".repeat(rest)), rule),
            ])
        }
        None => Line::from(Span::styled("\u{2500}".repeat(width), rule)),
    }
}

/// The stream playing inline: its black rectangle at the top of `area`
/// (the paired CLI draws the picture there), one row under it, and the
/// rest handed back for the messages. The picture is as tall as F4 has it
/// (`stream_picture_rows`), none at all when off. In the
/// stream's own room the row under it is a plain `rule`, there only while
/// both a picture and messages are; in any other it is the stream's own
/// line (`followed_stream_line`), which stays even with the picture off,
/// since nothing else in that room says a stream is playing or how to
/// bring it back; it yields only a pane's single row, with no picture
/// over it, to the messages. The seat hears where the rectangle landed, an empty one
/// included, since being seated at all is what keeps the watch alive.
fn draw_inline_stream(
    frame: &mut Frame,
    area: Rect,
    seat: crate::app::video::state::StreamSeat<'_>,
    keys: crate::app::video::state::StreamKeys,
    messages_in_use: bool,
    rule: Line<'static>,
) -> Rect {
    use crate::app::video::state::StreamPlace;
    let line_rows = match seat.place() {
        StreamPlace::OwnRoom => 0,
        StreamPlace::Elsewhere => area.height.min(1),
    };
    let rows = stream_picture_rows(seat.picture(), area, line_rows, messages_in_use);
    let picture = Rect {
        height: rows,
        ..area
    };
    seat.drawn_at(picture);
    if rows > 0 {
        frame.render_widget(
            Block::default().style(Style::default().bg(ratatui::style::Color::Black)),
            picture,
        );
        if let Some(caption) = seat.caption() {
            frame.render_widget(
                Paragraph::new(caption).centered().style(
                    Style::default()
                        .fg(theme::TEXT_DIM())
                        .bg(ratatui::style::Color::Black),
                ),
                Rect {
                    y: picture.y + rows / 2,
                    height: 1,
                    ..picture
                },
            );
        }
    }
    let under = match (seat.place(), rows, area.height) {
        (StreamPlace::OwnRoom, 0, _) => None,
        (StreamPlace::OwnRoom, _, _) => Some(rule),
        // With no picture and a single row, the row is the messages'.
        (StreamPlace::Elsewhere, 0, 0 | 1) => None,
        (StreamPlace::Elsewhere, _, _) => {
            Some(followed_stream_line(seat, keys, area.width as usize))
        }
    };
    // The row under the picture and the messages, when there are rows left.
    match (under, area.height - rows) {
        (None, left) | (Some(_), left @ 0) => Rect {
            y: area.y + rows,
            height: left,
            ..area
        },
        (Some(line), left) => {
            frame.render_widget(
                Paragraph::new(line),
                Rect {
                    y: area.y + rows,
                    height: 1,
                    ..area
                },
            );
            Rect {
                y: area.y + rows + 1,
                height: left - 1,
                ..area
            }
        }
    }
}

/// The room's topic, when it has a non-blank one.
fn room_topic(room: &ChatRoom) -> Option<&str> {
    room.topic
        .as_deref()
        .map(str::trim)
        .filter(|topic| !topic.is_empty())
}

/// Whether the room has rules worth pointing at with `/rules`.
fn room_has_rules(room: &ChatRoom) -> bool {
    room.rules
        .as_deref()
        .map(str::trim)
        .is_some_and(|rules| !rules.is_empty())
}

/// Center pane for the merged Home/Chat shell. The room rail is rendered by
/// the outer shell, so this draws only the selected room/feed content plus the
/// relevant composer or hint row.
pub fn draw_chat_center(
    frame: &mut Frame,
    area: Rect,
    view: ChatRenderInput<'_>,
    terminal_images: &mut TerminalImageFrame,
) {
    if view.chat_rooms.is_empty() {
        let empty = Paragraph::new("No chat rooms yet.")
            .style(Style::default().fg(theme::TEXT_DIM()))
            .centered();
        frame.render_widget(empty, area);
        return;
    }

    let selection_mode = chat_selection_mode(&view, area);
    let (messages_area, ticker_area, _, composer_area) =
        split_chat_ticker_and_composer(area, 0, selection_mode.composer_height());
    draw_activity_ticker(frame, ticker_area, view.activity_ticker);

    draw_selected_content(frame, messages_area, composer_area, view, terminal_images);
}

fn draw_selected_content(
    frame: &mut Frame,
    messages_area: Rect,
    composer_area: Rect,
    view: ChatRenderInput<'_>,
    terminal_images: &mut TerminalImageFrame,
) {
    let selected_room_id = view.selected_room_id;
    let current_user_id = view.current_user_id;
    let feeds_selected = view.feeds_selected;
    let news_selected = view.news_selected;

    if feeds_selected {
        super::feeds::ui::draw_feed_list(frame, messages_area, &view.feeds_view);
    } else if cyberspace_pane_selected(&view) {
        if let Some(cyberspace) = view.cyberspace {
            super::cyberspace::ui::draw_pane(frame, messages_area, cyberspace);
        }
    } else if view.notifications_selected {
        super::notifications::ui::draw_notification_list(
            frame,
            messages_area,
            &view.notifications_view,
        );
    } else if view.discover_selected {
        super::discover::ui::draw_discover_list(frame, messages_area, &view.discover_view);
    } else if view.showcase_selected {
        super::showcase::ui::draw_showcase_list(frame, messages_area, &view.showcase_view);
    } else if view.work_selected {
        super::work::ui::draw_work_list(frame, messages_area, &view.work_view);
    } else if news_selected {
        super::news::ui::draw_article_list(frame, messages_area, &view.news_view);
    } else {
        let selected_room = selected_room_id
            .and_then(|id| view.chat_rooms.iter().find(|(room, _)| room.id == id))
            // Stream rooms are `kind='game'` (not chat-list rooms) but are
            // openable from the rail's stream section, and a favorited game
            // room from Favorites, so they render here.
            .filter(|(room, _)| {
                is_rail_room(room, view.favorite_room_ids)
                    || view
                        .live_streams
                        .iter()
                        .any(|stream| stream.room_id == room.id)
            })
            .or_else(|| {
                view.chat_rooms
                    .iter()
                    .find(|(room, _)| is_chat_list_room(room))
            });

        // Voice state and the room's topic share one header block above the
        // messages; a text-only room without a topic renders unchanged.
        let messages_area = if let Some((room, _)) = selected_room {
            let room_stream = view
                .live_streams
                .iter()
                .find(|stream| stream.room_id == room.id);
            let voice = view.voice_channels_by_room_id.get(&room.id).map(|channel| {
                crate::app::voice::ui::VoiceRoomView {
                    snapshot: view.voice_snapshot,
                    room_id: channel.id,
                    current_user_id,
                    paired_cli_supports_voice: view.voice_paired_cli_supports_voice,
                    on_air: room_stream.map(stream_on_air_view),
                }
            });
            draw_room_header(
                frame,
                messages_area,
                RoomHeader {
                    stream: view
                        .live_streams
                        .iter()
                        .find(|stream| stream.room_id == room.id),
                    drawn: view.stream_room_drawn,
                    video: view.stream_video.and_then(|slot| slot.in_room(room.id)),
                    messages_in_use: view.overlay.is_some()
                        || view.image_modal.is_some()
                        || view.mention_active
                        || view.selected_message_id.is_some(),
                    keys: view.stream_keys,
                    voice,
                    row: room_topic(room).map(|text| TopicRow {
                        text,
                        has_rules: room_has_rules(room),
                    }),
                },
            )
        } else {
            messages_area
        };

        let mut chat_hits: Option<Vec<ChatRowHit>> = None;
        let (poll_area, message_render_area) =
            split_poll_and_messages(messages_area, view.active_poll);
        if let Some(poll) = view.active_poll
            && let Some(poll_area) = poll_area
        {
            draw_poll_strip(frame, poll_area, poll);
        }
        let message_lines: Vec<Line> = if let Some((room, messages)) = selected_room {
            let height = message_render_area.height.max(1) as usize;
            let width = message_render_area.width.max(1) as usize;

            ensure_chat_rows_cache(
                view.rows_cache,
                messages.iter().collect(),
                width,
                ChatRowsContext {
                    versions: ChatRowsVersions {
                        room_id: Some(room.id),
                        room_version: view.room_versions.get(&room.id).copied().unwrap_or(0),
                        chat_ctx_epoch: view.chat_ctx_epoch,
                        app_ctx_epoch: view.app_ctx_epoch,
                    },
                    current_user_id,
                    live_user_ids: view.live_user_ids,
                    show_flag_fallback: view.show_flag_fallback,
                    usernames: view.usernames,
                    countries: view.countries,
                    friend_user_ids: view.friend_user_ids,
                    bonsai_glyphs: view.bonsai_glyphs,
                    ladder_marks: view.ladder_marks,
                    chat_badges: view.chat_badges,
                    profile_award_badges: view.profile_award_badges,
                    message_reactions: view.message_reactions,
                    message_gilds: view.message_gilds,
                    message_bug_issues: view.message_bug_issues,
                    inline_images: view.inline_images,
                    news_cards: view.news_cards,
                    news_pictures: view.news_pictures,
                    gallery_cards: view.gallery_cards,
                    spar_cards: view.spar_cards,
                    artboard_gated: view.artboard_gated,
                    dividers: ChatDividers {
                        afk_line: view.afk_lines.get(&room.id).copied(),
                        left_app: view.device_left_at,
                    },
                    drunk_levels: view.drunk_levels,
                    name_flair: view.name_flair,
                    away_user_ids: view.away_user_ids,
                    name_flicker: view.name_flicker,
                    translations: view.translations,
                    translation_hidden: view.translation_hidden,
                    spoilers_revealed: view.spoilers_revealed,
                    runner_looks: super::state::room_shows_portraits(room)
                        .then_some(view.runner_looks),
                },
            );
            let visible = visible_chat_rows(
                view.rows_cache,
                view.selected_message_id,
                view.highlighted_message_id,
                height,
                view.selection_scroll,
            );
            chat_hits = Some(visible.hits);

            if visible.lines.is_empty() {
                // The pad cell every message row opens with, so the
                // placeholder sits in the message text's column.
                vec![Line::from(vec![
                    Span::raw(" "),
                    Span::styled("No messages yet", Style::default().fg(theme::TEXT_DIM())),
                ])]
            } else {
                visible.lines
            }
        } else {
            vec![Line::from(Span::styled(
                "Select a room.",
                Style::default().fg(theme::TEXT_DIM()),
            ))]
        };

        let messages_paragraph = Paragraph::new(message_lines);
        frame.render_widget(messages_paragraph, message_render_area);
        if let (Some(slot), Some(hits)) = (view.chat_hit_slot, chat_hits)
            && view.overlay.is_none()
            && view.image_modal.is_none()
        {
            slot.set(Some(ChatHitLayout {
                content: message_render_area,
                rows: hits,
            }));
        }
        if let Some(overlay) = view.overlay {
            draw_overlay(frame, message_render_area, overlay);
        }
        if let Some(image_modal) = view.image_modal {
            draw_image_modal(frame, message_render_area, image_modal, terminal_images);
        }
    }

    if feeds_selected {
        if view.feeds_processing {
            let hint_block = Block::default()
                .title(" Processing URL... ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::AMBER()));
            let hint_text = Paragraph::new(Line::from(Span::styled(
                " Sharing RSS entry to news · Esc cancel",
                Style::default().fg(theme::TEXT_DIM()),
            )))
            .block(hint_block);
            frame.render_widget(hint_text, composer_area);
        } else {
            let rss_title = format!(" RSS · a share pays {NEWS_SHARE_REWARD_CHIPS} chips ");
            let hint_block = Block::default()
                .title(rss_title.as_str())
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::BORDER()));
            let hint_text = Paragraph::new(Line::from(Span::styled(
                " j/k navigate · s share · Enter copy link · d dismiss · r refresh",
                Style::default().fg(theme::TEXT_DIM()),
            )))
            .block(hint_block);
            frame.render_widget(hint_text, composer_area);
        }
    } else if cyberspace_pane_selected(&view) {
        let title = match view.cyberspace.and_then(|state| state.open_room_name()) {
            Some(name) => format!(" {name} "),
            None => " Cyberspace ".to_string(),
        };
        // A room being read borders like any unfocused composer; focusing it
        // lights the border, the same signal the main chat composer gives.
        let room_composing = view
            .cyberspace
            .is_some_and(super::cyberspace::state::State::room_composing);
        let border = match room_composing {
            true => theme::BORDER_ACTIVE(),
            false => theme::BORDER(),
        };
        let hint_block = Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(border));
        // Writing in a chat room uses this box rather than opening a second
        // one inside the pane: it is the composer slot every other room types
        // into, so the room reads like a room.
        match view.cyberspace.and_then(|state| state.room_composer()) {
            Some(composer) => {
                // Inset by a column so the text (and the cursor sitting on its
                // first character) is padded off the border, same as the main
                // chat composer's text area.
                let inner = horizontal_inset(hint_block.inner(composer_area), 1);
                frame.render_widget(hint_block, composer_area);
                // Reading a room draws its keys where the input goes, the way
                // the main chat composer does until `i` focuses it. A focused
                // empty composer draws its own hint so the cursor lands on the
                // first character (a `TextArea` placeholder renders after the
                // cursor cell).
                match (room_composing, composer.is_empty()) {
                    (false, _) => frame.render_widget(
                        Paragraph::new(Line::from(Span::styled(
                            " i write · j/k scroll · g newest · Esc leave",
                            Style::default().fg(theme::TEXT_DIM()),
                        ))),
                        inner,
                    ),
                    (true, true) => frame.render_widget(
                        Paragraph::new(crate::app::common::composer::placeholder_with_cursor(
                            "Type a message · Enter send · ↑↓ scroll · Esc back",
                        )),
                        inner,
                    ),
                    (true, false) => frame.render_widget(composer, inner),
                }
            }
            None => {
                let hint = view
                    .cyberspace
                    .map(super::cyberspace::ui::footer_hint)
                    .unwrap_or_default();
                let hint_text = Paragraph::new(Line::from(Span::styled(
                    hint,
                    Style::default().fg(theme::TEXT_DIM()),
                )))
                .block(hint_block);
                frame.render_widget(hint_text, composer_area);
            }
        }
    } else if view.notifications_selected {
        let hint_block = Block::default()
            .title(" Mentions ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme::BORDER()));
        let hint_text = Paragraph::new(Line::from(Span::styled(
            " j/k navigate · Enter preview message",
            Style::default().fg(theme::TEXT_DIM()),
        )))
        .block(hint_block);
        frame.render_widget(hint_text, composer_area);
    } else if view.showcase_selected || view.work_selected {
        let hint_block = Block::default()
            .title(if view.work_selected {
                " Work "
            } else {
                " Projects "
            })
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme::BORDER()));
        let hint_text = Paragraph::new(Line::from(Span::styled(
            " j/k navigate · Enter copy link · i edit yours on People (5) · e edit · d delete",
            Style::default().fg(theme::TEXT_DIM()),
        )))
        .block(hint_block);
        frame.render_widget(hint_text, composer_area);
    } else if view.discover_selected {
        if view.discover_view.filtering {
            let filter_block = Block::default()
                .title(" Filter rooms ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::BORDER_ACTIVE()));
            let filter_text = Paragraph::new(Line::from(vec![
                Span::styled(
                    format!(" {}", view.discover_view.query),
                    Style::default().fg(theme::TEXT_BRIGHT()),
                ),
                Span::styled("_", Style::default().fg(theme::TEXT_DIM())),
                Span::styled(
                    "   Enter join · Esc clear",
                    Style::default().fg(theme::TEXT_DIM()),
                ),
            ]))
            .block(filter_block);
            frame.render_widget(filter_text, composer_area);
        } else {
            // The title says how the list is ordered now; the footer's `s`
            // names the order it switches to, so the key reads as an action.
            let sort = view.discover_view.sort;
            let hint_block = Block::default()
                .title(format!(" Discover · by {} ", sort.label()))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::BORDER()));
            let hint_text = Paragraph::new(Line::from(vec![
                Span::styled(
                    " j/k navigate · Enter join room · / filter · s sort by ",
                    Style::default().fg(theme::TEXT_DIM()),
                ),
                Span::styled(sort.next().label(), Style::default().fg(theme::AMBER())),
            ]))
            .block(hint_block);
            frame.render_widget(hint_text, composer_area);
        }
    } else if news_selected {
        if view.news_processing || view.news_composing {
            let (title, border_style) = if view.news_processing {
                (
                    " Processing URL... ".to_string(),
                    Style::default().fg(theme::AMBER()),
                )
            } else {
                (
                    format!(
                        " Paste URL · Enter submit, Esc cancel · +{NEWS_SHARE_REWARD_CHIPS} chips "
                    ),
                    Style::default().fg(theme::BORDER_ACTIVE()),
                )
            };
            let news_block = Block::default()
                .title(title.as_str())
                .borders(Borders::ALL)
                .border_style(border_style);
            let news_inner = news_block.inner(composer_area);
            frame.render_widget(news_block, composer_area);
            let text_area = horizontal_inset(news_inner, 1);
            frame.render_widget(view.news_composer, text_area);
        } else {
            let share_title = format!(" Share URL · +{NEWS_SHARE_REWARD_CHIPS} chips ");
            let hint_block = Block::default()
                .title(share_title.as_str())
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::BORDER()));
            let hint_text = Paragraph::new(Line::from(Span::styled(
                " j/k navigate · Enter read · s save for later · c copy link · r reply in #lounge · i paste URL · / filter mine",
                Style::default().fg(theme::TEXT_DIM()),
            )))
            .block(hint_block);
            frame.render_widget(hint_text, composer_area);
        }
    } else {
        draw_composer_block(
            frame,
            composer_area,
            &ComposerBlockView {
                composer: view.composer,
                composing: view.composing,
                selected_message: view.selected_message_id.is_some(),
                selected_image_message: view.selected_image_message,
                reaction_picker_active: view.reaction_picker_active,
                reply_author: view.reply_author,
                is_editing: view.is_editing,
                mention_active: view.mention_active,
                mention_matches: view.mention_matches,
                mention_selected: view.mention_selected,
                keep_composer_focused: view.keep_composer_focused,
                inert: ComposerInert::No,
                idle_hint: ComposerIdleHint::Room,
            },
        );
        record_composer_mouse_target(
            view.composer,
            composer_area,
            view.composer_rect_slot,
            view.composer_viewport_top_slot,
        );
    }
}

/// Home's activity tile: the #lounge activity feed as a list, newest on
/// top, one event a row with its age flush right, a friend's line in the
/// friend color. The same queue the one-row ticker packs.
pub(crate) fn draw_activity_tile(
    frame: &mut Frame,
    area: Rect,
    entries: &[super::state::ActivityTickerEntry],
    friends: &[super::state::ActiveFriend],
) {
    if entries.is_empty() {
        draw_centered_note(
            frame,
            area,
            &["nothing yet today", "wins and joins land here"],
        );
        return;
    }
    let width = area.width as usize;
    let lines: Vec<Line<'static>> = entries
        .iter()
        .take(area.height as usize)
        .map(|entry| {
            let about_a_friend = friends
                .iter()
                .any(|friend| names_actor(&entry.text, &friend.username));
            let style = if about_a_friend {
                Style::default().fg(theme::SUCCESS())
            } else {
                Style::default().fg(theme::TEXT_DIM())
            };
            stamped_row(
                vec![Span::styled(entry.text.clone(), style)],
                format_relative_time_short(entry.at),
                width,
            )
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

/// Whether a feed line is about `username`: feed lines open with the name.
fn names_actor(text: &str, username: &str) -> bool {
    text.strip_prefix(username)
        .is_some_and(|rest| rest.starts_with(' '))
}

/// Home's friends tile: connected friends, here before away, then the
/// most recent login: the name, the away glyph when away, their audio
/// source, and how long they have been on.
pub(crate) fn draw_friends_tile(
    frame: &mut Frame,
    area: Rect,
    friends: &[super::state::ActiveFriend],
) {
    if friends.is_empty() {
        draw_centered_note(frame, area, &["no friends online"]);
        return;
    }
    let width = area.width as usize;
    let now = Instant::now();
    let dim = Style::default().fg(theme::TEXT_DIM());
    let lines: Vec<Line<'static>> = friends
        .iter()
        .take(area.height as usize)
        .map(|friend| {
            let mut spans = vec![
                Span::styled("● ", Style::default().fg(theme::SUCCESS())),
                Span::styled(
                    friend.username.clone(),
                    Style::default().fg(theme::TEXT_BRIGHT()),
                ),
            ];
            if friend.away {
                spans.push(Span::raw(format!(
                    " {}",
                    crate::app::common::away::AWAY_GLYPH
                )));
            }
            spans.push(Span::styled(
                format!("  ♪ {}", audio_source_word(friend.audio_source)),
                dim,
            ));
            stamped_row(
                spans,
                compact_elapsed(now.saturating_duration_since(friend.online_since)),
                width,
            )
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

/// The friend `draw_friends_tile` put on row `y` of `area`: one a row from
/// the top, so a click on a name finds whose it is.
pub(crate) fn friends_tile_hit_test(
    area: Rect,
    friends: &[super::state::ActiveFriend],
    y: u16,
) -> Option<&super::state::ActiveFriend> {
    friends.get(usize::from(y - area.y))
}

fn audio_source_word(source: late_core::models::user::AudioSource) -> &'static str {
    match source {
        late_core::models::user::AudioSource::Youtube => "youtube",
        late_core::models::user::AudioSource::Radio => "radio",
    }
}

fn compact_elapsed(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    if secs < 60 {
        "now".to_string()
    } else if secs < 3_600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3_600)
    } else {
        format!("{}d", secs / 86_400)
    }
}

/// One list row: `spans` from the left, cut with an ellipsis where the
/// room runs out, and `stamp` flush right in faint.
fn stamped_row(spans: Vec<Span<'static>>, stamp: String, width: usize) -> Line<'static> {
    let stamp_width = text_layout::width(&stamp);
    let budget = width.saturating_sub(stamp_width + 1);
    let mut used = 0usize;
    let mut out: Vec<Span<'static>> = Vec::with_capacity(spans.len() + 2);
    for span in spans {
        let room = budget.saturating_sub(used);
        if room == 0 {
            break;
        }
        let text = text_layout::ellipsize(&span.content, room);
        used += text_layout::width(&text);
        out.push(Span::styled(text, span.style));
    }
    out.push(Span::raw(
        " ".repeat(width.saturating_sub(used + stamp_width)),
    ));
    out.push(Span::styled(
        stamp,
        Style::default().fg(theme::TEXT_FAINT()),
    ));
    Line::from(out)
}

// ── Tests ───────────────────────────────────────────────────

#[cfg(test)]
#[path = "ui_test.rs"]
mod ui_test;
