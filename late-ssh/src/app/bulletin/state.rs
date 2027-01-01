//! The bulletin's rules and its session state: what is new to an account,
//! when a pop is due, when the screen is quiet enough to take one, and the
//! pure layout from the week's entries to the modal's lines. No clock and no
//! I/O here; `svc.rs` owns the reads, the tick and every log line. Lines
//! carry `Ink`, never colour: the modal is built during the tick, before
//! the draw sets this reader's palette (the paper's rule, `../paper`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, NaiveTime, TimeDelta, Utc};
use late_core::models::bulletin::{BulletinEntry, BulletinKind};
use tokio::sync::{broadcast, watch};
use uuid::Uuid;

use super::svc::{BulletinEvent, BulletinService};
use crate::app::common::primitives::Screen;
use crate::app::common::scroll_view::ScrollView;

/// The time of day (UTC, hour and minute) the day's bulletin is due: the
/// room's busiest hour (`AUDIENCE.md`), so whoever reads it finds people
/// in. A quarter past, not on the hour, because the house posts its own
/// news from 18:00 (the award roll, `leaderboard/svc.rs`; a vote call,
/// `artboard/gallery/vote_call.rs`) and those belong on that evening's
/// bulletin, not the next one: a last-day vote call a day late is a call
/// to a vote already closed.
const POP_TIME_UTC: (u32, u32) = (18, 15);
/// How far back the bulletin reaches. Nobody is handed more than a week.
pub(crate) const WINDOW_DAYS: i64 = 7;
/// How long the keys must have been still before a pop lands, so a key
/// meant for the page never closes it.
pub(crate) const SETTLE: Duration = Duration::from_secs(10);
/// How long a session waits before asking again after an ask that showed
/// nothing, so a failing read or a stale stamp never asks per tick.
pub(crate) const RETRY: Duration = Duration::from_secs(60);

/// Where the week starts: nothing posted at or before this is on the
/// bulletin.
pub(crate) fn window_start(now: DateTime<Utc>) -> DateTime<Utc> {
    now - TimeDelta::days(WINDOW_DAYS)
}

/// The moment after which an item is new to an account: its mark, but never
/// before the account existed and never more than a week back. An account
/// with no mark starts from the day it was made.
pub(crate) fn floor(
    mark: Option<DateTime<Utc>>,
    account_created: DateTime<Utc>,
    now: DateTime<Utc>,
) -> DateTime<Utc> {
    let floor = account_created.max(window_start(now));
    match mark {
        Some(mark) => floor.max(mark),
        None => floor,
    }
}

/// The latest `POP_TIME_UTC` at or before `now`.
pub(crate) fn boundary(now: DateTime<Utc>) -> DateTime<Utc> {
    let (hour, minute) = POP_TIME_UTC;
    let time = NaiveTime::from_hms_opt(hour, minute, 0).expect("the pop time is a time of day");
    let today = now.date_naive().and_time(time).and_utc();
    match today <= now {
        true => today,
        false => today - TimeDelta::days(1),
    }
}

/// Whether the account is owed a pop: something new to it was posted at or
/// before the last pop time. An item posted after it waits for the next
/// one; it still counts as unread meanwhile.
pub(crate) fn pop_due(stamps: &[DateTime<Utc>], floor: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    let boundary = boundary(now);
    stamps
        .iter()
        .any(|stamp| *stamp > floor && *stamp <= boundary)
}

/// How many items are new to the account.
pub(crate) fn unread(stamps: &[DateTime<Utc>], floor: DateTime<Utc>) -> usize {
    stamps.iter().filter(|stamp| **stamp > floor).count()
}

/// What asked for the bulletin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Trigger {
    /// The day's pop, on its own.
    Pop,
    /// `/bulletin`.
    Command,
    /// The row in Home's `now` tile.
    Row,
}

/// One ask a session waits on: what asked, and the id its answer carries.
/// Every answer on a replica rides one channel, so the id is how a session
/// takes its own and no sibling's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ask {
    pub trigger: Trigger,
    pub id: Uuid,
}

