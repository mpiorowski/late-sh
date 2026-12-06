use ratatui::{
    Frame,
    layout::{Constraint, Flex, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};

use crate::app::{
    bonsai::{
        render::{apply_sway, canvas_lines},
        state::{BonsaiState, CANVAS_HEIGHT, CANVAS_WIDTH, MAX_BRANCHES, branch_label},
    },
    common::{primitives::center_lines, theme},
};

/// The modal is a frame around the canvas: the tree, one blank row, two
/// status rows, two footer rows, and the border.
const MODAL_WIDTH: u16 = CANVAS_WIDTH as u16 + 12;
const MODAL_HEIGHT: u16 = CANVAS_HEIGHT as u16 + 7;

pub(crate) fn draw(frame: &mut Frame, area: Rect, state: &BonsaiState, wall_tick: usize) {
    let popup = centered_rect(MODAL_WIDTH, MODAL_HEIGHT, area);
    frame.render_widget(Clear, popup);

    let block = Block::default()
        .title(" Bonsai ")
        .title_style(
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let layout = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(2),
        Constraint::Length(2),
    ])
    .split(inner);

    draw_tree(frame, layout[0], state, wall_tick);
    draw_status(frame, layout[1], state);
    draw_footer(frame, layout[2]);
}

fn draw_tree(frame: &mut Frame, area: Rect, state: &BonsaiState, wall_tick: usize) {
    let mut tree_lines = canvas_lines(state, true);
    apply_sway(&mut tree_lines, wall_tick);
    center_lines(&mut tree_lines, area.width as usize, CANVAS_WIDTH);
    let top_pad = area
        .height
        .saturating_sub(tree_lines.len() as u16)
        .saturating_sub(1) as usize;
    let mut lines = Vec::with_capacity(top_pad + tree_lines.len());
    for _ in 0..top_pad {
        lines.push(Line::from(""));
    }
    lines.append(&mut tree_lines);
    frame.render_widget(Paragraph::new(lines), area);
}

fn draw_status(frame: &mut Frame, area: Rect, state: &BonsaiState) {
    let health_color = health_color(state.water_stress);
    let status = status_label(state);
    let selected = state
        .selected_branch()
        .map(|branch| {
            let ramification = if branch.ramification > 0 {
                format!(" p{}/3", branch.ramification)
            } else {
                String::new()
            };
            let split = if branch.last_pruned_day.is_some() {
                " split"
            } else {
                ""
            };
            format!(
                "branch {} {}{}{}",
                branch.id,
                branch_label(branch),
                ramification,
                split
            )
        })
        .unwrap_or_else(|| "no branch selected".to_string());
    let summary = summary_line(state, health_color, status);

    let detail = detail_line(&selected, state.message.as_deref());

    frame.render_widget(Paragraph::new(vec![summary, detail]), area);
}

/// The care box's first status row: age, vigor, stress and its word, then
/// how many branches the tree holds against the cap, so a slowing tree can
/// be read before it stops. At the cap the count says what to do.
fn summary_line(state: &BonsaiState, health_color: Color, status: &str) -> Line<'static> {
    let branches = state.graph.branches.len();
    let mut spans = vec![
        Span::styled(
            format!("Day {}", state.age_days),
            Style::default().fg(theme::TEXT_DIM()),
        ),
        dot(),
        Span::styled(
            format!("vigor {}", state.vigor),
            Style::default().fg(theme::SUCCESS()),
        ),
        dot(),
        Span::styled(
            format!("stress {}", state.water_stress),
            Style::default().fg(health_color),
        ),
        dot(),
        Span::styled(status.to_string(), Style::default().fg(health_color)),
        dot(),
    ];
    if state.is_full() {
        spans.push(Span::styled(
            format!("{branches}/{MAX_BRANCHES} full: cut to make room"),
            Style::default().fg(theme::AMBER()),
        ));
    } else {
        spans.push(Span::styled(
            format!("{branches}/{MAX_BRANCHES} branches"),
            Style::default().fg(theme::TEXT_DIM()),
        ));
    }
    Line::from(spans).centered()
}

fn status_label(state: &BonsaiState) -> &'static str {
    if !state.is_alive {
        "rip"
    } else if state.water_stress >= 60 {
        "dry"
    } else if state.water_stress >= 25 {
        "watch"
    } else {
        "alive"
    }
}

fn detail_line(selected: &str, message: Option<&str>) -> Line<'static> {
    let normalized_message = message.and_then(|msg| normalize_detail_message(selected, msg));
    let (text, style) = if let Some(message) = normalized_message {
        (message, Style::default().fg(theme::AMBER_GLOW()))
    } else if selected != "no branch selected" {
        (selected, Style::default().fg(theme::TEXT_BRIGHT()))
    } else {
        (selected, Style::default().fg(theme::TEXT_DIM()))
    };

    Line::from(Span::styled(text.to_string(), style)).centered()
}

fn normalize_detail_message<'a>(selected: &str, message: &'a str) -> Option<&'a str> {
    let message = message.trim();
    if message.is_empty() || message.eq_ignore_ascii_case(selected.trim()) {
        return None;
    }
    if message.starts_with("Selected branch ") {
        return None;
    }
    Some(message)
}

fn draw_footer(frame: &mut Frame, area: Rect) {
    let care = Line::from(vec![
        key("w"),
        text(" water"),
        gap(),
        key("tab"),
        text(" sel"),
        gap(),
        key("←↓↑→/hjkl"),
        text(" steer"),
        gap(),
        key("y/u"),
        text(" up-left/right"),
        gap(),
        key("x"),
        text(" cut"),
    ])
    .centered();
    let rest = Line::from(vec![
        key("p"),
        text(" pinch"),
        gap(),
        key("s"),
        text(" split"),
        gap(),
        key("c"),
        text(" copy"),
        gap(),
        key("?"),
        text(" guide"),
        gap(),
        key("q"),
        text(" close"),
    ])
    .centered();
    frame.render_widget(Paragraph::new(vec![care, rest]), area);
}

fn health_color(stress: i32) -> Color {
    if stress >= 60 {
        theme::ERROR()
    } else if stress >= 25 {
        theme::AMBER()
    } else {
        theme::SUCCESS()
    }
}

fn key(label: &str) -> Span<'static> {
    Span::styled(
        label.to_string(),
        Style::default()
            .fg(theme::AMBER_DIM())
            .add_modifier(Modifier::BOLD),
    )
}

fn text(label: &str) -> Span<'static> {
    Span::styled(label.to_string(), Style::default().fg(theme::TEXT_DIM()))
}

fn dot() -> Span<'static> {
    Span::styled(" · ", Style::default().fg(theme::BORDER_DIM()))
}

fn gap() -> Span<'static> {
    Span::raw(" ")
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

#[cfg(test)]
#[path = "modal_ui_test.rs"]
mod modal_ui_test;
