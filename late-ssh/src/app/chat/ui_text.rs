use crate::app::common::text_layout;

use std::borrow::Cow;

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};

use crate::app::artboard::gallery::card::ui::lounge_card_lines as piece_card_lines;
use crate::app::artboard::gallery::svc::GalleryPiece;
use crate::app::chat::action::parse_action_body;
use crate::app::chat::news::ui::lounge_card_lines;
use crate::app::chat::state::TranslationDisplay;
use crate::app::chat::svc::ReportKind;
use crate::app::common::username_effect::{NameStyle, char_color};
use crate::app::common::{
    markdown::{render_body_to_lines, wrap_plain_line},
    theme,
};
use crate::app::pet::spar::svc::SparCard;
use crate::app::pet::spar::ui::lounge_card_lines as spar_card_lines;
use late_core::models::{
    article::ArticleFeedItem,
    bug_issue::{BugIssueSummary, IssueStatus},
    chat_message::ChatMessage,
    chat_message_gild::{ChatMessageGildSummary, GildTier},
    chat_message_reaction::ChatMessageReactionSummary,
};

/// The flair painted over the bare username inside the author header: the
/// tavern drunk state as a trailing `(word)` label, a bought username effect
/// as per-character foreground color, and a rented title. `range` is the
/// username's byte range within the prefix string, so badges and flags stay
/// untouched; `title_range` is the `, <title>` that follows it, painted in
/// the dim label color because a title is text, not another name. `word`
/// pairs the printed drunk state with the dim hue that carries it (green
/// tipsy through red wasted). `runner` is the ` ▚7` level badge that opens
/// the badge stack on the wire, with the color of its level band. The
/// effect fg deliberately overrides the base author fg (own amber, friend
/// gold, default) while keeping its modifiers, so a bought effect always
/// wins the color of the name.
#[derive(Clone, Copy, Debug)]
pub(super) struct AuthorTint {
    pub range: (usize, usize),
    /// The ladder's marks glued to the name (the moon and the star), painted
    /// in the name's own color.
    pub marks_range: Option<(usize, usize)>,
    pub title_range: Option<(usize, usize)>,
    pub runner: Option<((usize, usize), Color)>,
    pub word: Option<(&'static str, Color)>,
    pub name_style: Option<NameStyle>,
}

/// The trailing ` (word)` span appended after the author header for a drinker
/// far enough gone to warrant a printed label. Italic and dimly hued by level
/// so it reads as an aside next to the name, not another badge.
fn drunk_word_span(word: &str, color: Color) -> Span<'static> {
    Span::styled(
        format!(" ({word})"),
        Style::default().fg(color).add_modifier(Modifier::ITALIC),
    )
}

/// The author header's prefix spans: one span when untinted (byte-identical
/// to the historical output), split when a drunk tint, a username effect, or
/// a rented title paints part of it. Falls back to the single span
/// on any out-of-bounds range.
///
/// A username effect emits one span per character so gradients and shimmer
/// interpolate across the name; the country-flag emoji inside the range
/// ignores fg color, which is fine — the readable characters carry the look.
fn push_author_prefix_spans(
    spans: &mut Vec<Span<'static>>,
    prefix: &str,
    author_style: Style,
    tint: Option<AuthorTint>,
) {
    let Some(tint) = tint else {
        spans.push(Span::styled(prefix.to_string(), author_style));
        return;
    };
    let (start, end) = tint.range;
    if start >= end
        || end > prefix.len()
        || !prefix.is_char_boundary(start)
        || !prefix.is_char_boundary(end)
    {
        spans.push(Span::styled(prefix.to_string(), author_style));
        return;
    }

    if start > 0 {
        spans.push(Span::styled(prefix[..start].to_string(), author_style));
    }
    let name = &prefix[start..end];
    match tint.name_style {
        Some(style) => {
            let len = text_layout::graphemes(name).count();
            spans.extend(text_layout::graphemes(name).enumerate().map(|(index, ch)| {
                Span::styled(
                    ch.to_string(),
                    author_style.fg(char_color(style, index, len)),
                )
            }));
        }
        None => spans.push(Span::styled(name.to_string(), author_style)),
    }

    // The rented title and the runner badge trail the name directly, in
    // that order, each painted in its own color so none takes
    // the name's effect. A range that does not sit exactly where the
    // builder put it is left to the tail rather than trusted.
    let mut cursor = end;
    if let Some((from, to)) = tint.marks_range
        && from == cursor
        && to > from
        && to <= prefix.len()
        && prefix.is_char_boundary(to)
    {
        spans.push(Span::styled(prefix[from..to].to_string(), author_style));
        cursor = to;
    }
    let (runner_range, runner_style) = match tint.runner {
        Some((range, color)) => (Some(range), Style::default().fg(color)),
        None => (None, Style::default()),
    };
    for (range, style) in [
        (tint.title_range, Style::default().fg(theme::TEXT_DIM())),
        (runner_range, runner_style),
    ] {
        let Some((from, to)) = range else { continue };
        if from != cursor || to <= from || to > prefix.len() || !prefix.is_char_boundary(to) {
            continue;
        }
        spans.push(Span::styled(prefix[from..to].to_string(), style));
        cursor = to;
    }

    if cursor < prefix.len() {
        spans.push(Span::styled(prefix[cursor..].to_string(), author_style));
    }
}

