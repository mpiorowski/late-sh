use late_core::MutexRecover;
use late_core::models::leaderboard::{ArcadeGame, DailyPuzzle, ScoreGame};
use std::time::{Duration, Instant};

use super::state::App;
use crate::app::activity::event::ActivityKind;
use crate::app::arcade::state::LobbyCard;
use crate::app::common::primitives::Screen;
use crate::app::common::theme;
use crate::app::directory::state::Shelf;
use crate::app::files::inline_image::InlineImageRenderSettings;
use crate::metrics::Place;
use crate::session::SessionMessage;

/// The hot world-tick cadence (the classic 15fps): animations that earn
/// full rate run here.
pub(crate) const HOT_TICK: Duration = Duration::from_millis(66);
/// Half-rate cadence (~7.5fps): Clubhouse ambience and the ascii pieces
/// (a drawn ascii tile on Home, the away screensaver), riding the shared
/// `anim_half` /2 edge in tick(). The surfaces on it drop to the quarter tier
/// once nobody has pressed a key for [`ATTENTION_ACTIVE_WINDOW`]; a screensaver
/// keeps its own tier.
pub(crate) const ANIM_HALF_TICK: Duration = Duration::from_millis(132);
/// Quarter-rate cadence (~3.8fps): the aquarium surfaces (Home's reef
/// tile + profile-modal reef) and the lively ascii pieces in pixels,
/// stepping on the `anim_quarter` /4 edge in tick().
pub(crate) const ANIM_QUARTER_TICK: Duration = Duration::from_millis(264);
/// Idle floor: nothing visible animates, ticks only drain service channels.
/// Worst-case latency for an unprompted event (a chat message arriving
/// while idle) is one floor interval; input and push wakes stay instant.
pub(crate) const IDLE_TICK: Duration = Duration::from_millis(500);
/// After any input, hold the hot cadence briefly so async responses to that
/// input (menu DB loads, chat send echo) land at typing latency.
const POST_INPUT_HOT_WINDOW: Duration = Duration::from_secs(2);
/// A second of attention counts as `Active` when a key landed this
/// recently; past it the terminal is only left open.
const ATTENTION_ACTIVE_WINDOW: Duration = Duration::from_secs(300);

impl App {
    /// Advance world time by one tick. Returns true when anything render-
    /// visible may have changed, so the render loop can skip drawing clean
    /// frames. Prove-clean, not prove-dirty: anything uncertain reports
    /// changed, because a spurious frame costs nothing while a wrong "clean"
    /// freezes part of the UI.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        let screen_before = self.screen;
        let chat_context_epoch_before = self.chat.context_epoch();
        let chat_ctx_epoch_before = self.chat_ctx_epoch;

        let pending_escape_before = self.pending_escape;
        crate::app::input::flush_pending_escape(self);
        if pending_escape_before && !self.pending_escape {
            changed = true;
        }

        // The counter is derived from wall time (one unit per 66ms) so
        // animation phase stays correct however sparsely the adaptive loop
        // ticks. Edge checks below compare period indexes against the
        // previous tick's value instead of `is_multiple_of`, which would
        // miss boundaries under sparse ticking.
        let prev_marquee_tick = self.marquee_tick;
        self.marquee_tick = (self.started_at.elapsed().as_millis() / 66) as usize;
        // Shared second-boundary edge for every 1Hz consumer in this tick.
        // None fires immediately so the first frames already have presence,
        // directory, and clock state.
        let one_hz = match self.last_one_hz_index {
            None => true,
            Some(prev) => self.marquee_tick / 15 != prev,
        };
        self.last_one_hz_index = Some(self.marquee_tick / 15);
        // A Home layout edit is written at most once a second (and when the
        // page or arrange mode is left), whatever the key repeat rate did
        // to it.
        if one_hz {
            self.flush_home_layout();
            self.record_attention();
            if let Some(minute) = self.newcomer_clock.take_minute() {
                self.referral_service
                    .record_minute_task(self.user_id, minute);
            }
        }
        // Shared animation frame edges, both divisors of the one wall
        // clock. Half (132ms, ~7.5fps): pet, bonsai sway, clubhouse
        // ambience. Quarter (264ms, ~3.8fps): aquarium simulation steps,
        // whose per-step cell movement is tuned for roughly this pace.
        // State still advances per tick, so animation speed is unaffected.
        let anim_half = self.marquee_tick / 2 != prev_marquee_tick / 2;
        let anim_quarter = self.marquee_tick / 4 != prev_marquee_tick / 4;

        if self.show_splash {
            // The splash types one character per tick and self-expires,
            // unless first contact's whisper is holding the door
            // (`app/deadchannel/haunt`): then the release is the machine's.
            changed = true;
            self.splash_ticks = self.splash_ticks.saturating_add(1);
            if self.splash_ticks > 90 && !self.haunt.holds_splash_door() {
                self.show_splash = false;
            }
        }

        // First contact (`app/deadchannel/haunt`): the held splash door,
        // the clock-glitch scheduler, and the `/haunt` drain. Must follow
        // the splash block, which advances the clock it reads.
        changed |= crate::app::deadchannel::haunt::svc::tick(self);
        // The comeback moments: the box a return day owes, once the splash
        // is down and the tour settled.
        changed |= crate::app::comeback::svc::tick(self);
        // The Late Edition: the login pop once the splash is down, `/paper`,
        // and the results of both.
        changed |= crate::app::paper::svc::tick(self);
        // The drain handoff: move a quiet CLI session to the new pod.
        crate::app::handoff::svc::tick(self);
        // The herald: an admin's `/herald` and its answer.
        changed |= crate::app::herald::svc::tick(self);
        // The job feed: the shelf snapshot copy, `/jobs`, and the admin's
        // press banners.
        changed |= crate::app::jobs::svc::tick(self);

        let mut messages = Vec::new();
        if let Some(rx) = &mut self.session_rx {
            while let Ok(msg) = rx.try_recv() {
                messages.push(msg);
            }
        }
        // Heartbeats are a liveness no-op (matched below); a heartbeat-only
        // drain must not pay a frame. Viz frames only update the eq's
        // spectrum: the eq repaints on the anim_half edge it already pays
        // while visible, so ~15 frames a second never buy extra paints.
        let now = Instant::now();
        self.audio.expire_spectrum(now);
        if messages
            .iter()
            .any(|m| !matches!(m, SessionMessage::Heartbeat | SessionMessage::Viz(_)))
        {
            changed = true;
        }

        changed |= crate::app::video::svc::tick(self, now, one_hz);

        self.sync_visible_chat_room();
        // Presence (`app/presence`): everyone's records into the tavern,
        // the stools and the street, and this session's record out: a send
        // only when it changed, so a step or leaving a page reaches every
        // replica.
        changed |= self.sync_presence();
        self.tick_clubhouse();
        changed |= self.tick_nightcap();
        changed |= crate::app::scratchpad::pair::poll(self);
        if let Some(scratchpad) = self.scratchpad.as_mut()
            && scratchpad.sync_from_shared()
        {
            changed = true;
        }
        // Going away is not urgent to the millisecond, so this session's away
        // flag rides the 1Hz edge. It only writes the roster on a change, and
        // paints nothing of its own unless the screensaver comes up with it:
        // peers pick it up on their presence edge below, so an idle session
        // with the Tweak off still settles. Coming back is input's, which
        // syncs at once and repaints anyway.
        if one_hz && self.sync_away() && self.screensaver().is_some() {
            changed = true;
        }
        // UTC midnight rolls the Arcade dailies over. This rides the 1Hz edge
        // rather than an input path so a session parked in chat overnight is
        // already on today's boards when it looks at the Arcade again; the
        // check is a date comparison per game until the day actually changes.
        if one_hz && crate::app::arcade::daily::refresh_daily_games(self) {
            changed = true;
        }
        // The tank's sprout clock rides the same edge: a session up across
        // midnight asks the service once when a sprout has rooted or the
        // next is due, and the event clears or plants the floor.
        if one_hz
            && self
                .aquarium_care
                .take_sprout_settlement_on(chrono::Utc::now().date_naive())
        {
            self.aquarium_service.settle_sprout_clock_task(self.user_id);
        }
        if self.screen == Screen::Clubhouse && anim_half {
            // Only cosmetic ambience animates on the tick counter (jukebox
            // EQ, emote arms, fire/candles/stars); walker positions are
            // input-driven and the dog step is wall-clock. The ~7.5fps
            // heartbeat keeps the ambience moving at half the hot cost, and
            // every discrete change (input, chat bubbles, door events)
            // still lands within 132ms of its tick (264ms once the session
            // has been idle for five minutes and dropped to the quarter tier).
            changed = true;
        }
        if self.screen == Screen::City && anim_half {
            // Rain, neon, steam and the screen's static ride the same
            // ~7.5fps ambience edge as the clubhouse; the runner's steps
            // are input-driven, the other runners' arrive with presence.
            self.city.tick(self.marquee_tick as u64);
            changed = true;
        }
        if anim_half && crate::app::door::hub::state::animates(self) {
            // Night City's card in the Games hub rains on the same edge.
            changed = true;
        }

