//! Headlines: the few messages the house posts in a room in its own name
//! that everyone should get to read (the pot's winner, the monthly award
//! roll, the week's project). Each is an ordinary message from the `system`
//! user, so it reads, pages, searches and notifies its `@name`s like one,
//! and the message list colors it for good (`chat_messages.is_headline`).
//!
//! `Headline` is the whole list. A domain that wants one adds a variant and
//! the build stops at every decision the house makes per headline: its
//! metric label, and whether the bulletin lists it (`Headline::bulletin`,
//! `../bulletin/CONTEXT.md`). The words stay with the domain that knows
//! them: a sender hands over the kind and the body (`Wording::Headline`,
//! `chat/svc.rs`).

use late_core::models::bulletin::BulletinKind;

/// Every headline the house posts: the one list to read to know them all.
/// No payload: the body is the sender's, and each variant names where its
/// words are built. The first nine ride the activity feed and are worded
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
    /// The house cleared a shared board (`ActivityKind::FieldCleared`).
    FieldCleared,
    /// A shared board opened: the call to join it
    /// (`ActivityKind::FieldOpened`).
    FieldOpened,
    /// Someone won DCSS, NetHack or Brogue (`ActivityKind::GameWon` for
    /// those three games).
    RoguelikeWin,
    /// The herald's project of the week (`herald/state.rs::lounge_text`,
    /// posted by `herald/svc.rs::tell_lounge`).
    FeaturedProject,
    /// The monthly award roll (`leaderboard/svc.rs::award_roll_body`).
    AwardRoll,
    /// A closing-week call to vote on the Artboard wall
    /// (`artboard/gallery/vote_call.rs::vote_call_body`).
    VoteCall,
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
            Headline::FieldCleared => "field_cleared",
            Headline::FieldOpened => "field_opened",
            Headline::RoguelikeWin => "roguelike_win",
            Headline::FeaturedProject => "featured_project",
            Headline::AwardRoll => "award_roll",
            Headline::VoteCall => "vote_call",
        }
    }

    /// Whether the bulletin lists this headline, and as what. The bulletin
    /// is read hours after the fact, so it lists what is still news then
    /// and leaves out the calls to act now. Every headline is decided here
    /// by name: a new one does not build until it is.
    pub fn bulletin(self) -> Option<BulletinKind> {
        match self {
            Headline::ReferralRewarded => Some(BulletinKind::ReferralRewarded),
            Headline::FieldCleared => Some(BulletinKind::FieldCleared),
            Headline::FieldOpened => Some(BulletinKind::FieldOpened),
            Headline::RoguelikeWin => Some(BulletinKind::RoguelikeWin),
            Headline::FeaturedProject => Some(BulletinKind::FeaturedProject),
            Headline::AwardRoll => Some(BulletinKind::AwardRoll),
            Headline::VoteCall => Some(BulletinKind::VoteCall),
            // The pot is its own surface (`/pot`, the status HUD), and its
            // last call is over an hour later.
            Headline::PotDrawn => None,
            Headline::PotClosing => None,
            // A stream that went live and an event that started are over
            // by the time the bulletin is read.
            Headline::WentLive => None,
            Headline::EventStarting => None,
            // A world's muster is a call to the people who play the Realm,
            // with a day to answer it: a row in #lounge, and the Realm's
            // own banner and hub card.
            Headline::RealmSeasonOpened => None,
        }
    }
}

#[cfg(test)]
#[path = "headline_test.rs"]
mod headline_test;