/// The one-cell gutter at the left of every line a message renders: the
/// header, the body, inline images, the translation block, and the footer.
/// A closed enum rather than two flags so the two claims on that cell are
/// ranked in one place. A mention bar names something the reader has to act
/// on; a gild bar is a permanent decoration whose tier the footer chip also
/// spells. So a message that is both keeps the mention bar and loses nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Gutter {
    Plain,
    Mention,
    Gild(GildTier),
}

impl Gutter {
    pub(super) fn of(mentions_us: bool, gild: Option<ChatMessageGildSummary>) -> Self {
        match (mentions_us, gild) {
            (true, _) => Self::Mention,
            (false, Some(gild)) => Self::Gild(gild.top_tier),
            (false, None) => Self::Plain,
        }
    }

    const fn glyph(self) -> &'static str {
        match self {
            Self::Plain => " ",
            Self::Mention => "│",
            Self::Gild(_) => "┃",
        }
    }

    fn span(self) -> Span<'static> {
        let style = match self {
            Self::Plain => Style::default(),
            Self::Mention => Style::default().fg(theme::MENTION()),
            Self::Gild(tier) => Style::default().fg(gild_color(tier)),
        };
        Span::styled(self.glyph(), style)
    }

    /// Whether a rendered row's first cell is a gutter this module drew, so
    /// the selection marker may take it. Selection always paints on top of
    /// any bar; the row's remaining spans still carry the bar's treatment.
    pub(super) fn is_glyph(content: &str) -> bool {
        content == Self::Plain.glyph()
            || content == Self::Mention.glyph()
            || content == Self::Gild(GildTier::Bronze).glyph()
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn wrap_message_to_lines(
    body: &str,
    stamp: &str,
    prefix: &str,
    width: usize,
    author_style: Style,
    author_tint: Option<AuthorTint>,
    body_style: Style,
    gutter: Gutter,
    continuation: bool,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let pad = gutter.span();

    if !continuation {
        let mut spans = vec![pad.clone()];
        push_author_prefix_spans(&mut spans, prefix, author_style, author_tint);
        if let Some((word, color)) = author_tint.and_then(|tint| tint.word) {
            spans.push(drunk_word_span(word, color));
        }
        spans.push(Span::styled(
            format!(" {stamp}"),
            Style::default().fg(theme::TEXT_FAINT()),
        ));
        lines.push(Line::from(spans));
    }

    if body.is_empty() {
        return lines;
    }

    lines.extend(render_body_to_lines(body, width, pad, body_style));

    lines
}

/// The #lounge card a message draws as, in place of its line.
#[derive(Clone, Copy)]
pub(super) enum LoungeCard<'a> {
    /// A News share, drawn from its story. `picture`: its video's
    /// thumbnail, once this session has painted it. `now_utc`: the card
    /// folds once it is old news.
    News {
        item: &'a ArticleFeedItem,
        picture: Option<&'a [Line<'static>]>,
        now_utc: chrono::DateTime<chrono::Utc>,
    },
    /// A hung Artboard piece, drawn from the piece. `gated`: the viewer
    /// still has the Artboard content disclaimer on, so the card names the
    /// piece without showing it.
    Piece {
        piece: &'a GalleryPiece,
        gated: bool,
    },
    /// A cozy pet spar card, drawn live beat-by-beat then settled.
    Spar {
        card: &'a SparCard,
        now_utc: chrono::DateTime<chrono::Utc>,
    },
}