        // Expire a stale paired-clipboard wait here rather than inside
        // chat.tick(): the registry slot must be cancelled along with it, so
        // a late CLI response can't satisfy a newer request or an armed slot
        // linger after the banner already reported the timeout.
        if let Some(b) = self.chat.expire_pending_clipboard_image_upload() {
            if let Some(registry) = &self.paired_client_registry {
                registry.cancel_clipboard_request(&self.session_token);
            }
            self.banner = Some(b);
            changed = true;
        }

        // Services
        // Only the page and its modals read the session's own month; Home's
        // `now` tile reads the replica's shared board snapshot.
        changed |= self.calendar.tick(
            self.screen == Screen::Calendars || self.calendar.modal.is_some(),
            late_core::models::calendar::effective_timezone(
                self.profile_state.profile().timezone.as_deref(),
            ),
        );
        let chat_tick = self.chat.tick();
        changed |= chat_tick.changed;
        if chat_tick.changed {
            self.directory_state.feed_changed();
            self.directory_editor.feed_changed();
            self.jobs.feed_changed();
        }
        let cards_tick = self.gallery_cards.tick();
        changed |= cards_tick.cards_changed || cards_tick.modal_changed;
        if cards_tick.cards_changed {
            self.chat.gallery_cards_changed();
        }
        if cards_tick.taken_down {
            self.banner = Some(crate::app::common::primitives::Banner::error(
                "That piece was taken down.",
            ));
        }
        let spar_tick = self.spar_cards.tick(chrono::Utc::now());
        changed |= spar_tick.cards_changed || spar_tick.modal_changed;
        if spar_tick.cards_changed {
            self.chat.spar_cards_changed();
        }
        if anim_half && self.spar_cards.modal().is_some() {
            changed = true;
        }
        if let Some(started) = spar_tick.started {
            match started {
                crate::app::pet::spar::svc::SparStartOutcome::Started {
                    card,
                    paid_chips,
                    settled_restless,
                } => {
                    let mut note = format!(
                        "⚔ {} vs {} started!",
                        card.replay.challenger.name, card.replay.defender.name
                    );
                    if paid_chips {
                        note.push_str(" (+50 chips)");
                    }
                    if settled_restless {
                        note.push_str(" · settled restlessness");
                    }
                    self.banner = Some(crate::app::common::primitives::Banner::success(&note));
                    changed = true;
                }
                crate::app::pet::spar::svc::SparStartOutcome::Refused(refusal) => {
                    self.banner = Some(crate::app::common::primitives::Banner::error(
                        &refusal.message(),
                    ));
                    changed = true;
                }
                crate::app::pet::spar::svc::SparStartOutcome::Failed => {
                    self.banner = Some(crate::app::common::primitives::Banner::error(
                        "Could not start pet spar right now.",
                    ));
                    changed = true;
                }
            }
        }
        if let Some(target) = self.spar_cards.pending_challenge.take() {
            let room_id = self.home_chat_room_id();
            if let Some(b) = crate::app::pet::input::handle_order(
                self,
                crate::app::pet::input::Order::SparUser { target, room_id },
            ) {
                self.banner = Some(b);
            }
            changed = true;
        }
        if let Some(b) = chat_tick.banner {
            self.banner = Some(b);
            changed = true;
        }
        // Fire a debounced message search for the Ctrl+/ modal's `?` mode.
        crate::app::chat::room_search_modal::state::tick_message_search(self);
        if let Some(room_id) = self.chat.take_requested_poll_room() {
            let allow_poll_modal = self.screen == Screen::Dashboard;
            crate::app::chat::input::open_requested_poll_modal(self, room_id, allow_poll_modal);
            changed = true;
        }
        // Poll image upload results.
        if let Some(result) = self.chat.poll_image_upload() {
            changed = true;
            let target_room_id = self.chat.take_image_upload_target_room_id();
            match result {
                Ok(url) => {
                    if let Some(room_id) = target_room_id.or(self.chat.selected_room_id) {
                        self.chat.start_composing_in_room(room_id);
                        // After `start_composing_in_room`, which clears it.
                        self.chat.restore_image_upload_reply_target();
                        self.chat.composer_push_str(&url);
                    }
                    self.banner = Some(crate::app::common::primitives::Banner::success(
                        "Image uploaded - press Enter to send",
                    ));
                }
                Err(msg) => {
                    // Nothing reopens the composer on failure, so the stashed
                    // reply would otherwise surface on the next upload.
                    self.chat.clear_image_upload_reply_target();
                    self.banner = Some(crate::app::common::primitives::Banner::error(&msg));
                }
            }
        }
        let inline_image_render_settings = self.inline_image_render_settings();
        self.chat.poll_inline_images(inline_image_render_settings);
        if self.screen == Screen::Arcade
            && self.arcade.is_playing_game
            && self.arcade.game_selection
                == LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::SlidingPuzzle))
        {
            changed |= self.sliding_puzzle_state.poll_art();
        }
        changed |= self.chat.poll_terminal_images();
        for output in self.chat.take_mod_outputs() {
            self.mod_modal_state
                .append_result(output.request_id, output.success, output.lines);
            changed = true;
        }
        self.sync_visible_chat_room();
        if self.chat.pending_chat_screen_switch {
            self.chat.pending_chat_screen_switch = false;
            self.set_screen(Screen::Dashboard);
        }
        if let Some((user_id, username, section)) = self.chat.take_requested_open_profile() {
            self.open_profile_modal(user_id, username);
            if section == crate::app::chat::svc::ProfileSection::Chips {
                self.profile_modal_state.jump_to_chips();
            }
            changed = true;
        }
        if let Some(request) = self.chat.take_requested_open_sheet() {
            self.show_profile_modal = false;
            self.sheet_modal_state.open(request);
            self.show_sheet_modal = true;
            changed = true;
        }
        if let Some(save) = self.sheet_modal_state.take_pending_save() {
            self.chat
                .service
                .save_sheet_task(self.user_id, save.room_id, save.name, save.body);
        }
        // Debounced profile-open from a single click on a chat-author
        // username. We held this back so a fast second click on the same
        // username can be promoted to inserting an `@mention` instead
        // (see `app::input::handle_chat_scroll_click`). Once the debounce
        // window elapses with no double-click, the modal opens.
        if let Some(pending) = self
            .pending_chat_profile_open
            .take_if(|p| p.time.elapsed() >= crate::app::input::PROFILE_CLICK_DEBOUNCE)
        {
            self.open_profile_modal(pending.user_id, pending.username);
            changed = true;
        }
        let audio_tick = self.audio.tick();
        changed |= audio_tick.changed;
        if let Some(b) = audio_tick.banner {
            self.banner = Some(b);
            changed = true;
        }
        changed |= self.voice.tick();
        changed |= self.drain_voice_join_results();
        changed |= self.tick_stream();
        changed |= self.bonsai.tick();
        changed |= self.fight.tick();
        changed |= self.tailor.tick();
        changed |= self.poster.tick();
        // The lounge spawns (`app/deadchannel/lounge`): the spawn copy, a
        // runner's `/hit`, the word it came back with, and the scene's
        // strike and countdown frames.
        changed |= crate::app::deadchannel::lounge::svc::tick(self, anim_half);
        // The ring (`app/deadchannel/ring`): the board copy, the answer
        // to a request, and the sheet re-read when a bout moved bits.
        changed |= crate::app::deadchannel::ring::session::tick(self);
        changed |= self.guide.tick();
        changed |= self.tick_pot();
        // News state is ticked inside chat.tick()
        let profile_tick = self.profile_state.tick();
        changed |= profile_tick.changed;
        if let Some(b) = profile_tick.banner {
            self.banner = Some(b);
            changed = true;
        }
        // The saved Artboard disclaimer tweak may land after the page was
        // opened; the board seat follows it.
        self.sync_dartboard_connection();
        self.chat
            .set_favorite_room_ids(self.profile_state.profile().favorite_room_ids.clone());
        self.chat
            .set_viewer_tz(crate::app::profile::svc::parse_account_tz(
                self.profile_state.profile().timezone.as_deref(),
            ));
        self.realm
            .set_viewer_tz(crate::app::profile::svc::parse_account_tz(
                self.profile_state.profile().timezone.as_deref(),
            ));
        // The AFK line: how long this terminal's keyboard has been quiet is
        // an `App` fact, mirrored into chat the same way the timezone is,
        // because chat is what knows which room is on screen to hang it on.
        changed |= self.chat.sync_afk_line(self.last_active_at.elapsed());
        let translate_to = self.profile_state.profile().translate_to;
        let auto_translate = self.profile_state.profile().auto_translate;
        changed |= self
            .chat
            .set_translate_settings(translate_to, auto_translate);
        changed |= crate::app::arcade::daily::poll_daily_loads(self);
        let settings_tick = self.settings_modal_state.tick();
        changed |= settings_tick.changed;
        if let Some(b) = settings_tick.banner {
            self.banner = Some(b);
            changed = true;
        }
        if self.show_profile_modal {
            changed |= self.profile_modal_state.tick();
        }
        if self.show_settings
            && self.settings_modal_state.draft().username.is_empty()
            && !self.profile_state.profile().username.is_empty()
        {
            let device_artboard_disclaimer = self.artboard_disclaimer_enabled();
            self.settings_modal_state
                .open_from_profile(self.profile_state.profile(), device_artboard_disclaimer);
        }

        for msg in messages {
            match msg {
                SessionMessage::Heartbeat => {}
                SessionMessage::Viz(frame) => self.audio.apply_viz_frame(&frame, now),
                SessionMessage::ClipboardImage { data } => {
                    let Some(upload) = self.chat.take_pending_clipboard_image_upload() else {
                        tracing::warn!("ignoring unsolicited paired clipboard image");
                        continue;
                    };
                    if let Some(banner) = self.chat.start_image_upload_in_room(
                        data,
                        upload.room_id,
                        upload.reply_target,
                    ) {
                        self.banner = Some(banner);
                    } else {
                        self.banner = Some(crate::app::common::primitives::Banner::success(
                            "Clipboard image found - uploading...",
                        ));
                    }
                }
                SessionMessage::ClipboardImageFailed { message } => {
                    self.chat.clear_pending_clipboard_image_upload();
                    self.banner = Some(crate::app::common::primitives::Banner::error(&message));
                }
                SessionMessage::VideoState { play_id, report } => {
                    crate::app::video::svc::apply_report(self, play_id, &report);
                }
                SessionMessage::Toast { message, error } => {
                    self.banner = Some(if error {
                        crate::app::common::primitives::Banner::error(&message)
                    } else {
                        crate::app::common::primitives::Banner::success(&message)
                    });
                }
                SessionMessage::Terminate { reason } => {
                    tracing::info!(reason, "session terminated by control message");
                    self.running = false;
                }
                SessionMessage::ArtboardBanChanged { banned, expires_at } => {
                    self.set_artboard_banned(banned, expires_at);
                }
                SessionMessage::PermissionsChanged { permissions } => {
                    self.set_permissions(permissions);
                }
                SessionMessage::RoomRemoved {
                    room_id,
                    slug,
                    message,
                } => {
                    self.chat.remove_room_for_moderation(room_id);
                    self.chat.request_list();
                    self.banner = Some(crate::app::common::primitives::Banner::error(&format!(
                        "{message}: #{slug}"
                    )));
                }
                SessionMessage::UltimateCast {
                    ultimate_id,
                    seed,
                    duration_ms,
                } => {
                    if let Some(kind) =
                        self.ultimate_state
                            .apply_cast(&crate::app::ultimates::UltimateCast {
                                ultimate_id,
                                seed,
                                duration_ms,
                            })
                    {
                        let label = match kind {
                            crate::app::ultimates::UltimateKind::Wonderland => "Wonderland",
                            crate::app::ultimates::UltimateKind::Thematrix => "The Matrix",
                        };
                        self.banner = Some(crate::app::common::primitives::Banner::success(
                            &format!("{label} is in effect"),
                        ));
                    }
                }
                SessionMessage::UltimateCooldownUpdated {
                    ultimate_id,
                    remaining_ms,
                } => {
                    self.ultimate_state
                        .set_cooldown(&ultimate_id, std::time::Duration::from_millis(remaining_ms));
                }
                SessionMessage::UltimateCooldownDbRereadOk { cooldowns } => {
                    self.ultimate_state.replace_cooldowns(
                        cooldowns
                            .into_iter()
                            .map(|(ultimate_id, remaining_ms)| {
                                (ultimate_id, std::time::Duration::from_millis(remaining_ms))
                            })
                            .collect(),
                    );
                }
                SessionMessage::UltimateCastRejected {
                    ultimate_id,
                    remaining_ms,
                } => {
                    self.ultimate_state
                        .set_cooldown(&ultimate_id, std::time::Duration::from_millis(remaining_ms));
                    let label = crate::app::ultimates::UltimateKind::from_id(&ultimate_id)
                        .map(crate::app::ultimates::UltimateKind::name)
                        .unwrap_or("Ultimate");
                    let message = if remaining_ms > 0 {
                        format!(
                            "{label} is cooling down ({})",
                            crate::app::ultimates::format_cooldown(
                                std::time::Duration::from_millis(remaining_ms)
                            )
                        )
                    } else {
                        format!("Could not cast {label}")
                    };
                    self.banner = Some(crate::app::common::primitives::Banner::error(&message));
                }
            }
        }
        self.expire_artboard_ban_if_needed();

        // A rules card over the board stops the clock: it swallows the
        // steering keys, so a run that kept moving would end unseen.
        if self.screen == Screen::Arcade && self.arcade.is_playing_game && !self.arcade.rules_open {
            match self.arcade.game_selection {
                LobbyCard::Game(ArcadeGame::Score(ScoreGame::Lateris)) => {
                    changed |= self.tetris_state.tick();
                }
                LobbyCard::Game(ArcadeGame::Score(ScoreGame::Snake)) => {
                    changed |= self.snake_state.tick();
                }
                LobbyCard::Game(ArcadeGame::Score(ScoreGame::Traffic)) => {
                    changed |= self.traffic_state.tick();
                }
                // Solitaire is otherwise event-driven; only the win cascade
                // has frames to spend, and it stops asking once it lands.
                LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::Solitaire)) => {
                    changed |= self.solitaire_state.tick_win_animation();
                }
                // The opponent's reply lands a few frames after the
                // player's move, so the move shows before the answer.
                LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::ChessPuzzle)) => {
                    changed |= self.chess_puzzle_state.tick();
                }
                // Turn-based boards move only on input, and the minefield
                // on its own tick above, whatever the page.
                LobbyCard::Field
                | LobbyCard::Game(
                    ArcadeGame::Score(ScoreGame::TwentyFortyEight)
                    | ArcadeGame::Puzzle(
                        DailyPuzzle::LeWord
                        | DailyPuzzle::RubiksCube
                        | DailyPuzzle::SlidingPuzzle
                        | DailyPuzzle::Sudoku
                        | DailyPuzzle::Nonogram
                        | DailyPuzzle::Minesweeper
                        | DailyPuzzle::Netwalk
                        | DailyPuzzle::WordWheel
                        | DailyPuzzle::Quartets,
                    ),
                ) => {}
            }
        }
        let daily_tick = self.daily.tick();
        changed |= daily_tick.changed;
        let picture_settings = self.inline_image_render_settings();
        changed |= self.live.tick(
            &self.daily,
            &self.audio,
            &self.chat.live_streams,
            &self.live_games.live_rows(),
            &self.realm,
            picture_settings,
            crate::app::live::pick::Viewer {
                user_id: self.user_id,
                username: &self.profile_state.profile().username,
            },
        );
        if let Some(b) = daily_tick.banner {
            self.banner = Some(b);
            changed = true;
        }
        if daily_tick.own_win {
            self.pet_state.note_win(
                Instant::now(),
                crate::app::activity::event::GameFamily::Match,
            );
        }
        if daily_tick.own_loss {
            self.pet_state.note_loss(Instant::now());
        }
        // The map counts only while the Profiles page shows its shelf, and
        // leaving drops it so coming back asks again. Its counts arrive from
        // a task; nothing else would ask for the frame that shows them.
        let map_shown =
            self.screen == Screen::Profiles && self.directory_state.shelf() == Shelf::Map;
        if map_shown != self.usermap.is_shown() {
            match map_shown {
                true => {
                    let profile = self.profile_state.service().clone();
                    self.usermap.show(&profile);
                }
                false => self.usermap.hide(),
            }
            changed = true;
        }
        changed |= self.usermap.tick();
        let field_tick = self.field.tick();
        changed |= field_tick.changed;
        if let Some(b) = field_tick.banner {
            self.banner = Some(b);
        }
        let realm_tick = self.realm.tick();
        changed |= realm_tick.changed;
        if let Some(b) = realm_tick.banner {
            self.banner = Some(b);
            changed = true;
        }
        // The realm board stays open across a hop (it is a stop on the
        // backtick cycle and a live row on the hub), so like the native
        // remakes below it can be forgotten. Once it has gone the shared door
        // window off screen, close it as `q` would; never while it is the open
        // screen, which is what stamps the clock.
        if self.screen != Screen::Realm && self.realm.board_idle_expired() {
            self.realm.close_board();
            changed = true;
        }
        if self.screen == Screen::Realm {
            self.realm.touch_board();
        }
        // Modal cursor, pending claim, and glow follow the daily snapshot.
        self.lobby.sync(&self.daily);
        // The match chat room id only becomes known once the board's row
        // loads, so the one-time idempotent join and the visible-room sync
        // (read marker + tail) both key off the loaded detail here rather
        // than off the screen switch. Membership is what the pane hangs on
        // for a spectator, so it is read back before the sync: the join
        // aims at the room the match carries, the pane follows the room
        // this session is actually in.
        if self.screen == crate::app::common::primitives::Screen::DailyMatch {
            if let Some(chat_room_id) = self.daily.board_match_chat_room_id() {
                let joined = self.chat.room_by_id(chat_room_id).is_some();
                if let Some(board) = self.daily.board.as_mut() {
                    board.chat_joined = joined;
                    if !board.chat_join_requested {
                        board.chat_join_requested = true;
                        self.chat.join_game_room_chat(chat_room_id);
                    }
                }
            }
            self.sync_visible_chat_room();
        }
        let house_changed = self.house.tick();
        if self.screen == crate::app::common::primitives::Screen::HouseTable {
            // The five runtimes report real change from their snapshot
            // peeks: server loops go quiet between rounds, and every
            // countdown (including poker's action clock) is republished
            // server-side each second. Off-screen turn alerts ride the
            // notify outbox.
            changed |= house_changed;
            self.sync_visible_chat_room();
            if let Some(chat_room_id) = self.house.chat_room_id()
                && !self.house.chat_join_requested
            {
                self.house.chat_join_requested = true;
                self.chat.join_game_room_chat(chat_room_id);
            }
        }
        // The world's room is known once the board's row loads, the daily
        // board's shape: join once per board, whether the chat is shown or
        // not, so the hidden pane can still count what is said.
        if self.screen == crate::app::common::primitives::Screen::Realm {
            if let Some(chat_room_id) = self.realm.take_chat_join() {
                self.chat.join_game_room_chat(chat_room_id);
            }
            self.sync_visible_chat_room();
        }
        if let Some(state) = self.dartboard_state.as_mut() {
            // The shared canvas drains remote ops, snapshot swaps, and
            // archive loads here; it only exists while the Artboard screen
            // is up, and it reports its own changes (own edits are
            // input-driven).
            changed |= state.tick();
            // A refused or failed hang: the board shows the notice only in
            // its framing bar, so it gets a banner too, once.
            if let Some(error) = state.gallery_mut().take_hang_error() {
                self.banner = Some(crate::app::common::primitives::Banner::error(&error));
                changed = true;
            }
        }
        if let Some(state) = self.lateania_state.as_mut() {
            // Drain even off-screen so the snapshot stays current; only an
            // on-screen change pays a frame (the screen switch itself is
            // input-driven and forces one).
            let lateania_changed = state.tick();
            changed |= lateania_changed && self.screen == Screen::Lateania;
        }
        // The payout timers land once per visit; drain always, pay a frame
        // only where a landing prints them.
        let timers_changed = self.games_hub_state.tick();
        changed |= timers_changed && matches!(self.screen, Screen::Lateania | Screen::Games);
        // The character-select list changes from tasks with no session of
        // their own: a logout save, a delete, another connection's character.
        // Only the two screens that draw it pay for the comparison, and a
        // change there is worth a frame, so a new character appears within one
        // idle tick instead of on the next keypress.
        if matches!(self.screen, Screen::Lateania | Screen::Games) {
            let slots = self.lateania_service.character_slots(self.user_id);
            if slots != self.lateania_slots_seen {
                self.lateania_slots_seen = slots;
                changed = true;
            }
        }
        if let Some(state) = self.rebels_state.as_mut() {
            state.tick();
        }
        if let Some(state) = self.nethack_state.as_mut() {
            state.tick();
        }
        if let Some(state) = self.dcss_state.as_mut() {
            state.tick();
        }
        if let Some(state) = self.brogue_state.as_mut() {
            state.tick();
        }
        // The live-game rosters feed the hub rail's live rows: drain always,
        // pay a frame only on the hub and the watchable doors.
        let rosters_changed = self.live_games.tick();
        changed |= rosters_changed
            && (self.screen == Screen::Games
                || crate::app::door::spectate::state::SpectateGame::of_screen(self.screen)
                    .is_some());
        // The watch chat: the watchers' pane and the player's own pane each
        // hang on a room that resolves and joins in the background.
        changed |= crate::app::door::spectate::chat::tick(self);
        // Who is watching, in the frame title and the chat's header.
        changed |= crate::app::door::spectate::chat::watchers_moved(self);
        // A preview lives only on the Games hub, so leaving the hub ends it.
        // An open watch is only ever on the hub: leaving steps away from it
        // (`App::away_watches`, below). The watched game ending (or its
        // stream dropping) ends either, with a word on why it went away.
        let now = std::time::Instant::now();
        let on_hub = self.screen == Screen::Games;
        let watch_end = self
            .spectate_state
            .as_ref()
            .and_then(|state| state.end_reason(on_hub, now));
        match watch_end {
            Some(
                crate::app::door::spectate::state::WatchEnd::LeftHub
                | crate::app::door::spectate::state::WatchEnd::WentAway,
            ) => {
                self.stop_spectating();
                changed = true;
            }
            Some(crate::app::door::spectate::state::WatchEnd::GameEnded(playname)) => {
                self.banner = Some(crate::app::common::primitives::Banner::info(&format!(
                    "{playname}'s game is no longer running."
                )));
                self.stop_spectating();
                changed = true;
            }
            None => {}
        }
        // A kept watch ends with its game, or once it has been off screen
        // for `AWAY_WINDOW`, quietly: nobody is looking at it.
        let mut index = 0;
        while index < self.away_watches.len() {
            match self.away_watches[index].end_reason(false, now) {
                Some(crate::app::door::spectate::state::WatchEnd::GameEnded(playname)) => {
                    self.banner = Some(crate::app::common::primitives::Banner::info(&format!(
                        "{playname}'s game is no longer running."
                    )));
                    self.away_watches.remove(index);
                    changed = true;
                }
                Some(crate::app::door::spectate::state::WatchEnd::WentAway) => {
                    self.away_watches.remove(index);
                    changed = true;
                }
                Some(crate::app::door::spectate::state::WatchEnd::LeftHub) => {
                    unreachable!("only a preview leaves with the hub, and a kept watch is open")
                }
                None => index += 1,
            }
        }
        // A detached roguelike whose game has ended (death, save, idle
        // shutdown, network drop) has nothing left to resume: drop the state
        // so the hub card and backtick cycle stop advertising a live game.
        // On the door's own screen the launcher/exit-grace flow owns this.
        // A reap dirties the frame: the Games hub has no animation of its own,
        // so without this the sidebar pip and resume line would linger until
        // some unrelated repaint.
        if self.screen != Screen::Nethack
            && self
                .nethack_state
                .as_ref()
                .is_some_and(|state| !state.is_running())
        {
            self.leave_nethack();
            changed = true;
        }
        if self.screen != Screen::Dcss
            && self
                .dcss_state
                .as_ref()
                .is_some_and(|state| !state.is_running())
        {
            self.leave_dcss();
            changed = true;
        }
        if self.screen != Screen::Brogue
            && self
                .brogue_state
                .as_ref()
                .is_some_and(|state| !state.is_running())
        {
            self.leave_brogue();
            changed = true;
        }
        if let Some(state) = self.usurper_state.as_mut() {
            state.tick();
        }
        if let Some(state) = self.dopewars_state.as_mut() {
            state.tick();
        }
        if let Some(state) = self.bashquest_state.as_mut() {
            state.tick();
        }
        if let Some(state) = self.zork_state.as_mut() {
            changed |= state.tick();
        }
        // Same reap as the roguelikes: a detached Zork game that ended
        // (quit, crash, idle shutdown) leaves only its menus behind.
        if self.screen != Screen::Zork
            && self
                .zork_state
                .as_ref()
                .is_some_and(|state| !state.is_running())
        {
            self.leave_zork();
            changed = true;
        }
        if let Some(state) = self.codekeep_state.as_mut() {
            state.tick();
        }
        if let Some(state) = self.greendragon_state.as_mut() {
            // Same off-screen drain rule as Lateania above.
            let greendragon_changed = state.tick();
            changed |= greendragon_changed && self.screen == Screen::GreenDragon;
        }
        if let Some(state) = self.darkroom_state.as_mut() {
            // The village keeps growing while the player is elsewhere on
            // late.sh, so this ticks off-screen too — it just doesn't dirty a
            // frame nobody is looking at.
            let darkroom_changed = state.tick();
            changed |= darkroom_changed && self.screen == Screen::Darkroom;
        }
        // The two native remakes are the doors that outlive a screen switch,
        // so they are the two that can be abandoned: a player who hopped away
        // and never came back would keep them on the backtick cycle and in the
        // hub's in-progress list for the rest of the session. Once the door
        // has gone `IDLE_WINDOW` without a touch, end the visit exactly as an
        // explicit leave does (settle, save, drop). Dark Room loses nothing by
        // it: the leave stamps `last_settled`, and re-joining later in the
        // same session credits the whole gap at once. Never while the door is
        // the open screen (sitting on it reading is not being away), and the
        // drop dirties the frame, because the hub pip and resume line would
        // otherwise linger until some unrelated repaint. An open door is
        // presence itself, so below the reaps the clock is stamped while the
        // door is the open screen: the deadline measures time away from the
        // door, and a keyless exit (a Ctrl+G lobby jump) must not inherit
        // half an hour banked while watching the village.
        if self.screen != Screen::Darkroom
            && self
                .darkroom_state
                .as_ref()
                .is_some_and(|state| state.idle_expired())
        {
            if let Some(state) = self.darkroom_state.as_mut() {
                state.save_on_leave();
            }
            self.leave_darkroom();
            changed = true;
        }
        if self.screen != Screen::GreenDragon
            && self
                .greendragon_state
                .as_ref()
                .is_some_and(|state| state.idle_expired())
        {
            if let Some(state) = self.greendragon_state.as_ref() {
                state.save_on_leave();
            }
            self.leave_greendragon();
            changed = true;
        }
        if self.screen == Screen::Darkroom
            && let Some(state) = self.darkroom_state.as_mut()
        {
            state.touch();
        }
        if self.screen == Screen::GreenDragon
            && let Some(state) = self.greendragon_state.as_mut()
        {
            state.touch();
        }
        // Door games are launched from the Games hub, so they return there when
        // they exit. Rebels flips out of Running the tick its proxy closes;
        // NetHack does the same but first holds a short input grace (so a dying
        // player's key-mashing can't fall through), so wait that out first.
        if self.screen == Screen::Rebels
            && self.rebels_state.as_ref().is_none_or(|s| !s.is_running())
        {
            self.set_screen(Screen::Games);
        }
        if self.screen == Screen::Nethack
            && self
                .nethack_state
                .as_ref()
                // `awaiting_handle` holds the screen through the arcade-name
                // lookup and claim prompt, which run before any game does.
                .is_none_or(|s| !s.is_running() && !s.in_exit_grace() && !s.awaiting_handle())
        {
            self.set_screen(Screen::Games);
        }
        if self.screen == Screen::Dcss
            && self
                .dcss_state
                .as_ref()
                // `awaiting_handle` holds the screen through the arcade-name
                // lookup and claim prompt, which run before any game does.
                .is_none_or(|s| !s.is_running() && !s.in_exit_grace() && !s.awaiting_handle())
        {
            self.set_screen(Screen::Games);
        }
        if self.screen == Screen::Brogue
            && self
                .brogue_state
                .as_ref()
                // `awaiting_handle` holds the screen through the arcade-name
                // lookup and claim prompt, which run before any game does.
                .is_none_or(|s| !s.is_running() && !s.in_exit_grace() && !s.awaiting_handle())
        {
            self.set_screen(Screen::Games);
        }
        if self.screen == Screen::Usurper
            && self
                .usurper_state
                .as_ref()
                // `awaiting_handle` holds the screen through the arcade-name
                // lookup and claim prompt, which run before any game does.
                .is_none_or(|s| !s.is_running() && !s.in_exit_grace() && !s.awaiting_handle())
        {
            self.set_screen(Screen::Games);
        }
        if self.screen == Screen::Dopewars
            && self
                .dopewars_state
                .as_ref()
                .is_none_or(|s| !s.is_running() && !s.in_exit_grace())
        {
            self.set_screen(Screen::Games);
        }
        if self.screen == Screen::Bashquest
            && self
                .bashquest_state
                .as_ref()
                // `awaiting_handle` holds the screen through the arcade-name
                // lookup and claim prompt, which run before any game does.
                .is_none_or(|s| !s.is_running() && !s.in_exit_grace() && !s.awaiting_handle())
        {
            self.set_screen(Screen::Games);
        }
        if self.screen == Screen::Codekeep
            && self.codekeep_state.as_ref().is_none_or(|s| !s.is_running())
        {
            self.set_screen(Screen::Games);
        }
        if let Some(balance) = self.house.client().and_then(|client| client.chip_balance())
            && balance != self.chip_balance
        {
            self.chip_balance = balance;
            changed = true;
        }

        // Drunk glow for chat author labels: copy out of the shared lobby
        // about once a second so renders read owned state, and re-reading
        // also lets the tint fade as the buzz decays. Username effects ride
        // the same cadence: one Arc clone of the flair directory, resolved
        // into paintable styles (which is also what steps shimmer at 1 Hz)
        // and expired at read.
        if one_hz {
            let drunk_levels = self.clubhouse.drunk_levels(chrono::Utc::now());
            if self.drunk_levels != drunk_levels {
                self.drunk_levels = drunk_levels;
                self.chat_ctx_epoch += 1;
            }
            if let Some(directory) = &self.flair_directory {
                let now = chrono::Utc::now();
                let phase = crate::app::common::username_effect::shimmer_phase(self.marquee_tick);
                let name_flair = crate::app::common::username_effect::resolve_all(
                    &crate::app::common::username_effect::snapshot(directory),
                    phase,
                    now,
                );
                if self.name_flair != name_flair {
                    self.name_flair = name_flair;
                    self.chat_ctx_epoch += 1;
                }
            }
            // A new headcount bucket lands once in five minutes; the pulse
            // tile reads the session's copy.
            if self.presence.refresh_history() {
                changed = true;
            }
            // Runner looks (the #deadchannel portraits) ride the same edge:
            // a pointer bump when the directory changed, and the chat rows
            // rebuild once for every portrait in view.
            if self.runner_looks_rx.has_changed().unwrap_or(false) {
                self.runner_looks = self.runner_looks_rx.borrow_and_update().clone();
                self.chat_ctx_epoch += 1;
                // Leaving #deadchannel on one session closes the undercity
                // for every session the runner has open, here and on every
                // other replica. This edge is the only place in the process
                // that can notice: the gate on `0` guards the descent, not
                // the standing there.
                if !self.is_runner() {
                    self.street.leave();
                }
                if self.screen == Screen::City && !self.is_runner() {
                    self.fight.close();
                    self.tailor.close();
                    self.poster.close();
                    self.guide.state.close();
                    self.set_screen(Screen::Clubhouse);
                    changed = true;
                }
                // The sheet mirror follows the standing: a runner re-reads
                // it (the edge fires on a level change too, per the
                // migration 202 trigger, so the frame HUD keeps up with a
                // fight on another session), and a leaver drops it so the
                // HUD stops reading a row that is gone.
                if self.is_runner() {
                    self.fight.reload();
                } else {
                    self.fight.drop_sheet();
                }
            }
            // The pot resolves on the same edge, and for the same reason:
            // the panel reads owned values, and only a change the viewer can
            // actually see (a new size, a minute off the countdown) marks the
            // frame dirty.
            if let Some(rx) = &mut self.pot_snapshot_rx {
                let snapshot = rx.borrow_and_update().clone();
                let pot_view = crate::app::pot::state::PotView::resolve(
                    &snapshot,
                    self.user_id,
                    chrono::Utc::now(),
                );
                if self.pot_view != pot_view {
                    self.pot_view = pot_view;
                    changed = true;
                }
            }
            // Presence reads on the same cadence, under one lock: renders
            // consume these owned values instead of locking `active_users`
            // per frame. The away set bumps the chat row epoch only when it
            // actually moves, or every second would invalidate every cached
            // chat row.
            if let Some(active_users) = &self.active_users {
                let (online_ids, away_user_ids, active_friends) = {
                    let roster = active_users.lock_recover();
                    (
                        crate::state::online_human_ids(&roster),
                        crate::app::common::away::away_user_ids(&roster),
                        self.chat.active_friends(&roster),
                    )
                };
                if online_ids.len() != self.online_count {
                    self.online_count = online_ids.len();
                    changed = true;
                }
                if crate::app::directory::input::presence_changed(self, online_ids) {
                    changed = true;
                }
                if away_user_ids != self.away_user_ids {
                    self.away_user_ids = away_user_ids;
                    self.chat_ctx_epoch += 1;
                    changed = true;
                }
                if active_friends != self.active_friends {
                    self.active_friends = active_friends;
                    changed = true;
                }
            }
            // Mentions load when asked for and after a stamp. A page showing
            // the `now` tile asks whenever the unread count moves, so a new
            // mention lands in its list.
            if self.home_shows_now() {
                let unread = self.chat.notifications.unread_count();
                if self.home_attention_listed_unread != Some(unread) {
                    self.chat.notifications.list();
                    self.home_attention_listed_unread = Some(unread);
                }
            }
            // The username directory swaps its Arc on every real change, so
            // pointer equality is the change signal for the row cache epoch.
            // Lives here (not in render) so a skipped frame cannot delay the
            // epoch bump that would schedule the repaint.
            let username_directory_snapshot = self
                .username_directory
                .as_ref()
                .map(crate::usernames::snapshot);
            let directory_changed =
                match (&username_directory_snapshot, &self.last_username_directory) {
                    (Some(current), Some(previous)) => !std::sync::Arc::ptr_eq(current, previous),
                    (None, None) => false,
                    _ => true,
                };
            if directory_changed {
                self.last_username_directory = username_directory_snapshot;
                self.chat_ctx_epoch += 1;
            }
            // The clock shows minutes; repaint on rollover.
            let clock = crate::app::common::time::clock_text(
                self.profile_state.profile().timezone.as_deref(),
            );
            if clock != self.last_clock {
                self.last_clock = clock;
                changed = true;
            }
        }

        // Leaderboard
        changed |= self
            .leaderboard_page
            .sync_month(chrono::Utc::now().date_naive());
        if let Some(rx) = &mut self.leaderboard_rx
            && rx.has_changed().unwrap_or(false)
        {
            changed = true;
            self.leaderboard = rx.borrow_and_update().clone();
            if let Some(&balance) = self.leaderboard.user_chips.get(&self.user_id)
                && self
                    .house
                    .client()
                    .is_none_or(|client| client.can_sync_external_chip_balance())
            {
                self.chip_balance = balance;
                if let Some(client) = self.house.client_mut() {
                    client.sync_external_chip_balance(balance);
                }
            }
        }

        let quest_tick = self.quest_state.tick();
        changed |= quest_tick.snapshot_changed;
        if let Some(banner) = quest_tick.banner {
            self.banner = Some(banner);
            changed = true;
        }

        let shop_tick = self.shop_state.tick();
        changed |= shop_tick.snapshot_changed;
        if let Some(banner) = shop_tick.banner {
            self.banner = Some(banner);
            changed = true;
        }

        // Active ultimates animate every tick; the expiry edge (active
        // before the retain, inactive after) still needs one frame to clear.
        let ultimate_was_active = self.ultimate_state.has_active_effect();
        self.ultimate_state.tick();
        changed |= ultimate_was_active || self.ultimate_state.has_active_effect();
        if shop_tick.snapshot_changed && self.shop_state.is_loaded() {
            let equipped_badge = self.shop_state.equipped_chat_badge();
            self.chat
                .set_chat_badge(self.user_id, equipped_badge.as_deref());
            self.aquarium_state.set_active_creatures(
                &self.shop_state.active_aquarium_creatures(),
                self.aquarium_care.fry_visible(),
                self.aquarium_care.sprout_visible(),
            );
            // A Bonsai Decay Shield purchase is picked up here, but the tree
            // has no in-session decay simulation to refresh, so it only
            // matters from the next login's elapsed-day catch-up onward.
            self.bonsai.tree.decay_protection = self.shop_state.active_bonsai_decay_protection();
            // An Aquarium Shield purchase takes effect at once: the fish
            // stop being hungry and the water clears on the next quarter edge.
            self.aquarium_care
                .refresh_shield(self.shop_state.active_aquarium_shield());
        }
        if shop_tick.snapshot_changed
            && self.shop_state.is_loaded()
            && self
                .house
                .client()
                .is_none_or(|client| client.can_sync_external_chip_balance())
        {
            self.chip_balance = self.shop_state.balance();
            let balance = self.chip_balance;
            if let Some(client) = self.house.client_mut() {
                client.sync_external_chip_balance(balance);
            }
        }

        // Pet: the mood is read from the session every tick (a mood change
        // or a step of the walk after the cursor always counts); the
        // stroll/blink/tail animation only pays frames on ticks where the
        // drawn box actually differs, and only while the last frame drew a
        // box at all (the frame slot is rewritten every render). Every
        // transition into visibility (screen switch, entitlements) dirties
        // a frame through its own path, which re-records the slot.
        let pet_frame = self.last_pet_frame.get();
        if let Some(at) = self.chat.last_own_send_at() {
            self.pet_state.note_spoke(at);
        }
        let utc_now = chrono::Utc::now();
        let pet_ticked = self.pet_state.tick(crate::app::pet::session::PetTick {
            wall_tick: self.marquee_tick,
            now: Instant::now(),
            ambient: crate::app::pet::session::Ambient {
                last_input: self.last_input_at,
                music_playing: self.music_playing(),
            },
            frame: pet_frame,
            cursor: self.last_mouse,
            out: self.pet_out(),
            today: utc_now.date_naive(),
            day_age: std::time::Duration::from_secs(u64::from(
                chrono::Timelike::num_seconds_from_midnight(&utc_now),
            )),
        });
        changed |= pet_ticked.changed;
        if let Some(banner) = pet_ticked.banner {
            self.banner = Some(banner);
            changed = true;
        }
        if let Some((room_id, action)) = pet_ticked.chat_action {
            self.chat.send_room_action(room_id, &action);
            changed = true;
        }
        if let Some(inputs) = pet_frame {
            changed |= anim_half
                && crate::app::pet::ui::frame_changed(
                    self.pet_state.body(),
                    inputs.neighbours,
                    self.pet_state.perch(),
                    self.pet_state.animation_ticks(),
                    inputs.travel,
                );
        }
        // The aquarium has no clock of its own: one step per quarter edge,
        // and only while a reef tile is actually up (the sim pauses
        // off-screen; the screen switch back forces its catch-up frame).
        // Hunger is the day's care read fresh each step, so the UTC
        // rollover sinks the fish without any event.
        self.aquarium_state.set_hungry(self.aquarium_care.hungry());
        // The full view closed (its own key, or any modal that took its
        // place): the reef goes back to the tile's size.
        if self.aquarium_bound_to_view != self.show_aquarium_modal {
            self.sync_aquarium_bounds();
            changed = true;
        }
        if anim_quarter && self.aquarium_visible() {
            self.aquarium_state.tick();
            changed = true;
        }
        // The ascii pieces (`app/ascii`) are pure functions of the shared
        // clock: a new frame on every edge of a drawn piece's cadence, the
        // half edge for the lively ones in dots, the quarter edge for the
        // lively ones in pixels, and the 1Hz edge for the slow.
        if one_hz {
            let now = Instant::now();
            let mut rng = rand::thread_rng();
            changed |= self.sync_screensaver(now, &mut rng);
            if self.on_home() {
                let tiles_changed = self.home.sync_playback(now, &mut rng);
                changed |= tiles_changed && self.screensaver().is_none();
            }
        }
        changed |= self.ascii_edge(anim_half, anim_quarter, one_hz);
        // The activity feed subscription survives the retired activity panel
        // for one job: edge-detecting a friend's arrivals — logging in, and
        // going live — for the banner + desktop notification. The public
        // feed itself ships to #lounge (activity/lounge).
        // The sprout events change the floor; the population is put back
        // once after the drain, outside the receiver's borrow.
        let mut refresh_floor = false;
        if let Some(rx) = &mut self.activity_feed_rx {
            while let Ok(event) = rx.try_recv() {
                // The bar out back's TV shows the last thing that happened.
                self.nightcap.note_activity(&event.username, &event.action);
                let Some(user_id) = event.user_id else {
                    continue;
                };
                let banner = match &event.kind {
                    ActivityKind::UserJoined => {
                        self.chat.note_friend_join(user_id, &event.username)
                    }
                    ActivityKind::WentLive { title, .. } => {
                        self.chat
                            .note_friend_went_live(user_id, &event.username, title.as_deref())
                    }
                    // The session's own daily win: paint the Arcade card now
                    // rather than on the next leaderboard pass, and tell the
                    // pet. Other players' wins fall through.
                    ActivityKind::GameWon {
                        game,
                        detail: Some(difficulty),
                        ..
                    } if user_id == self.user_id => {
                        if let Some(puzzle) = game.daily_puzzle() {
                            changed |= self.session_daily_wins.note_win(
                                event.occurred_at.date_naive(),
                                puzzle,
                                difficulty.clone(),
                            );
                        }
                        self.pet_state.note_win(Instant::now(), game.family());
                        None
                    }
                    // Any other win of the session's own, and any death: the
                    // pet's pride and sulk. Daily matches arrive through the
                    // daily state above, not here: the feed's `DailyResult`
                    // names only the winner of a win and one player of a
                    // draw, so it cannot tell pride from a draw or reach the
                    // loser at all.
                    ActivityKind::GameWon { game, .. }
                    | ActivityKind::GameScored { game, .. }
                    | ActivityKind::BossSlain { game, .. }
                        if user_id == self.user_id =>
                    {
                        self.pet_state.note_win(Instant::now(), game.family());
                        None
                    }
                    ActivityKind::GameLost { .. } if user_id == self.user_id => {
                        self.pet_state.note_loss(Instant::now());
                        None
                    }
                    // Same story for the tank: the DB gate said this
                    // session's feed was the first of the day.
                    ActivityKind::AquariumFed if user_id == self.user_id => {
                        Some(crate::app::common::primitives::Banner::success(&format!(
                            "Fed the tank (+{} chips)",
                            crate::app::hub::aquarium::svc::FEED_CHIP_BONUS
                        )))
                    }
                    // And for the pet: the first pet of the day paid.
                    ActivityKind::PetPetted if user_id == self.user_id => {
                        Some(crate::app::common::primitives::Banner::success(
                            &self.pet_state.petted_line(),
                        ))
                    }
                    // The streak's fry: the sim learns which species to draw
                    // small; the shop snapshot reload brings the new count.
                    ActivityKind::AquariumFryHatched { creature } if user_id == self.user_id => {
                        self.aquarium_care
                            .set_fry(creature.clone(), chrono::Utc::now().date_naive());
                        Some(crate::app::common::primitives::Banner::success(&format!(
                            "A {creature} fry hatched in the tank"
                        )))
                    }
                    // The streak came round with no room for a fry: said
                    // once, so a full tank never looks like a broken streak.
                    ActivityKind::AquariumFryNoRoom if user_id == self.user_id => {
                        Some(crate::app::common::primitives::Banner::info(&format!(
                            "Your streak hatched no fry: you already own {} fish",
                            late_core::models::marketplace::AQUARIUM_MAX_FISH
                        )))
                    }
                    // A second device of yours connecting settled a death.
                    ActivityKind::AquariumFishLost { creature } if user_id == self.user_id => {
                        Some(crate::app::common::primitives::Banner::error(&format!(
                            "Your {creature} starved while you were away"
                        )))
                    }
                    // The sprout clock, settled by a connect (this one's
                    // own news rides `initial_aquarium_care`; the same
                    // message twice is harmless) or a cut on any device.
                    // The floor is refreshed below with the population.
                    ActivityKind::AquariumSprouted { born } if user_id == self.user_id => {
                        self.aquarium_care.set_sprout(*born);
                        refresh_floor = true;
                        Some(crate::app::common::primitives::Banner::info(
                            "A sprout came up in your tank: cut it in /shop within the week, or leave it to root",
                        ))
                    }
                    ActivityKind::AquariumSproutRooted { creature } if user_id == self.user_id => {
                        self.aquarium_care.clear_sprout();
                        refresh_floor = true;
                        Some(crate::app::hub::aquarium::svc::sprout_fate_banner(
                            &crate::app::hub::aquarium::svc::SproutFate::Rooted {
                                creature: creature.clone(),
                            },
                        ))
                    }
                    ActivityKind::AquariumSproutWithered if user_id == self.user_id => {
                        self.aquarium_care.clear_sprout();
                        refresh_floor = true;
                        Some(crate::app::hub::aquarium::svc::sprout_fate_banner(
                            &crate::app::hub::aquarium::svc::SproutFate::Withered,
                        ))
                    }
                    ActivityKind::AquariumSproutCut if user_id == self.user_id => {
                        self.aquarium_care.clear_sprout();
                        refresh_floor = true;
                        None
                    }
                    // Everything else on the global feed is somebody else's
                    // business: this subscription only exists for the friend
                    // edges above, the session's own daily wins, and its
                    // own watering.
                    _ => None,
                };
                if let Some(b) = banner {
                    self.banner = Some(b);
                    changed = true;
                }
            }
        }
        if refresh_floor {
            self.refresh_aquarium_population();
            changed = true;
        }

        // Ambient equalizer + bonsai sway: both are stateless, derived from
        // the wall clock at draw time (viz::render_eq, the bonsai sway sines),
        // so there is nothing to advance here: the anim_half edge itself is
        // the change, paid only while a surface showing them is visible (the
        // modals sway; a rice page pays it while it draws a music, visualizer or
        // bonsai tile, so a rail and a chat alone settle). Deliberately NOT
        // narrowed to sessions whose eq is actually animating: the bonsai
        // sway holds this edge on its own. An unpaired session repaints a
        // static eq strip, which the frame diff then drops.
        changed |= anim_half
            && (self.show_bonsai_modal || (self.on_home() && self.home.paints_on_half_edge()));

        // Home's marquees: track rows and the friends row scroll while their
        // text overflows. The marquee moves at most once per
        // MARQUEE_STEP_TICKS and every transition lands on a multiple of it,
        // so only those boundary ticks need a frame.
        if self.marquee_tick / crate::app::common::marquee::MARQUEE_STEP_TICKS
            != prev_marquee_tick / crate::app::common::marquee::MARQUEE_STEP_TICKS
            && self.on_home()
        {
            let selected_radio_station = self.selected_radio_station;
            let radio_now_playing = self.station_now_playing(selected_radio_station);
            let queue = self.audio.queue_snapshot();
            let inputs = crate::app::common::music_dock::HomeMarqueeInputs {
                presence_visible: self.home.shows(crate::app::zen::state::TileKind::Presence),
                music_visible: self.home.shows(crate::app::zen::state::TileKind::Music),
                active_friends: &self.active_friends,
                radio_now_playing: radio_now_playing.as_deref(),
                selected_station: selected_radio_station,
                source: self.paired_source,
                queue: &queue,
            };
            changed |= crate::app::common::music_dock::home_marquee_scrolling(&inputs);
        }
        // Now-playing metadata changes repaint even between marquee steps.
        changed |= self
            .now_playing_rx
            .as_ref()
            .is_some_and(|rx| rx.has_changed().unwrap_or(false));
        changed |= self
            .radio_meta_rx
            .as_ref()
            .is_some_and(|rx| rx.has_changed().unwrap_or(false));

        // Expired banners need one final frame to clear, then stay quiet.
        if self
            .banner
            .as_ref()
            .is_some_and(|banner| !banner.is_active())
        {
            self.banner = None;
            changed = true;
        }

        // Most overlays are static between input and the async results their
        // tick paths already report (settings, hub, profile, poll, icon
        // picker, booth, room search, bonsai modals). The remaining coarse
        // spots each carry a reason:
        // - The lobby modal reads live table occupancy from the registry at
        //   draw time; a 1Hz cadence keeps those counts moving.
        // - The ultimate modal's cooldown label is minute-granularity and
        //   rides the per-minute global frame; only the running -> ready
        //   flip pays a one-shot frame here.
        // - The profile modal's live reef steps here on the half-rate edge
        //   (step_reef); draw only paints it.
        // The image modal's Sixel fetch keys off the capacity recorded by
        // the draw that opened or resized the modal (both input-forced
        // frames), so requesting here needs no frames of its own; the
        // fetch completion reports through poll_terminal_images above.
        self.chat
            .request_image_modal_terminal_image(self.terminal_image_protocol());
        changed |= self.show_lobby_modal && one_hz;
        let ultimate_cooldown_running = self.ultimate_state.has_cooldown_running();
        changed |= self.show_ultimate_modal
            && self.ultimate_cooldown_was_running
            && !ultimate_cooldown_running;
        self.ultimate_cooldown_was_running = ultimate_cooldown_running;
        if self.show_profile_modal && anim_quarter {
            changed |= self.profile_modal_state.step_reef();
        }
        // The profile's bonsai sways like Home's.
        changed |=
            self.show_profile_modal && anim_half && self.profile_modal_state.bonsai().is_some();

        // Daily boards are event-driven (daily_tick, chat, input); the 1Hz
        // cadence keeps the move-deadline clock honest while on screen.
        changed |= self.screen == Screen::DailyMatch && one_hz;

        // Outputs that only ship during a render: queued terminal commands,
        // a pending OSC 52 clipboard write, and desktop notifications.
        changed |= !self.pending_terminal_commands.is_empty()
            || self.pending_clipboard.is_some()
            || self.notify_outbox.has_pending();

        // Anything that bumped a row-cache epoch or switched screens this
        // tick changed the frame, wherever it happened.
        changed |= self.chat.context_epoch() != chat_context_epoch_before;
        changed |= self.chat_ctx_epoch != chat_ctx_epoch_before;
        changed |= self.screen != screen_before;

        changed
    }

    /// How long the render loop should sleep before the next world tick.
    /// Three tiers, prove-clean's cadence twin: anything that might animate
    /// soon returns the hot tick, since an over-eager wake costs a cheap
    /// clean tick, never a frame. Input, resize, and push wakes
    /// (RenderSignal) interrupt the sleep regardless.
    pub fn wake_hint(&self) -> Duration {
        // The screensaver covers everything else, so nothing under it earns
        // a faster tier, and the pointer moving over it never wakes it hot.
        // A slow piece rides the idle floor's 1Hz edge (a frame every one
        // or every few of them; a repaint between frames diffs to nothing).
        if let Some(piece) = self.screensaver() {
            return match crate::app::ascii::piece::cadence(piece) {
                crate::app::ascii::piece::Cadence::Half => ANIM_HALF_TICK,
                crate::app::ascii::piece::Cadence::Quarter => ANIM_QUARTER_TICK,
                crate::app::ascii::piece::Cadence::Slow { .. } => IDLE_TICK,
            };
        }
        let hot = self.show_splash
            || self.haunt.breakthrough_playing()
            || self.last_input_at.elapsed() < POST_INPUT_HOT_WINDOW
            || self.ultimate_state.has_active_effect()
            || self.screen == Screen::HouseTable
            || (self.screen == Screen::Arcade && self.arcade.is_playing_game)
            // A pool shot is the daily board's only animation: while one is
            // rolling it wants the same 15fps as a live table, and the moment
            // it settles the board goes back to being event-driven.
            || (self.screen == Screen::DailyMatch && self.daily.pool_is_animating());
        if hot {
            return HOT_TICK;
        }
        // Slower tiers match the frame edges their surfaces paint on. The
        // pet's clocks are wall-synced (PetState::tick takes marquee_tick),
        // so the pet box rides the half tier it paints on. The
        // bonsai care modal and the profile's bonsai sway on this edge. A
        // music or visualizer tile paints its eq on that edge too; left
        // to the aquarium's quarter tier it drops to ~3.8fps. A drawn ascii
        // tile in dots plays its frames on this edge too; one in pixels
        // rides the quarter tier below. Nobody at the keys means nobody
        // watching closely, so an idle terminal takes the quarter tier here:
        // these draws are most of the CPU and most sessions are idle. Only
        // the frame rate moves: everything here is timed by the wall clock.
        if self.screen == Screen::Clubhouse
            || self.screen == Screen::City
            || crate::app::door::hub::state::animates(self)
            || crate::app::deadchannel::lounge::svc::animates(self)
            || (self.on_home() && self.home.paints_on_half_edge())
            || self.lively_ascii_visible()
            || self.last_pet_frame.get().is_some()
            || self.spar_cards.modal().is_some()
            || self.show_bonsai_modal
            || (self.show_profile_modal && self.profile_modal_state.bonsai().is_some())
        {
            return match self.attention_presence() {
                crate::metrics::Presence::Active => ANIM_HALF_TICK,
                crate::metrics::Presence::Idle => ANIM_QUARTER_TICK,
            };
        }
        if self.aquarium_visible()
            || (self.show_profile_modal && self.profile_modal_state.aquarium_animating())
            || self.quarter_ascii_visible()
        {
            return ANIM_QUARTER_TICK;
        }
        IDLE_TICK
    }

    /// The ascii pieces on screen: the away screensaver's, or Home's ascii
    /// tiles'.
    fn visible_pieces(&self) -> Vec<late_core::models::user::AsciiPiece> {
        match (self.screensaver(), self.screen) {
            (Some(piece), _) => vec![piece],
            (None, Screen::Dashboard) => self.home.pieces(),
            (None, _) => Vec::new(),
        }
    }

    /// Whether a piece on screen plays a new frame on this tick: the lively
    /// ones on the half edge in dots and the quarter edge in pixels, the
    /// slow ones on the 1Hz edge.
    fn ascii_edge(&self, anim_half: bool, anim_quarter: bool, one_hz: bool) -> bool {
        use crate::app::ascii::piece::{Cadence, cadence};
        self.visible_pieces()
            .into_iter()
            .any(|piece| match cadence(piece) {
                Cadence::Half => anim_half,
                Cadence::Quarter => anim_quarter,
                Cadence::Slow { .. } => one_hz,
            })
    }

    /// Whether a piece on screen plays at the half tier, which earns it.
    /// A slow piece asks for nothing: the idle floor already carries the
    /// 1Hz edge it plays on.
    fn lively_ascii_visible(&self) -> bool {
        use crate::app::ascii::piece::{Cadence, cadence};
        self.visible_pieces()
            .into_iter()
            .any(|piece| cadence(piece) == Cadence::Half)
    }

    /// Whether a piece on screen plays at the quarter tier: a lively piece
    /// in pixels.
    fn quarter_ascii_visible(&self) -> bool {
        use crate::app::ascii::piece::{Cadence, cadence};
        self.visible_pieces()
            .into_iter()
            .any(|piece| cadence(piece) == Cadence::Quarter)
    }

    /// Whether the reef is actually on screen: the full view is up, or
    /// Home draws it in a reef-form aquarium tile, and no other page draws
    /// it at all. Shared by the
    /// sim's step gate in tick() and the wake cadence, so an aquarium owner
    /// browsing other screens pays no fish frames.
    fn aquarium_visible(&self) -> bool {
        self.show_aquarium_modal || self.reef_tile_inner().is_some()
    }

    /// A paired client is playing and unmuted: the same reading a music
    /// tile's equalizer paints as moving (`EqState::Live` or `Ambient`),
    /// handed to the pet.
    fn music_playing(&self) -> bool {
        match self.paired_client_state() {
            None => false,
            Some(client) => !client.muted,
        }
    }

    fn inline_image_render_settings(&self) -> InlineImageRenderSettings {
        InlineImageRenderSettings {
            symbol_mode: self.inline_image_symbol_mode,
            background_rgb: self.inline_image_background_rgb(),
        }
    }

    fn inline_image_background_rgb(&self) -> Option<u32> {
        let (enabled, theme_id) = if self.show_settings {
            (
                self.settings_modal_state.draft().enable_background_color,
                self.settings_modal_state
                    .draft()
                    .theme_id
                    .as_deref()
                    .unwrap_or_else(|| self.profile_state.theme_id()),
            )
        } else {
            (
                self.profile_state.profile().enable_background_color,
                self.profile_state.theme_id(),
            )
        };
        enabled.then(|| packed_rgb(theme::preview_for_id(theme_id).bg_canvas))
    }
}