/// What the session looks like right now, as far as a pop cares. `svc.rs`
/// fills it from `App`; `holds` is the whole gate. It names what a modal
/// would hurt, not every mode a page can be in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Quiet {
    /// The splash is down and the tour settled.
    pub opening_done: bool,
    /// Something is already open over the page, or the paper is on its way.
    pub overlay_open: bool,
    /// Text is being typed or sits unsent.
    pub composing: bool,
    /// Something is being watched or heard: a video, a voice room, the
    /// haunt's breakthrough.
    pub watching: bool,
    /// The session is away: the screensaver would cover the modal, and a
    /// parked terminal would show it to an empty chair.
    pub away: bool,
    /// How long since a person last touched the keys.
    pub idle: Duration,
    pub screen: Screen,
}

impl Quiet {
    pub(crate) fn holds(&self) -> bool {
        self.opening_done
            && !self.overlay_open
            && !self.composing
            && !self.watching
            && !self.away
            && self.idle >= SETTLE
            && screen_takes_a_pop(self.screen)
    }
}

/// Whether a pop may land on `screen`. Only the two pages a session parks
/// on, one of which holds the `now` row that reopens it: a running door
/// takes its keys before any modal, and a game, a board or a drawing is
/// not to be covered. Every screen is decided by name.
fn screen_takes_a_pop(screen: Screen) -> bool {
    match screen {
        Screen::Clubhouse | Screen::Dashboard => true,
        Screen::Arcade
        | Screen::Games
        | Screen::Lateania
        | Screen::Rebels
        | Screen::Nethack
        | Screen::Dcss
        | Screen::Brogue
        | Screen::Dopewars
        | Screen::Bashquest
        | Screen::Codekeep
        | Screen::Zork
        | Screen::Usurper
        | Screen::GreenDragon
        | Screen::Darkroom
        | Screen::Artboard
        | Screen::Profiles
        | Screen::Leaderboard
        | Screen::Calendars
        | Screen::Nightcap
        | Screen::City
        | Screen::DailyMatch
        | Screen::HouseTable
        | Screen::Realm
        | Screen::Scratchpad => false,
    }
}

/// `/bulletin`, and nothing after it.
pub(crate) fn is_command(body: &str) -> bool {
    body.trim() == "/bulletin"
}

/// What a span of the bulletin is, not what colour it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ink {
    /// A section heading.
    Heading,
    /// Who and when, above an entry.
    Meta,
    /// The mark on an entry that is new to this reader.
    New,
    /// An entry's own words.
    Body,
    /// The line an empty week gets, and the spinner.
    Faint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    pub text: String,
    pub ink: Ink,
}

impl Span {
    fn new(text: impl Into<String>, ink: Ink) -> Self {
        Self {
            text: text.into(),
            ink,
        }
    }
}

pub(crate) type Line = Vec<Span>;

/// The bulletin's two sections, in page order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    /// The operator's word.
    Announcements,
    /// The headlines the house lists.
    House,
}

impl Section {
    const ALL: [Self; 2] = [Self::Announcements, Self::House];

    fn of(kind: BulletinKind) -> Self {
        match kind {
            BulletinKind::Announcement => Self::Announcements,
            BulletinKind::AwardRoll
            | BulletinKind::RoguelikeWin
            | BulletinKind::FieldCleared
            | BulletinKind::FieldOpened
            | BulletinKind::FeaturedProject
            | BulletinKind::ReferralRewarded
            | BulletinKind::VoteCall => Self::House,
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::Announcements => "ANNOUNCEMENTS",
            Self::House => "AROUND THE HOUSE",
        }
    }
}

