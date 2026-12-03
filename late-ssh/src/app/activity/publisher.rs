use late_core::{db::Db, models::profile::fetch_username};
use uuid::Uuid;

use crate::usernames::UsernameDirectory;

use super::{
    channel::ActivitySender,
    event::{ActivityEvent, ActivityGame, FieldClearedStory, FieldOpenedStory},
};

#[derive(Clone)]
pub struct ActivityPublisher {
    db: Db,
    tx: ActivitySender,
    username_directory: Option<UsernameDirectory>,
}

impl ActivityPublisher {
    pub fn new(db: Db, tx: ActivitySender) -> Self {
        Self {
            db,
            tx,
            username_directory: None,
        }
    }

    pub fn with_username_directory(mut self, username_directory: UsernameDirectory) -> Self {
        self.username_directory = Some(username_directory);
        self
    }

    pub fn game_won_task(
        &self,
        user_id: Uuid,
        game: ActivityGame,
        detail: Option<String>,
        score: Option<i32>,
    ) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher.tx.send(ActivityEvent::game_won(
                user_id, username, game, detail, score,
            ));
        });
    }

    pub fn game_event_task(&self, user_id: Uuid, game: ActivityGame, action: String) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher
                .tx
                .send(ActivityEvent::game_event(user_id, username, game, action));
        });
    }

    pub fn game_lost_task(&self, user_id: Uuid, game: ActivityGame, action: String) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher
                .tx
                .send(ActivityEvent::game_lost(user_id, username, game, action));
        });
    }

    pub fn game_started_task(&self, user_id: Uuid, game: ActivityGame) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher
                .tx
                .send(ActivityEvent::game_started(user_id, username, game));
        });
    }

    pub fn boss_slain_task(&self, user_id: Uuid, game: ActivityGame, boss: String) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher
                .tx
                .send(ActivityEvent::boss_slain(user_id, username, game, boss));
        });
    }

    /// Announce a finished daily match to #lounge. `winner_id` is `None` for a
    /// draw; otherwise it must be one of the two players. Emits a single
    /// `DailyResult` event (one line per match; `match_id` keys the #lounge
    /// repeat throttle so distinct matches never collapse). A decisive result
    /// names only the winner (the loser is never resolved); a draw names both
    /// players, so `opponent_id` is only looked up on the draw path.
    pub fn daily_result_task(
        &self,
        match_id: Uuid,
        game_label: &'static str,
        challenger_id: Uuid,
        opponent_id: Uuid,
        winner_id: Option<Uuid>,
    ) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let event = match winner_id {
                // Decisive: name only the winner — the loser is never resolved.
                Some(winner) => {
                    let winner_name = publisher.username_for(winner).await;
                    ActivityEvent::daily_win(winner, winner_name, game_label, match_id)
                }
                // Draw: nobody lost, so name both players.
                None => {
                    let challenger_name = publisher.username_for(challenger_id).await;
                    let opponent_name = publisher.username_for(opponent_id).await;
                    ActivityEvent::daily_draw(
                        challenger_id,
                        challenger_name,
                        opponent_name,
                        game_label,
                        match_id,
                    )
                }
            };
            let _ = publisher.tx.send(event);
        });
    }

    /// The house opened the next world and it is mustering. No user to look
    /// up, so a plain send.
    pub fn realm_season_opened(&self, game_id: Uuid, season: i32, world: &str, opens_in: &str) {
        let _ = self.tx.send(ActivityEvent::realm_season_opened(
            game_id, season, world, opens_in,
        ));
    }

    /// A world ended, conquered or dissolved. The winner's name is already
    /// in the state, so no lookup here either.
    pub fn realm_season_ended(
        &self,
        game_id: Uuid,
        season: i32,
        winner: Option<crate::app::activity::event::RealmWinner>,
        pot: i64,
        players: u8,
    ) {
        let _ = self.tx.send(ActivityEvent::realm_season_ended(
            game_id, season, winner, pot, players,
        ));
    }

    /// A realm called its players. No user to look up, so this is a plain
    /// send rather than a task.
    pub fn realm_calls(&self, game_id: Uuid, name: &str, day: i32) {
        let _ = self.tx.send(ActivityEvent::realm_calls(game_id, name, day));
    }

    pub fn sat_down_task(&self, user_id: Uuid, game: ActivityGame) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher
                .tx
                .send(ActivityEvent::sat_down(user_id, username, game));
        });
    }

    pub fn username_effect_task(
        &self,
        user_id: Uuid,
        effect: late_core::models::username_effect::UsernameEffect,
        duration_secs: i64,
    ) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher.tx.send(ActivityEvent::username_effect_applied(
                user_id,
                username,
                effect,
                duration_secs,
            ));
        });
    }

    pub fn badge_rented_task(&self, user_id: Uuid, emoji: String, duration_secs: i64) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher.tx.send(ActivityEvent::badge_rented(
                user_id,
                username,
                emoji,
                duration_secs,
            ));
        });
    }

    pub fn burn_milestone_task(&self, user_id: Uuid, name: String, emoji: String, price: i64) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher.tx.send(ActivityEvent::burn_milestone(
                user_id, username, name, emoji, price,
            ));
        });
    }

    pub fn title_applied_task(&self, user_id: Uuid, title: String, duration_secs: i64) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher.tx.send(ActivityEvent::title_applied(
                user_id,
                username,
                title,
                duration_secs,
            ));
        });
    }

    /// `author_user_id` is whose message was gilded; the line is attributed
    /// to them, and nobody who paid is resolved at all.
    pub fn message_gilded_task(
        &self,
        author_user_id: Uuid,
        message_id: Uuid,
        count: i64,
        room_slug: Option<String>,
    ) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(author_user_id).await;
            let _ = publisher.tx.send(ActivityEvent::message_gilded(
                author_user_id,
                username,
                message_id,
                count,
                room_slug,
            ));
        });
    }

    /// The pot drew. `winner_id` is resolved to a username here like every
    /// other line; the odds come from the draw, which already counted them.
    pub fn pot_drawn_task(
        &self,
        winner_id: Uuid,
        pot_id: Uuid,
        payout: i64,
        winner_tickets: i64,
        total_tickets: i64,
    ) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(winner_id).await;
            let _ = publisher.tx.send(ActivityEvent::pot_drawn(
                winner_id,
                username,
                pot_id,
                payout,
                winner_tickets,
                total_tickets,
            ));
        });
    }

    /// An invite paid out. Both names are resolved here, after the payout
    /// committed, like every other line.
    pub fn referral_rewarded_task(
        &self,
        inviter_id: Uuid,
        invitee_id: Uuid,
        inviter_chips: i64,
        invitee_chips: i64,
    ) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let inviter = publisher.username_for(inviter_id).await;
            let invitee = publisher.username_for(invitee_id).await;
            let _ = publisher.tx.send(ActivityEvent::referral_rewarded(
                inviter_id,
                inviter,
                invitee,
                inviter_chips,
                invitee_chips,
            ));
        });
    }

    /// The house field was cleared. The last hand is resolved to a username
    /// here like every other line.
    pub fn field_cleared_task(&self, last_hand_id: Uuid, story: FieldClearedStory) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(last_hand_id).await;
            let _ = publisher
                .tx
                .send(ActivityEvent::field_cleared(last_hand_id, username, story));
        });
    }

    /// A house field board took its first open. The first hand is resolved
    /// to a username here like every other line.
    pub fn field_opened_task(&self, first_hand_id: Uuid, story: FieldOpenedStory) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(first_hand_id).await;
            let _ = publisher
                .tx
                .send(ActivityEvent::field_opened(first_hand_id, username, story));
        });
    }

    /// No username to resolve: the reminder is the pot's own line.
    pub fn pot_closing(
        &self,
        pot_id: Uuid,
        size: i64,
        total_tickets: i64,
        ticket_price: i64,
        draws_in_secs: i64,
    ) {
        let _ = self.tx.send(ActivityEvent::pot_closing(
            pot_id,
            size,
            total_tickets,
            ticket_price,
            draws_in_secs,
        ));
    }

    pub fn went_live_task(&self, user_id: Uuid, title: Option<String>, watch_url: String) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher.tx.send(ActivityEvent::went_live(
                user_id, username, title, watch_url,
            ));
        });
    }

    /// `viewer_id` is who showed up; `streamer` is the broadcaster's
    /// username, already resolved by the registry that owns the stream.
    pub fn watching_stream_task(&self, viewer_id: Uuid, streamer: String) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(viewer_id).await;
            let _ = publisher.tx.send(ActivityEvent::watching_stream(
                viewer_id, username, streamer,
            ));
        });
    }

    pub fn cyberspace_posted_task(&self, user_id: Uuid, title: Option<String>) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher
                .tx
                .send(ActivityEvent::cyberspace_posted(user_id, username, title));
        });
    }

    /// Somebody posted to the board. `starts_at` is the event's own
    /// instant; the line says how far off it is from now.
    pub fn event_posted_task(
        &self,
        user_id: Uuid,
        event_id: Uuid,
        title: String,
        starts_at: chrono::DateTime<chrono::Utc>,
    ) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let starts_in_secs = (starts_at - chrono::Utc::now()).num_seconds();
            let _ = publisher.tx.send(ActivityEvent::event_posted(
                user_id,
                username,
                event_id,
                title,
                starts_in_secs,
            ));
        });
    }

    /// No username to resolve: the start is the board's own line.
    pub fn event_starting(&self, event_id: Uuid, title: String, going: i64) {
        let _ = self
            .tx
            .send(ActivityEvent::event_starting(event_id, title, going));
    }

    pub fn game_scored_task(
        &self,
        user_id: Uuid,
        game: ActivityGame,
        score: i32,
        level: Option<i32>,
    ) {
        let publisher = self.clone();
        tokio::spawn(async move {
            let username = publisher.username_for(user_id).await;
            let _ = publisher.tx.send(ActivityEvent::game_scored(
                user_id, username, game, score, level,
            ));
        });
    }

    async fn username_for(&self, user_id: Uuid) -> String {
        if let Some(directory) = &self.username_directory
            && let Some(username) = crate::usernames::get(directory, user_id)
        {
            return username;
        }

        match self.db.get().await {
            Ok(client) => fetch_username(&client, user_id).await,
            Err(error) => {
                tracing::warn!(%user_id, ?error, "publishing activity with fallback username");
                "someone".to_string()
            }
        }
    }
}