impl App {
    /// Add the seconds since the last mark to the screen and place in front
    /// of the user, and count a visit when either moved since the last edge.
    /// Rides the 1Hz edge; a screen switched mid-second lands on the new
    /// screen, and a place held under a second may never count as a visit.
    fn record_attention(&mut self) {
        let now = Instant::now();
        let seconds = now.duration_since(self.attention_mark).as_secs_f64();
        self.attention_mark = now;
        let place = self.attention_place();
        let tenure = self.tenure();
        let spot = Some((self.screen, place));
        if self.attention_spot != spot {
            self.attention_spot = spot;
            crate::metrics::record_place_visit(self.screen, place, tenure);
        }
        let presence = self.attention_presence();
        crate::metrics::record_attention(self.screen, place, presence, tenure, seconds);
        // The pet's door treat counts the same seconds: keys landing, in a
        // door.
        match presence {
            crate::metrics::Presence::Active => {
                self.pet_state.note_active_seconds(self.screen, seconds);
            }
            crate::metrics::Presence::Idle => {}
        }
    }

    /// How old the account behind this session is right now, for the
    /// counters that split newcomers from regulars.
    pub(crate) fn tenure(&self) -> crate::metrics::Tenure {
        crate::metrics::Tenure::of(self.account_created, chrono::Utc::now())
    }

