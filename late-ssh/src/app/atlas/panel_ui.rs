//! The panel beside the map: what is known of the sector under the cursor,
//! and under it the ship, how it is packed, and what that packing comes to
//! in plain words.

use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

use super::expedition::{
    Flight, Fuel, Hours, Loadout, Misfit, OUTPOST_COST, Outpost, Plan, Refusal, Sky, Survey,
    fuel_needed, plan,
};
use super::ui::{
    AtlasView, Find, Gauge, base_name, count, heat, player_name, rarity_color, row, sector_name,
    time_left,
};
use super::world::HOME;
use crate::app::common::{composer::wrap_read_only, text_layout, theme};

/// The most rows the sector takes, with every find it can hold: the ship
/// follows it, so on a tall page the two stay together.
const SECTOR_ROWS: usize = 15;

/// The panel's rows, the sector's cut to what the ship's leave.
pub(super) fn lines(view: &AtlasView<'_>, width: usize, height: usize) -> Vec<Line<'static>> {
    let ship = ship_lines(view, width);
    let room = height.saturating_sub(ship.len() + 1).min(SECTOR_ROWS);
    let mut lines = sector_lines(view, width, room);
    lines.truncate(room);
    // The ship keeps its place whatever the sector has to say.
    lines.resize(room, Line::default());
    lines.push(Line::from(Span::styled(
        "─".repeat(width),
        Style::default().fg(theme::BORDER_DIM()),
    )));
    lines.extend(ship);
    lines
}

fn text(words: impl Into<String>) -> Line<'static> {
    Line::from(Span::styled(
        words.into(),
        Style::default().fg(theme::TEXT()),
    ))
}

fn dim(words: impl Into<String>) -> Line<'static> {
    Line::from(Span::styled(
        words.into(),
        Style::default().fg(theme::TEXT_DIM()),
    ))
}

fn heading(words: String) -> Line<'static> {
    Line::from(Span::styled(
        words,
        Style::default()
            .fg(theme::TEXT_BRIGHT())
            .add_modifier(Modifier::BOLD),
    ))
}

/// What the player should not have to look for.
fn news(words: String) -> Line<'static> {
    Line::from(Span::styled(
        words,
        Style::default()
            .fg(theme::SUCCESS())
            .add_modifier(Modifier::BOLD),
    ))
}

// The sector