#[allow(clippy::too_many_arguments)]
pub(super) fn wrap_chat_entry_to_lines(
    body: &str,
    stamp: &str,
    prefix: &str,
    width: usize,
    author_style: Style,
    author_tint: Option<AuthorTint>,
    body_style: Style,
    mentions_us: bool,
    continuation: bool,
    system_text: Option<&str>,
    inline_image_lines: Option<&[Line<'static>]>,
    card: Option<LoungeCard<'_>>,
    reactions: &[ChatMessageReactionSummary],
    gild: Option<ChatMessageGildSummary>,
    translation: Option<&TranslationDisplay>,
    bug_issue: Option<&BugIssueSummary>,
) -> WrappedChatEntry {
    let gutter = Gutter::of(mentions_us, gild);
    let pad = gutter.span();
    // A #lounge card is drawn from its story or its piece in place of its
    // line (`📰 Title url`), so the line itself shows nothing under the
    // header, gets no link preview, and is never translated.
    let body = match card {
        Some(LoungeCard::News { .. } | LoungeCard::Piece { .. } | LoungeCard::Spar { .. }) => "",
        None => body,
    };
    let report_payload = system_text
        .is_none()
        .then(|| parse_report_payload(body))
        .flatten();
    let action_payload = (system_text.is_none() && report_payload.is_none())
        .then(|| parse_action_body(body))
        .flatten();
    // Only normal (non-report, non-system), non-continuation messages emit a
    // clickable author header for mouse hit-testing: report cards have their
    // own card layout, system lines are authorless, and continuation
    // messages omit the header so a run reads as one block.
    let header_line_index = (system_text.is_none()
        && report_payload.is_none()
        && action_payload.is_none()
        && !continuation)
        .then_some(0);
    // The translation block rides under the body of plain messages (and /me
    // actions) only: report cards and system lines have their own layouts
    // and are never translated.
    let translation_slot = (system_text.is_none() && report_payload.is_none() && card.is_none())
        .then_some(translation)
        .flatten();
    let mut lines = if let Some(system) = system_text {
        wrap_system_to_lines(system, width)
    } else if let Some((kind, text)) = report_payload {
        wrap_report_to_lines(
            stamp,
            prefix,
            width,
            author_style,
            kind,
            text,
            (kind == ReportKind::Bug).then_some(bug_issue).flatten(),
        )
    } else if let Some(action) = action_payload {
        wrap_action_to_lines(action, prefix, width, body_style, gutter)
    } else {
        wrap_message_to_lines(
            body,
            stamp,
            prefix,
            width,
            author_style,
            author_tint,
            body_style,
            gutter,
            continuation,
        )
    };

    let card_lines = match card {
        Some(LoungeCard::News {
            item,
            picture,
            now_utc,
        }) => Some(lounge_card_lines(
            item,
            picture,
            width.saturating_sub(1),
            now_utc,
        )),
        Some(LoungeCard::Piece { piece, gated }) => {
            Some(piece_card_lines(piece, width.saturating_sub(1), gated))
        }
        Some(LoungeCard::Spar { card, now_utc }) => {
            Some(spar_card_lines(card, width.saturating_sub(1), now_utc))
        }
        None => None,
    };
    let image_line_range = match (card_lines, inline_image_lines.filter(|l| !l.is_empty())) {
        (Some(card_lines), _) => {
            let start = lines.len();
            for card_line in card_lines {
                let mut spans = vec![pad.clone()];
                spans.extend(card_line.spans);
                lines.push(Line::from(spans));
            }
            Some((start, lines.len()))
        }
        (None, Some(img_lines)) => {
            let start = lines.len();
            for img_line in img_lines {
                let mut spans = vec![pad.clone(), Span::raw(" ")];
                spans.extend(img_line.spans.iter().cloned());
                lines.push(Line::from(spans));
            }
            Some((start, lines.len()))
        }
        (None, None) => None,
    };

    if let Some(translation) = translation_slot {
        lines.extend(translation_lines(translation, width, &pad));
    }

    lines.extend(render_message_footer_lines(gild, reactions, width, pad));
    WrappedChatEntry {
        lines,
        header_line_index,
        image_line_range,
    }
}

/// The `↳` block under a translated message: dim italic so it reads as an
/// annotation, never as text the author typed. Pending shows a one-line
/// placeholder that the result replaces on the next drain; Failed renders
/// nothing (the requester already got a banner, and `t` retries);
/// SameLanguage renders nothing (the message is already readable, and a dim
/// duplicate under it would only say so badly).
fn translation_lines(
    translation: &TranslationDisplay,
    width: usize,
    pad: &Span<'static>,
) -> Vec<Line<'static>> {
    let style = Style::default()
        .fg(theme::TEXT_DIM())
        .add_modifier(Modifier::ITALIC);
    match translation {
        TranslationDisplay::Pending => vec![Line::from(vec![
            pad.clone(),
            Span::styled(" ↳ translating…", style),
        ])],
        TranslationDisplay::Failed | TranslationDisplay::SameLanguage => Vec::new(),
        TranslationDisplay::Ready(text) => {
            // pad + " ↳ " prefix on the first row, matching indent after.
            let budget = width.saturating_sub(5).max(8);
            wrap_plain_line(text, budget)
                .into_iter()
                .enumerate()
                .map(|(i, segment)| {
                    let marker = if i == 0 { " ↳ " } else { "   " };
                    Line::from(vec![
                        pad.clone(),
                        Span::styled(format!("{marker}{segment}"), style),
                    ])
                })
                .collect()
        }
    }
}

