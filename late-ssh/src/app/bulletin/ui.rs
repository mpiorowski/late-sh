//! The bulletin's modal: a centered box over whatever page is up.

use ratatui::{
    Frame,
    layout::{Constraint, Flex, Layout, Margin, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

use super::state::{self, BulletinModal, Ink};
use crate::app::common::scroll_view::ScrollViewport;
use crate::app::common::theme;

/// A week of notes is a column of text, not a page: narrower than the
/// paper, so a line reads without the eye travelling.
const WIDTH_PERMILLE: u16 = 800;
const HEIGHT_PERMILLE: u16 = 850;
const MAX_WIDTH: u16 = 110;

pub(crate) fn draw(frame: &mut Frame, area: Rect, modal: &BulletinModal) {
    let width = permille(area.width, WIDTH_PERMILLE).clamp(24, MAX_WIDTH);
    let height = permille(area.height, HEIGHT_PERMILLE).max(5);
    let popup = centered_rect(width, height, area);
    frame.render_widget(Clear, popup);

    let block = Block::default()
        .title(" The bulletin ")
        .title_style(
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let close = if popup.width >= 5 && popup.height > 0 {
        let close = Rect::new(popup.right() - 4, popup.y, 3, 1);
        frame.render_widget(
            Paragraph::new("[x]").style(Style::default().fg(theme::AMBER_GLOW())),
            close,
        );
        close
    } else {
        Rect::default()
    };

    if inner.width < 24 || inner.height < 5 {
        modal.view.set_viewport(ScrollViewport {
            popup,
            close,
            ..ScrollViewport::default()
        });
        return;
    }

    let layout = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(inner);
    let body_area = layout[0].inner(Margin {
        horizontal: 2,
        vertical: 0,
    });
    let paragraph = Paragraph::new(modal.lines.iter().map(ink_line).collect::<Vec<_>>())
        .wrap(Wrap { trim: false });
    let content_height = u16::try_from(paragraph.line_count(body_area.width)).unwrap_or(u16::MAX);
    // The scrollbar takes the right margin, so the text wraps the same
    // with and without it.
    let track = if content_height > body_area.height {
        Rect::new(inner.right() - 1, body_area.y, 1, body_area.height)
    } else {
        Rect::default()
    };
    modal.view.set_viewport(ScrollViewport {
        popup,
        body: body_area,
        close,
        track,
        content_height,
    });
    frame.render_widget(paragraph.scroll((modal.view.offset(), 0)), body_area);
    if !track.is_empty() {
        frame.render_widget(
            Paragraph::new(vec![Line::from("│"); track.height as usize])
                .style(Style::default().fg(theme::BORDER_DIM())),
            track,
        );
        let thumb = modal.view.thumb();
        frame.render_widget(
            Paragraph::new(vec![Line::from("█"); thumb.height as usize])
                .style(Style::default().fg(theme::AMBER_DIM())),
            thumb,
        );
    }

    let key = Style::default().fg(theme::AMBER_DIM());
    let hint = Style::default().fg(theme::TEXT_DIM());
    let footer = vec![
        Span::styled(" j/k", key),
        Span::styled(" scroll  ", hint),
        Span::styled("Esc", key),
        Span::styled(" close  ", hint),
        Span::styled("/bulletin", key),
        Span::styled(" on Home reopens it", hint),
    ];
    frame.render_widget(Paragraph::new(Line::from(footer)).centered(), layout[1]);
}

/// The palette, read here and nowhere earlier: the modal is laid out on
/// the tick, and `theme`'s thread local holds this reader's theme only
/// inside the draw.
fn ink_style(ink: Ink) -> Style {
    match ink {
        Ink::Heading => Style::default()
            .fg(theme::AMBER_GLOW())
            .add_modifier(Modifier::BOLD),
        Ink::Meta => Style::default().fg(theme::TEXT_DIM()),
        Ink::New => Style::default().fg(theme::AMBER_GLOW()),
        Ink::Body => Style::default().fg(theme::TEXT()),
        Ink::Faint => Style::default().fg(theme::TEXT_FAINT()),
    }
}

fn ink_line(line: &state::Line) -> Line<'static> {
    Line::from(
        line.iter()
            .map(|span| Span::styled(span.text.clone(), ink_style(span.ink)))
            .collect::<Vec<_>>(),
    )
}

/// `value * permille / 1000` without the `u16` overflow a wide terminal
/// would hit.
fn permille(value: u16, permille: u16) -> u16 {
    (u32::from(value) * u32::from(permille) / 1000) as u16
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