/// The modal's lines: the operator's announcements, then the house's
/// headlines, each section newest first as `entries` come. An entry posted
/// after `floor` is marked new. A section with nothing is left out, and a
/// week with nothing says so.
pub(crate) fn lay_out(entries: &[BulletinEntry], floor: DateTime<Utc>) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for section in Section::ALL {
        let listed: Vec<&BulletinEntry> = entries
            .iter()
            .filter(|entry| Section::of(entry.kind) == section)
            .collect();
        if listed.is_empty() {
            continue;
        }
        lines.push(Line::new());
        lines.push(vec![Span::new(section.heading(), Ink::Heading)]);
        for entry in listed {
            lines.push(Line::new());
            let when = entry.created.format("%b %-d %H:%M UTC");
            let meta = match section {
                Section::Announcements => format!("@{} · {when}", entry.author),
                Section::House => when.to_string(),
            };
            let mut head = vec![Span::new(meta, Ink::Meta)];
            if entry.created > floor {
                head.push(Span::new(" · new", Ink::New));
            }
            lines.push(head);
            lines.extend(
                entry
                    .body
                    .lines()
                    .map(|line| vec![Span::new(line, Ink::Body)]),
            );
        }
    }
    if lines.is_empty() {
        lines.push(Line::new());
        lines.push(vec![Span::new(
            "Nothing on the bulletin this week.",
            Ink::Faint,
        )]);
    }
    lines
}

/// The modal: its lines, its scroll, and what closing it means.
#[derive(Clone, Debug)]
pub(crate) struct BulletinModal {
    pub lines: Vec<Line>,
    pub view: ScrollView,
    /// What opened it. A pop that another session of this account already
    /// read closes on its own.
    pub trigger: Trigger,
    /// The newest entry it shows: what the account has read once this is
    /// closed. `None` for the spinner and an empty week.
    pub through: Option<DateTime<Utc>>,
}

impl BulletinModal {
    /// The spinner after `/bulletin` or the row, until the entries arrive.
    pub(crate) fn loading(trigger: Trigger) -> Self {
        Self {
            lines: vec![Line::new(), vec![Span::new("reading…", Ink::Faint)]],
            view: ScrollView::default(),
            trigger,
            through: None,
        }
    }

    pub(crate) fn of(entries: &[BulletinEntry], floor: DateTime<Utc>, trigger: Trigger) -> Self {
        Self {
            lines: lay_out(entries, floor),
            view: ScrollView::default(),
            trigger,
            through: entries.iter().map(|entry| entry.created).max(),
        }
    }
}

/// The bulletin's per-session state, owned by `App`. The mark here is a
/// mirror of the account's row: it decides when this session asks and what
/// its `now` row counts, never what the account has read.
pub(crate) struct BulletinState {
    pub(super) service: BulletinService,
    pub(super) rx: broadcast::Receiver<BulletinEvent>,
    /// When each of the week's items was posted, shared by the process.
    pub(super) stamps_rx: watch::Receiver<Arc<Vec<DateTime<Utc>>>>,
    pub(super) mark: Option<DateTime<Utc>>,
    pub(super) account_created: DateTime<Utc>,
    pub(crate) modal: Option<BulletinModal>,
    /// The ask whose answer this session still wants.
    pub(super) awaiting: Option<Ask>,
    /// No pop is asked for before this.
    pub(super) retry_after: Option<Instant>,
    /// How many items were new to the account at the last tick: what the
    /// `now` row shows, so the draw reads no clock.
    pub(super) unread: usize,
}

impl BulletinState {
    pub(crate) fn modal_visible(&self) -> bool {
        self.modal.is_some()
    }

    /// How many items are new to the account, as of the last tick.
    pub(crate) fn unread(&self) -> usize {
        self.unread
    }

    /// The account read up to `mark`, here or on another session. The
    /// mirror only moves forward.
    pub(super) fn note_seen(&mut self, mark: DateTime<Utc>) {
        self.mark = Some(match self.mark {
            Some(known) => known.max(mark),
            None => mark,
        });
    }

    /// Close the modal. Returns the moment the account has now read up to,
    /// for the service to store: `None` when there was no modal, or it had
    /// shown nothing. A spinner closed early drops its request.
    pub(super) fn close_modal(&mut self) -> Option<DateTime<Utc>> {
        let modal = self.modal.take()?;
        // A spinner closed before its answer: the answer is dropped.
        self.awaiting = None;
        // A terminal too small for the body drew the frame alone
        // (`ui::draw`): nothing was shown, so nothing is read.
        if modal.view.viewport().body.is_empty() {
            return None;
        }
        let through = modal.through?;
        self.note_seen(through);
        Some(through)
    }
}

#[cfg(test)]
#[path = "state_test.rs"]
mod state_test;
