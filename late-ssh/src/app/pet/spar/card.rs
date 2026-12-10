//! Session-side mirror of `#lounge` pet spar cards and the interactive
//! replay/live modal, modelled after `artboard::gallery::card::state`.
//!
//! Live cards step forward once per `BEAT_SECS` (3s) on wall clock, so
//! `tick()` reports `cards_changed = true` only when a live card advances a
//! beat — keeping `ChatRowsCache` and SSH bandwidth quiet between beats.

use std::collections::HashMap;
use std::time::Instant;

use chrono::{DateTime, Utc};
use late_core::models::pet_spar::SparRecord;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::app::pet::spar::state::BEAT_SECS;
use crate::app::pet::spar::svc::{
    SparCard, SparCards, SparCheerResult, SparService, SparStartOutcome,
};

/// One open spar modal over whatever page is up.
pub(crate) struct SparModal {
    pub(crate) card: SparCard,
    /// Wall instant when playback in this modal began (re-seeded by `r` replay).
    pub(crate) playback_started: Instant,
    /// True when opened while live in chat (mirrors live beats); false or
    /// after `r` plays from beat 0 at a snappy 2s/beat pace.
    pub(crate) replay_mode: bool,
    pub(crate) notice: Option<String>,
    pub(crate) cheering: bool,
    results_tx: mpsc::UnboundedSender<SparCheerResult>,
    results_rx: mpsc::UnboundedReceiver<SparCheerResult>,
}

impl SparModal {
    /// How many beats to show in this modal right now.
    pub(crate) fn shown_beats(&self, now_utc: DateTime<Utc>) -> usize {
        if self.replay_mode {
            let secs = self.playback_started.elapsed().as_secs() as usize;
            // Snappy 2s per beat in replay mode, starting immediately on beat 1.
            (secs / 2 + 1).min(self.card.replay.beats.len())
        } else {
            self.card.replay.shown_beats(self.card.created, now_utc)
        }
    }

    pub(crate) fn restart_replay(&mut self) {
        self.replay_mode = true;
        self.playback_started = Instant::now();
        self.notice = Some("Replaying spar...".to_string());
    }
}

/// What a session tick observed on spar state.
#[derive(Debug, Default)]
pub(crate) struct SparTick {
    /// The set of cards or a live card's beat changed: chat rows should redraw.
    pub(crate) cards_changed: bool,
    /// The open modal updated (new beat or cheer reply).
    pub(crate) modal_changed: bool,
    /// A spar start request settled (for banners / auto-opening).
    pub(crate) started: Option<SparStartOutcome>,
}

pub(crate) struct SparCardState {
    service: SparService,
    viewer_id: Uuid,
    cards_rx: watch::Receiver<SparCards>,
    cards: SparCards,
    /// Last rendered beat count per currently-live card, so we only bump chat
    /// rows when a beat actually advances.
    live_steps: HashMap<Uuid, usize>,
    modal: Option<SparModal>,
    start_tx: mpsc::UnboundedSender<SparStartOutcome>,
    start_rx: mpsc::UnboundedReceiver<SparStartOutcome>,
    record_tx: mpsc::UnboundedSender<SparRecord>,
    record_rx: mpsc::UnboundedReceiver<SparRecord>,
    pub(crate) record: SparRecord,
    pub(crate) pending_challenge: Option<String>,
}

impl SparCardState {
    pub(crate) fn new(service: SparService, viewer_id: Uuid) -> Self {
        let cards_rx = service.subscribe_cards();
        let cards = cards_rx.borrow().clone();
        let (start_tx, start_rx) = mpsc::unbounded_channel();
        let (record_tx, record_rx) = mpsc::unbounded_channel();
        service.record_task(viewer_id, record_tx.clone());
        Self {
            service,
            viewer_id,
            cards_rx,
            cards,
            live_steps: HashMap::new(),
            modal: None,
            start_tx,
            start_rx,
            record_tx,
            record_rx,
            record: SparRecord::default(),
            pending_challenge: None,
        }
    }

    pub(crate) fn cards(&self) -> &HashMap<Uuid, SparCard> {
        &self.cards
    }

    pub(crate) fn card(&self, message_id: Uuid) -> Option<&SparCard> {
        self.cards.get(&message_id)
    }