/// The text of a #lounge activity line (see `activity/lounge.rs`): the
/// message when it was stored as one (`ChatMessage::is_activity`), without
/// the `· ` its body carries for IRC. `None` for every other message,
/// whatever its body starts with.
pub(crate) fn activity_line_text(message: &ChatMessage) -> Option<&str> {
    match message.is_activity {
        true => Some(
            message
                .body
                .strip_prefix(crate::app::activity::lounge::SYSTEM_LINE_PREFIX)
                .unwrap_or(&message.body)
                .trim(),
        ),
        false => None,
    }
}

/// System lines render as exactly one authorless row — a stacked run must
/// stay dense — so overlong text is truncated, never wrapped.
fn wrap_system_to_lines(text: &str, width: usize) -> Vec<Line<'static>> {
    let budget = width.saturating_sub(4); // pad + "· " + right breathing room
    let shown = text_layout::ellipsize(text, budget);
    vec![Line::from(vec![
        Span::raw(" "),
        Span::styled("· ", Style::default().fg(theme::TEXT_FAINT())),
        Span::styled(
            shown,
            Style::default()
                .fg(theme::TEXT_DIM())
                .add_modifier(Modifier::ITALIC),
        ),
    ])]
}

fn wrap_action_to_lines(
    action: &str,
    prefix: &str,
    width: usize,
    body_style: Style,
    gutter: Gutter,
) -> Vec<Line<'static>> {
    let pad = gutter.span();
    let style = body_style.add_modifier(Modifier::ITALIC);
    render_body_to_lines(&format!("* {prefix} {action}"), width, pad, style)
}

pub(super) struct WrappedChatEntry {
    pub lines: Vec<Line<'static>>,
    /// Index of the author/header line within `lines`, if present. Absent
    /// for report cards (different layout) and for continuation messages
    /// (header intentionally omitted so a run reads as one block).
    pub header_line_index: Option<usize>,
    /// Half-open range `[start, end)` of preview rows within `lines`: a
    /// News card, or an inline image or YouTube thumbnail. A click on one
    /// opens what it previews. `None` when the message has no preview.
    pub image_line_range: Option<(usize, usize)>,
}

// ── News formatting ─────────────────────────────────────────

pub(crate) fn format_news_ascii_art_for_display(ascii: &str, max_rows: usize) -> Vec<String> {
    if max_rows == 0 {
        return Vec::new();
    }

    ascii
        .replace("\\n", "\n")
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .take(max_rows)
        .collect()
}

// ── Report cards (/bug, /suggest) ───────────────────────────