fn sector_lines(view: &AtlasView<'_>, width: usize, room: usize) -> Vec<Line<'static>> {
    let at = view.cursor;
    let title = heading(format!("Sector {}", sector_name(at)));
    if view.is_static(at) {
        return vec![
            row(title, dim("past the wall"), width),
            text("Static. No reading from here."),
        ];
    }
    if at == HOME {
        return vec![
            row(title, dim("home"), width),
            text("Every ship starts here."),
        ];
    }
    let survey = view.chart.survey(at);
    let state = match survey {
        Survey::Dark | Survey::Scouted => "dark",
        Survey::Lit { .. } => "lit",
    };
    let (base, distance) = view.bases.nearest(at);
    let from = base_name(view.reach, base);
    let mut lines = vec![
        row(title, dim(state), width),
        text(format!(
            "{} from {from}",
            count(u32::from(distance.0), "sector", "sectors")
        )),
        text(flight_words(Flight::over(distance))),
    ];
    let mut around = Vec::new();
    match (view.bases.outposts().contains(&at), view.rising_at(at)) {
        (true, _) => around.push(text("Outpost: ships launch from here.")),
        (false, Some(rising)) => around.push(text(building_words(rising.outpost))),
        (false, None) => {}
    }
    let bound: Vec<_> = view
        .others
        .iter()
        .filter(|trip| trip.target == at)
        .collect();
    if let Some(first) = bound.iter().min_by_key(|trip| trip.lands_at) {
        let left = time_left(view.now, first.lands_at);
        around.push(dim(match bound.len() {
            1 => {
                let lands = format!(" lands here in {left}");
                let room = width.saturating_sub(text_layout::width(&lands));
                let captain = player_name(first.captain.as_deref());
                text_layout::ellipsize(captain, room) + &lands
            }
            ships => format!("{ships} ships land here, one in {left}"),
        }));
    }
    match Sky::over(view.world, view.chart, at) {
        Sky::Dark { forecast, exact } => {
            let danger = forecast.label();
            let (what, sure) = match (survey, exact) {
                (Survey::Scouted, _) => ("Danger", "A ship turned back here."),
                (Survey::Dark | Survey::Lit { .. }, true) => ("Forecast", "Exact."),
                (Survey::Dark | Survey::Lit { .. }, false) => ("Forecast", "It can be a step off."),
            };
            lines.push(text(format!("{what}: {danger}")));
            lines.push(dim(sure));
        }
        Sky::Lit => {
            let finds = view.finds_at(at);
            if finds.is_empty() {
                lines.push(dim("Nothing found here."));
            }
            let left = room.saturating_sub(lines.len() + around.len());
            let rows = (left / finds.len().max(1)).clamp(1, 3);
            for find in finds {
                lines.extend(find_lines(find, width).into_iter().take(rows));
            }
        }
    }
    lines.extend(around);
    lines
}

/// A find in three rows, the ones that matter first.
fn find_lines(find: &Find, width: usize) -> [Line<'static>; 3] {
    let kind = find.site.kind;
    let signal = find.site.signal;
    let reading = match signal.is_source() {
        true => "the source".to_string(),
        false => format!("signal {}", signal.get()),
    };
    let room = width.saturating_sub(text_layout::width(&reading) + 2);
    let name = match &find.name {
        Some(name) => Span::styled(
            text_layout::ellipsize(name, room),
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        ),
        None => Span::styled("Not named yet", Style::default().fg(theme::TEXT_DIM())),
    };
    let rarity = kind.rarity();
    [
        row(
            Line::from(name),
            // A cold reading is too dark for text: the swatch carries the heat.
            Line::from(vec![
                Span::styled(reading, Style::default().fg(theme::TEXT())),
                Span::styled("█", Style::default().fg(heat(signal))),
            ]),
            width,
        ),
        Line::from(vec![
            Span::styled(
                format!("{}, ", kind.label()),
                Style::default().fg(theme::TEXT()),
            ),
            Span::styled(rarity.label(), Style::default().fg(rarity_color(rarity))),
        ]),
        dim(text_layout::ellipsize(
            &format!("found by {}", player_name(find.finder.as_deref())),
            width,
        )),
    ]
}

fn building_words(outpost: Outpost) -> String {
    format!(
        "Outpost: {} of {} salvage in",
        outpost.paid().0,
        OUTPOST_COST.0
    )
}

fn flight_words(flight: Flight) -> String {
    let name = match flight {
        Flight::Hop => "Short hop",
        Flight::Day => "Day flight",
        Flight::Haul => "Long haul",
    };
    let Hours(hours) = flight.hours();
    let back = match (hours / 24, hours % 24) {
        (0, hours) => count(hours, "hour", "hours"),
        (days, 0) => count(days, "day", "days"),
        (days, hours) => format!("{days}d {hours}h"),
    };
    format!("{name}: {back}")
}

// The ship

fn ship_lines(view: &AtlasView<'_>, width: usize) -> Vec<Line<'static>> {
    let points = view.ship.get();
    let mut lines = vec![row(
        heading("Your ship".to_string()),
        dim(format!("{points} points")),
        width,
    )];
    for gauge in [Gauge::Fuel, Gauge::Scanner, Gauge::Hold] {
        lines.push(gauge_line(view, gauge));
    }
    let (words, style) = verdict(view);
    lines.extend(
        wrap_read_only(&words, width)
            .into_iter()
            .map(|line| Line::from(Span::styled(line, style))),
    );
    if let Some(trip) = view.mine {
        lines.push(text(format!(
            "In flight to {}: {}",
            sector_name(trip.target),
            time_left(view.now, trip.lands_at)
        )));
    }
    match (view.mine, view.reports) {
        (None, 0) => lines.push(text("The ship is home.")),
        (None, 1) => lines.push(news("The ship is back. Press o.".to_string())),
        (Some(_), 0) => {}
        (None, reports) | (Some(_), reports) => {
            let reports = count(reports as u32, "report", "reports");
            lines.push(news(format!("{reports} waiting. Press o.")));
        }
    }
    let next = match view.ship.upgrade() {
        Some(upgrade) => dim(format!("next point {}", upgrade.cost.0)),
        None => dim("full size"),
    };
    lines.push(row(
        text(format!("Salvage {}", view.salvage.0)),
        next,
        width,
    ));
    lines
}

fn gauge_line(view: &AtlasView<'_>, gauge: Gauge) -> Line<'static> {
    let (label, packed) = match gauge {
        Gauge::Fuel => ("Fuel", view.draft.fuel),
        Gauge::Scanner => ("Scanner", view.draft.scanner),
        Gauge::Hold => ("Hold", view.draft.hold),
    };
    let (marker, ink) = match view.focus == Some(gauge) {
        true => ("› ", theme::AMBER()),
        false => ("  ", theme::TEXT()),
    };
    let points = usize::from(view.ship.get());
    let full = usize::from(packed).min(points);
    Line::from(vec![
        Span::styled(
            marker,
            Style::default().fg(ink).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("{label:<8}{packed:>2} "), Style::default().fg(ink)),
        Span::styled("■".repeat(full), Style::default().fg(theme::AMBER())),
        Span::styled(
            "·".repeat(points - full),
            Style::default().fg(theme::TEXT_FAINT()),
        ),
    ])
}

/// What the packing comes to for the sector under the cursor.
fn verdict(view: &AtlasView<'_>) -> (String, Style) {
    let bad = Style::default().fg(theme::ERROR());
    let draft = view.draft;
    let loadout = match Loadout::new(view.ship, draft.fuel, draft.scanner, draft.hold) {
        Ok(loadout) => loadout,
        Err(misfit) => {
            return (misfit_words(misfit), Style::default().fg(theme::AMBER()));
        }
    };
    match plan(
        view.world,
        view.chart,
        view.bases,
        view.cursor,
        loadout,
        view.reach,
    ) {
        Ok(plan) => plan_words(plan),
        Err(refusal) => (refusal_words(refusal), bad),
    }
}

pub(super) fn misfit_words(misfit: Misfit) -> String {
    match misfit {
        Misfit::Unpacked { points } => format!(
            "{} left to place.",
            count(u32::from(points), "point", "points")
        ),
        Misfit::Overpacked { points } => format!(
            "{} too many. Take some out.",
            count(u32::from(points), "point", "points")
        ),
    }
}

pub(super) fn refusal_words(refusal: Refusal) -> String {
    match refusal {
        Refusal::Home => "The ship is already home. Pick another sector.".to_string(),
        Refusal::BeyondTheWall => "Past the wall. Your ship cannot go there.".to_string(),
        Refusal::OutOfRange { distance, tank } => format!(
            "Out of range: {} away, fuel for {}.",
            count(u32::from(distance.0), "sector", "sectors"),
            tank.0
        ),
    }
}

/// The fuel left over against what is known of the way in, and the odds of
/// the scanner.
fn plan_words(plan: Plan) -> (String, Style) {
    let good = Style::default().fg(theme::SUCCESS());
    let warn = Style::default().fg(theme::AMBER());
    let spare = |danger| {
        let Fuel(needed) = fuel_needed(plan.distance, danger);
        i16::from(plan.loadout.fuel().0) - i16::from(needed)
    };
    let (fuel, style) = match plan.sky {
        Sky::Lit => (
            format!(
                "Safe way in, {} fuel to spare.",
                spare(super::world::Danger::Quiet)
            ),
            good,
        ),
        Sky::Dark { forecast, exact } => match (spare(forecast), exact) {
            (spare @ 0.., true) => (format!("{spare} fuel to spare. The ship gets in."), good),
            (spare @ 0.., false) => (
                format!("{spare} fuel to spare if the forecast holds."),
                good,
            ),
            (short, true) => (
                format!("{} fuel short. The ship will turn back.", -short),
                warn,
            ),
            (short, false) => (
                format!(
                    "{} fuel short. The ship turns back if the forecast holds.",
                    -short
                ),
                warn,
            ),
        },
    };
    let words = match plan.loadout.scan_odds() {
        0 => fuel,
        odds => format!("{fuel} Scan odds {odds}%."),
    };
    (words, style)
}
