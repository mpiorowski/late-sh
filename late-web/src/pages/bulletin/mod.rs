//! The bulletin on the public web: the operator's announcements, on a page
//! a link can point at. `/bulletin` is the newest of them, `/bulletin/DATE`
//! one UTC day's, which is where the herald's announcement post links
//! (`late-ssh/src/app/herald`). Only the announcements go out: the house's
//! own headlines (awards, seasons, the field) name people and stay inside
//! the clubhouse, where `/bulletin` lists both (`late-ssh/src/app/bulletin`).
//! This module only reads the rows (`late_core::models::bulletin`).

use anyhow::Context;
use askama::Template;
use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    routing::get,
};
use chrono::{Days, NaiveDate, NaiveTime};
use late_core::models::bulletin::{ANNOUNCEMENTS_LIMIT, BulletinEntry, BulletinItem};

use crate::{
    AppState,
    error::AppError,
    metrics,
    pages::shared::{meta, text::split_paragraphs},
};

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/bulletin", get(latest_handler))
        .route("/bulletin/{date}", get(dated_handler))
}

/// What a link to the page says when there is no note to quote.
const DESCRIPTION: &str = "News from the late.sh clubhouse, as the operator wrote it.";

#[derive(Template)]
#[template(path = "pages/bulletin/page.html")]
struct Page {
    /// The browser tab's words, before the site's name.
    title: String,
    /// `Thursday, 22 October 2026` on a dated page, nothing on the front.
    dateline: Option<String>,
    /// The days with notes, newest first.
    days: Vec<Day>,
    /// The preview card a pasted link unfurls into (`shared/meta.html`).
    page_url: String,
    og_title: String,
    og_description: String,
    og_image: String,
    og_image_alt: String,
}

/// One UTC day's notes, newest first.
#[derive(Debug, PartialEq, Eq)]
struct Day {
    /// `/bulletin/2026-10-22`.
    path: String,
    /// `Thursday, 22 October 2026`.
    dateline: String,
    notes: Vec<Note>,
}

#[derive(Debug, PartialEq, Eq)]
struct Note {
    author: String,
    /// `HH:MM`, UTC.
    time: String,
    lines: Vec<String>,
}

/// The newest announcements, grouped by day.
#[tracing::instrument(skip(state))]
async fn latest_handler(State(state): State<AppState>) -> Result<Response, AppError> {
    metrics::record_page_view("bulletin", false);

    let client = state
        .db
        .get()
        .await
        .context("failed to get db client for the bulletin")?;
    let entries = BulletinItem::list_announcements(&client, None, ANNOUNCEMENTS_LIMIT)
        .await
        .context("failed to list the announcements")?;
    let base = &state.config.public_base_url;
    let page = page(
        base,
        "/bulletin".to_string(),
        "The bulletin".to_string(),
        None,
        &entries,
    );
    Ok(Html(page.render()?).into_response())
}

/// One UTC day's announcements; a path that is not a date, or a day with
/// none, is 404.
#[tracing::instrument(skip(state))]
async fn dated_handler(
    State(state): State<AppState>,
    Path(date): Path<String>,
) -> Result<Response, AppError> {
    metrics::record_page_view("bulletin", false);

    let Ok(day) = NaiveDate::parse_from_str(&date, "%Y-%m-%d") else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let Some(next) = day.checked_add_days(Days::new(1)) else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let client = state
        .db
        .get()
        .await
        .context("failed to get db client for the bulletin")?;
    let range = (
        day.and_time(NaiveTime::MIN).and_utc(),
        next.and_time(NaiveTime::MIN).and_utc(),
    );
    let entries = BulletinItem::list_announcements(&client, Some(range), ANNOUNCEMENTS_LIMIT)
        .await
        .context("failed to list the day's announcements")?;
    let status = match entries.is_empty() {
        true => StatusCode::NOT_FOUND,
        false => StatusCode::OK,
    };
    let page = page(
        &state.config.public_base_url,
        format!("/bulletin/{day}"),
        format!("The bulletin, {}", day.format("%-d %B %Y")),
        Some(day.format("%A, %-d %B %Y").to_string()),
        &entries,
    );
    Ok((status, Html(page.render()?)).into_response())
}

fn page(
    base: &str,
    path: String,
    title: String,
    dateline: Option<String>,
    entries: &[BulletinEntry],
) -> Page {
    let days = days(entries);
    let og_description = days
        .first()
        .and_then(|day| day.notes.first())
        .and_then(|note| note.lines.first())
        .cloned()
        .unwrap_or_else(|| DESCRIPTION.to_string());
    let (og_image, og_image_alt) = meta::site_image(base);
    Page {
        og_title: title.clone(),
        title,
        dateline,
        days,
        page_url: format!("{base}{path}"),
        og_description,
        og_image,
        og_image_alt,
    }
}

/// `entries` (oldest first, as the model returns them) as the page prints
/// them: newest first, under the UTC day each was posted on.
fn days(entries: &[BulletinEntry]) -> Vec<Day> {
    let mut days: Vec<Day> = Vec::new();
    for entry in entries.iter().rev() {
        let date = entry.created.date_naive();
        let path = format!("/bulletin/{date}");
        let note = Note {
            author: entry.author.clone(),
            time: entry.created.format("%H:%M").to_string(),
            lines: split_paragraphs(&entry.body),
        };
        match days.last_mut() {
            Some(day) if day.path == path => day.notes.push(note),
            _ => days.push(Day {
                path,
                dateline: date.format("%A, %-d %B %Y").to_string(),
                notes: vec![note],
            }),
        }
    }
    days
}

#[cfg(test)]
mod bulletin_test;