    pub(crate) fn modal(&self) -> Option<&SparModal> {
        self.modal.as_ref()
    }

    pub(crate) fn modal_mut(&mut self) -> Option<&mut SparModal> {
        self.modal.as_mut()
    }

    pub(crate) fn refresh_record(&self) {
        self.service
            .record_task(self.viewer_id, self.record_tx.clone());
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start_spar(
        &self,
        room_id: Uuid,
        challenger_username: String,
        target_username: String,
        challenger_tipsy: bool,
        defender_tipsy: bool,
    ) {
        self.service.start_spar_task(
            room_id,
            self.viewer_id,
            challenger_username,
            target_username,
            challenger_tipsy,
            defender_tipsy,
            self.start_tx.clone(),
        );
    }

    pub(crate) fn open(&mut self, message_id: Uuid) -> bool {
        let Some(card) = self.cards.get(&message_id).cloned() else {
            return false;
        };
        let now = Utc::now();
        let is_live = card.replay.is_live(card.created, now);
        let (results_tx, results_rx) = mpsc::unbounded_channel();
        self.modal = Some(SparModal {
            card,
            playback_started: Instant::now(),
            replay_mode: !is_live,
            notice: None,
            cheering: false,
            results_tx,
            results_rx,
        });
        true
    }

    pub(crate) fn close(&mut self) {
        self.modal = None;
    }

    pub(crate) fn cheer(&mut self) {
        let Some(modal) = self.modal.as_mut() else {
            return;
        };
        if modal.cheering {
            return;
        }
        modal.cheering = true;
        self.service
            .cheer_task(modal.card.id, self.viewer_id, modal.results_tx.clone());
    }

    pub(crate) fn replay(&mut self) {
        if let Some(modal) = self.modal.as_mut() {
            modal.restart_replay();
        }
    }

    pub(crate) fn tick(&mut self, now_utc: DateTime<Utc>) -> SparTick {
        let mut tick = SparTick::default();

        if self.cards_rx.has_changed().unwrap_or(false) {
            self.cards = self.cards_rx.borrow_and_update().clone();
            tick.cards_changed = true;
            if let Some(modal) = self.modal.as_mut()
                && let Some(updated) = self.cards.get(&modal.card.message_id)
                && modal.card.cheers != updated.cheers
            {
                modal.card.cheers = updated.cheers;
                tick.modal_changed = true;
            }
        }

        // Advance any currently-live spar cards on wall clock (every BEAT_SECS).
        let mut next_live = HashMap::new();
        for (msg_id, card) in self.cards.iter() {
            let shown = card.replay.shown_beats(card.created, now_utc);
            let total = card.replay.beats.len();
            let recently_ended =
                (now_utc - card.created).num_seconds() <= BEAT_SECS * (total as i64 + 2);
            if shown < total || recently_ended {
                next_live.insert(*msg_id, shown);
                if self.live_steps.get(msg_id).copied() != Some(shown) {
                    tick.cards_changed = true;
                }
            }
        }
        self.live_steps = next_live;

        while let Ok(outcome) = self.start_rx.try_recv() {
            if matches!(outcome, SparStartOutcome::Started { .. }) {
                self.refresh_record();
            }
            tick.started = Some(outcome);
        }

        while let Ok(record) = self.record_rx.try_recv() {
            self.record = record;
        }

        if let Some(modal) = self.modal.as_mut() {
            while let Ok(result) = modal.results_rx.try_recv() {
                tick.modal_changed = true;
                modal.cheering = false;
                match result {
                    SparCheerResult::Cheered { spar_id, cheers } if spar_id == modal.card.id => {
                        modal.card.cheers = cheers;
                        modal.notice = Some("You cheered the pets! ♥".to_string());
                    }
                    SparCheerResult::AlreadyCheered { spar_id, cheers }
                        if spar_id == modal.card.id =>
                    {
                        modal.card.cheers = cheers;
                        modal.notice = Some("You already cheered this spar.".to_string());
                    }
                    SparCheerResult::NotFound => {
                        modal.notice = Some("This spar is no longer available.".to_string());
                    }
                    SparCheerResult::Failed => {
                        modal.notice = Some("Could not cheer right now.".to_string());
                    }
                    _ => {}
                }
            }
        }

        tick
    }
}