/// A `/bug` or `/suggest` report card: the kind's marker at the start of the
/// body, everything after it is the report text. The marker must open the
/// message so pasted markers mid-text don't spoof a card.
pub(crate) fn parse_report_payload(body: &str) -> Option<(ReportKind, &str)> {
    let trimmed = body.trim_start();
    for kind in [ReportKind::Bug, ReportKind::Suggestion] {
        if let Some(rest) = trimmed.strip_prefix(kind.marker()) {
            return Some((kind, rest.trim()));
        }
    }
    None
}

/// Report cards render as a compact ruled block so reports stand apart from
/// staff replies in the report-only rooms:
/// ```text
///  mat filed a bug 12:34
///  ────────────────────
///  🐛 the thing broke when …
///  ────────────────────
/// ```
fn wrap_report_to_lines(
    stamp: &str,
    prefix: &str,
    width: usize,
    author_style: Style,
    kind: ReportKind,
    text: &str,
    bug_issue: Option<&BugIssueSummary>,
) -> Vec<Line<'static>> {
    let border_style = Style::default().fg(theme::BORDER());
    let body_style = Style::default().fg(theme::CHAT_BODY());
    let meta_style = Style::default().fg(theme::TEXT_FAINT());
    let pad = Span::raw(" ");

    let mut lines = vec![Line::from(vec![
        pad.clone(),
        Span::styled(prefix.to_string(), author_style),
        Span::styled(
            format!(" {} ", kind.verb()),
            Style::default().fg(theme::TEXT_DIM()),
        ),
        Span::styled(stamp.to_string(), meta_style),
    ])];

    let text = if text.is_empty() {
        kind.command()
    } else {
        text
    };
    let body = format!("{} {}", kind.icon(), text);
    if width < 10 {
        lines.push(Line::from(vec![
            pad,
            Span::styled(normalize_inline_text(&body), body_style),
        ]));
        return lines;
    }

    let inner_width = width.saturating_sub(2).max(1);
    let rule = || {
        Line::from(vec![
            Span::raw(" "),
            Span::styled("─".repeat(inner_width), border_style),
        ])
    };
    lines.push(rule());
    lines.extend(render_body_to_lines(&body, width, pad, body_style));
    if let Some(issue) = bug_issue {
        lines.push(format_bug_issue_status_line(issue, width));
    }
    lines.push(rule());
    lines
}

fn format_bug_issue_status_line(issue: &BugIssueSummary, width: usize) -> Line<'static> {
    let (badge, color) = match issue.status {
        IssueStatus::Pending => ("⧗ sending to GitHub…", theme::TEXT_FAINT()),
        IssueStatus::Failed => ("! GitHub sync failed", theme::ERROR()),
        IssueStatus::Open => ("● open", theme::SUCCESS()),
        IssueStatus::Fixed => ("✓ fixed", theme::TEXT_DIM()),
        IssueStatus::NotPlanned => ("✗ won't fix", theme::TEXT_DIM()),
        IssueStatus::Duplicate => ("≡ duplicate", theme::TEXT_DIM()),
        IssueStatus::Closed => ("✓ closed", theme::TEXT_DIM()),
        IssueStatus::Deleted => ("– issue removed", theme::TEXT_FAINT()),
    };
    let mut spans = vec![
        Span::raw(" "),
        Span::styled(badge.to_string(), Style::default().fg(color)),
    ];
    if !matches!(
        issue.status,
        IssueStatus::Pending | IssueStatus::Failed | IssueStatus::Deleted
    ) {
        if let Some(number) = issue.number {
            spans.push(Span::styled(
                format!("  #{number}"),
                Style::default().fg(theme::TEXT_DIM()),
            ));
        }
        if width >= 40
            && let Some(url) = issue.url.as_deref()
        {
            spans.push(Span::styled(
                format!("  {url}"),
                Style::default().fg(theme::TEXT_FAINT()),
            ));
        }
    }
    Line::from(spans)
}

// ── Reaction footer ─────────────────────────────────────────

