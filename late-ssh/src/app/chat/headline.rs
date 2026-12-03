//! Headlines: the few messages the house posts in a room in its own name
//! that everyone should get to read (the pot's winner, the monthly award
//! roll, the week's project). Each is an ordinary message from the `system`
//! user, so it reads, pages, searches and notifies its `@name`s like one,
//! and on top of that it is pinned: the room's title carries its first line
//! until the pin runs out, with a key that goes to the message.
//!
//! `Headline` is the whole list. A domain that wants one adds a variant and
//! the build stops at every decision the house makes per headline (today
//! its metric label). The words stay with the domain that knows them: a
//! sender hands over the kind and the body (`Wording::Headline`,
//! `chat/svc.rs`). Every headline is pinned for the same `PIN_HOURS`.
//!
//! `Pins` is the other end, the pins one session knows about. It is fed by
//! the room load (`ChatMessage::list_pinned`, since a pin can sit further
//! back than the loaded tail) and by the live message events, and the tick
//! drops what has run out, so the draw never reads a clock.

use std::collections::HashSet;

use chrono::{DateTime, Duration, Utc};
use late_core::models::chat_message::ChatMessage;
use uuid::Uuid;

/// Every headline the house posts: the one list to read to know them all.
/// No payload: the body is the sender's, and each variant names where its
/// words are built. The first eight ride the activity feed and are worded
/// in `activity/filter.rs::lounge_headline`; the last three are posted by
/// their own service once it has claimed them in the database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Headline {
    /// The pot has a winner (`ActivityKind::PotDrawn`).
    PotDrawn,
    /// The pot's last call before the draw (`ActivityKind::PotClosing`).
    PotClosing,
    /// An invite paid out: the inviter and the friend who became a regular
    /// (`ActivityKind::ReferralRewarded`).
    ReferralRewarded,
    /// Someone went on air (`ActivityKind::WentLive`).
    WentLive,
    /// A calendar event is starting (`ActivityKind::EventStarting`).
    EventStarting,
    /// A new Realm world rises and musters
    /// (`ActivityKind::RealmSeasonOpened`).
    RealmSeasonOpened,
    /// A Realm world fell (`ActivityKind::RealmSeasonEnded`).
    RealmSeasonEnded,
    /// The house cleared a Minefield board (`ActivityKind::FieldCleared`).
    FieldCleared,
    /// The herald's project of the week (`herald/state.rs::lounge_text`,
    /// posted by `herald/svc.rs::tell_lounge`).
    FeaturedProject,
    /// The monthly award roll (`leaderboard/svc.rs::award_roll_body`).
    AwardRoll,
    /// A closing-week call to vote on the Artboard wall
    /// (`artboard/gallery/vote_call.rs::vote_call_body`).
    VoteCall,
}

/// How long a headline stays pinned to its room: one time for all of them.
pub(crate) const PIN_HOURS: i64 = 2;

/// When a headline posted at `now` comes off its room's title.
pub(crate) fn pinned_until(now: DateTime<Utc>) -> DateTime<Utc> {
    now + Duration::hours(PIN_HOURS)
}

impl Headline {
    /// The `headline` label of `late_ssh_chat_headlines_total`.
    pub fn label(self) -> &'static str {
        match self {
            Headline::PotDrawn => "pot_drawn",
            Headline::PotClosing => "pot_closing",
            Headline::ReferralRewarded => "referral_rewarded",
            Headline::WentLive => "went_live",
            Headline::EventStarting => "event_starting",
            Headline::RealmSeasonOpened => "realm_season_opened",
            Headline::RealmSeasonEnded => "realm_season_ended",
            Headline::FieldCleared => "field_cleared",
            Headline::FeaturedProject => "featured_project",
            Headline::AwardRoll => "award_roll",
            Headline::VoteCall => "vote_call",
        }
    }
}

/// One pinned headline as a session holds it: where the message is, until
/// when it shows, and the line the title draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pin {
    pub message_id: Uuid,
    pub room_id: Uuid,
    pub user_id: Uuid,
    pub created: DateTime<Utc>,
    pub until: DateTime<Utc>,
    /// The message's first line. Every headline leads with its gist, so the
    /// title says what happened and the key opens the rest.
    pub line: String,
}

impl Pin {
    /// The pin `message` carries, `None` for a message that is not pinned.
    fn of(message: &ChatMessage) -> Option<Self> {
        let until = message.pinned_until?;
        Some(Self {
            message_id: message.id,
            room_id: message.room_id,
            user_id: message.user_id,
            created: message.created,
            until,
            line: message.body.lines().next().unwrap_or("").trim().to_string(),
        })
    }
}

/// The pins a session knows, newest first. Every method that can change
/// what a title shows says whether it did, for the tick's dirty answer.
#[derive(Debug, Default)]
pub(crate) struct Pins {
    pins: Vec<Pin>,
}

impl Pins {
    /// The pin `room_id`'s title shows: its newest. An older pin that is
    /// still live comes back when the newer one runs out.
    pub(crate) fn current(&self, room_id: Uuid) -> Option<&Pin> {
        self.pins.iter().find(|pin| pin.room_id == room_id)
    }

    /// A message landed or was edited. A pinned one is taken in, or its
    /// line refreshed; one that is not pinned is nothing to do.
    pub(crate) fn note(&mut self, message: &ChatMessage) -> bool {
        let Some(pin) = Pin::of(message) else {
            return false;
        };
        match self
            .pins
            .iter()
            .position(|known| known.message_id == pin.message_id)
        {
            Some(index) if self.pins[index] == pin => false,
            Some(index) => {
                self.pins[index] = pin;
                true
            }
            None => {
                self.pins.push(pin);
                self.sort();
                true
            }
        }
    }

    /// A room load read `room_id`'s pins again: they replace what was known
    /// of that room, so a pin deleted while this session was not listening
    /// goes too.
    pub(crate) fn reload_room(&mut self, room_id: Uuid, pinned: &[ChatMessage]) -> bool {
        let before: Vec<Pin> = self
            .pins
            .iter()
            .filter(|pin| pin.room_id == room_id)
            .cloned()
            .collect();
        self.pins.retain(|pin| pin.room_id != room_id);
        self.pins.extend(
            pinned
                .iter()
                .filter(|message| message.room_id == room_id)
                .filter_map(Pin::of),
        );
        self.sort();
        let after = self.pins.iter().filter(|pin| pin.room_id == room_id);
        !after.eq(before.iter())
    }

    /// The message is gone, and its pin with it.
    pub(crate) fn remove(&mut self, message_id: Uuid) -> bool {
        let before = self.pins.len();
        self.pins.retain(|pin| pin.message_id != message_id);
        self.pins.len() != before
    }

    /// Drop the pins of authors the viewer ignores, like their messages.
    pub(crate) fn drop_authors(&mut self, ignored: &HashSet<Uuid>) -> bool {
        let before = self.pins.len();
        self.pins.retain(|pin| !ignored.contains(&pin.user_id));
        self.pins.len() != before
    }

    /// Drop the pins that have run out by `now`.
    pub(crate) fn expire(&mut self, now: DateTime<Utc>) -> bool {
        let before = self.pins.len();
        self.pins.retain(|pin| pin.until > now);
        self.pins.len() != before
    }

    fn sort(&mut self) {
        self.pins.sort_by(|a, b| {
            b.created
                .cmp(&a.created)
                .then_with(|| b.message_id.cmp(&a.message_id))
        });
    }
}

#[cfg(test)]
#[path = "headline_test.rs"]
mod headline_test;