    /// Whether a key landed within [`ATTENTION_ACTIVE_WINDOW`], or the
    /// terminal is only left open.
    pub(crate) fn attention_presence(&self) -> crate::metrics::Presence {
        match self.last_active_at.elapsed() < ATTENTION_ACTIVE_WINDOW {
            true => crate::metrics::Presence::Active,
            false => crate::metrics::Presence::Idle,
        }
    }

    /// Where inside the current screen the user is, for the screens that
    /// hold more than one place.
    pub(crate) fn attention_place(&self) -> Place {
        match self.screen {
            Screen::Dashboard => match self.chat.home_room() {
                Some(room) => Place::Home(room),
                None => Place::Whole,
            },
            Screen::Arcade => match (self.arcade.is_playing_game, self.arcade.game_selection) {
                (false, _) => Place::Whole,
                (true, LobbyCard::Field) => Place::Minefield,
                (true, LobbyCard::Game(game)) => {
                    Place::Game(crate::app::arcade::ui::game_for_selection(game))
                }
            },
            Screen::HouseTable => match self.house.client() {
                Some(client) => Place::Game(crate::app::lobby::house::registry::activity_game_for(
                    client.table(),
                )),
                None => Place::Whole,
            },
            Screen::Profiles => match self.directory_state.shelf() {
                Shelf::Map => Place::MapShelf,
                Shelf::Profiles => Place::PeopleShelf,
                Shelf::Jobs => Place::JobsShelf,
            },
            Screen::Artboard => match &self.dartboard_state {
                None => Place::Whole,
                Some(state) => match state.gallery().shows_gallery_pane() {
                    true => Place::ArtboardGallery,
                    false => Place::ArtboardCanvas,
                },
            },
            Screen::Games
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
            | Screen::Leaderboard
            | Screen::Calendars
            | Screen::Clubhouse
            | Screen::Nightcap
            | Screen::City
            | Screen::DailyMatch
            | Screen::Realm
            | Screen::Scratchpad => Place::Whole,
        }
    }
}

fn packed_rgb(color: ratatui::style::Color) -> u32 {
    let hex = theme::color_to_hex(color);
    u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0)
}