/// The gild marker's chip: the best tier's glyphs, and the total count once
/// more than one person has paid. It leads the footer rather than riding the
/// author header because a message in a run of messages has no header at
/// all, and a paid marker that vanishes on the second message of a run would
/// be the one thing nobody accepts about it. The tier-colored gutter
/// ([`Gutter::Gild`]) runs the full height of the message for the same reason.
pub(super) fn gild_chip_text(gild: ChatMessageGildSummary) -> String {
    match gild.count {
        1 => gild.top_tier.marker().to_string(),
        count => format!("{} ×{count}", gild.top_tier.marker()),
    }
}

fn gild_color(tier: GildTier) -> Color {
    match tier {
        GildTier::Bronze => theme::BADGE_BRONZE(),
        GildTier::Silver => theme::BADGE_SILVER(),
        GildTier::Gold => theme::BADGE_GOLD(),
    }
}

/// The row under a message: its gild marker first, then its reactions,
/// packed left to right and wrapped at the pane width.
fn render_message_footer_lines(
    gild: Option<ChatMessageGildSummary>,
    reactions: &[ChatMessageReactionSummary],
    width: usize,
    pad: Span<'static>,
) -> Vec<Line<'static>> {
    if gild.is_none() && reactions.is_empty() {
        return Vec::new();
    }

    let mut chips: Vec<(String, Style)> = Vec::with_capacity(reactions.len() + 1);
    if let Some(gild) = gild {
        chips.push((
            gild_chip_text(gild),
            Style::default()
                .fg(gild_color(gild.top_tier))
                .add_modifier(Modifier::BOLD),
        ));
    }
    for reaction in reactions {
        chips.push((
            format!("[{} {}]", reaction.icon, reaction.count),
            Style::default().fg(theme::TEXT_DIM()),
        ));
    }

    let mut footer_lines: Vec<Line<'static>> = Vec::new();
    let available_width = width.saturating_sub(1).max(1);
    let mut current_width = 0usize;
    let mut current_spans = vec![pad.clone()];

    for (text, style) in chips {
        let chip_width = text_layout::width(text.as_str());
        let extra_space = usize::from(current_width > 0);
        if current_width > 0 && current_width + extra_space + chip_width > available_width {
            footer_lines.push(Line::from(current_spans));
            current_spans = vec![pad.clone()];
            current_width = 0;
        }
        if current_width > 0 {
            current_spans.push(Span::raw(" "));
            current_width += 1;
        }
        current_spans.push(Span::styled(text, style));
        current_width += chip_width;
    }

    footer_lines.push(Line::from(current_spans));
    footer_lines
}

/// The wave's reaction kind. Kinds `1..=9` are the digit shortcuts; the
/// wave sits at `0` only because that slot was free, its key is `w` (the `0`
/// key opens the icon picker instead), so name it rather than write the 0.
pub(super) const WAVE_REACTION_KIND: i16 = 0;

pub(super) fn reaction_label(kind: i16) -> &'static str {
    match kind {
        1 => "👍",
        2 => "🧡",
        3 => "😂",
        4 => "👀",
        5 => "🔥",
        6 => "🙌",
        7 => "🚀",
        8 => "🤔",
        9 => "💩",
        WAVE_REACTION_KIND => "👋",
        _ => "?",
    }
}

// ── Text utilities ──────────────────────────────────────────

/// Nerd Font icons sit in Unicode's Private Use Areas (the BMP block and the
/// two supplementary planes, where the Material Design set lives). Nothing
/// else late.sh draws is there, so a terminal font without them only ever
/// meets them in what people post from the icon picker.
pub(super) fn is_nerd_font_glyph(ch: char) -> bool {
    matches!(
        ch,
        '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{FFFFD}' | '\u{100000}'..='\u{10FFFD}'
    )
}

/// `text` with every Nerd Font glyph dropped: the plain-glyphs setting
/// (`show_flag_fallback`) renders them as nothing rather than as tofu.
pub(super) fn without_nerd_font_glyphs(text: &str) -> Cow<'_, str> {
    if text.chars().any(is_nerd_font_glyph) {
        Cow::Owned(text.chars().filter(|ch| !is_nerd_font_glyph(*ch)).collect())
    } else {
        Cow::Borrowed(text)
    }
}

fn normalize_inline_text(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| line.trim_start_matches('•').trim_start_matches('-').trim())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
#[path = "ui_text_test.rs"]
mod ui_text_test;
