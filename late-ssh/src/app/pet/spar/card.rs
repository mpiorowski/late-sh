//! Session-side mirror of pet spar cards, modelled after
//! `artboard::gallery::card::state`.
//!
//! A card moves on wall clock: a weigh-in, then one beat per `BEAT_SECS`.
//! `tick()` reports `cards_changed = true` only when a card's coarse phase
//! moves, keeping `ChatRowsCache` and SSH bandwidth quiet in between.
//!
//! A settled card can be played again where it hangs, for this session
//! only: the session shows that card with its clock started over.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use late_core::models::pet::SparStyle;
use late_core::models::pet_spar::{CornerOutcome, SparCorner, SparStake};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::app::common::primitives::{Banner, thousands};
use crate::app::pet::spar::state::{
    CHEER_PERCENT, CHEER_PERCENT_CAP, PAYOUT_TIMES, Phase, STAKE_CHIPS, Scene, WEIGH_IN_SECS,
    cheer_percent, counter_of, favored, read_by,
};
use crate::app::pet::spar::svc::{
    SparCard, SparCards, SparCornerResult, SparService, SparSheet, SparStartOutcome, SparTarget,
};

/// What a session tick observed on spar state.
#[derive(Default)]
pub(crate) struct SparTick {
    /// The set of cards or a card's phase changed: chat rows should redraw.
    pub(crate) cards_changed: bool,
    /// What this session's owner is told: how a `/spar` they sent settled,
    /// the style they stored, the answer to a pick of a side.
    pub(crate) banner: Option<Banner>,
}

pub(crate) struct SparCardState {
    service: SparService,
    viewer_id: Uuid,
    cards_rx: watch::Receiver<SparCards>,
    /// The cards as every session has them.
    house: SparCards,
    /// The cards as this session draws them: `house`, with each one it is
    /// playing again on the clock of that replay.
    shown: SparCards,
    /// When the clock of each card being played again started, by message.
    replays: HashMap<Uuid, DateTime<Utc>>,
    /// The coarse phase last drawn for each card that is not settled, so
    /// chat rows are bumped only when one moves.
    unsettled: HashMap<Uuid, Phase>,
    start_tx: mpsc::UnboundedSender<SparStartOutcome>,
    start_rx: mpsc::UnboundedReceiver<SparStartOutcome>,
    sheet_tx: mpsc::UnboundedSender<SparSheet>,
    sheet_rx: mpsc::UnboundedReceiver<SparSheet>,
    style_tx: mpsc::UnboundedSender<SparSheet>,
    style_rx: mpsc::UnboundedReceiver<SparSheet>,
    /// The card a pick of a side is out for and unanswered, by message.
    picking: Option<Uuid>,
    side_tx: mpsc::UnboundedSender<SparCornerResult>,
    side_rx: mpsc::UnboundedReceiver<SparCornerResult>,
    /// The owner's record and style, once read.
    sheet: Option<SparSheet>,
}

impl SparCardState {
    pub(crate) fn new(service: SparService, viewer_id: Uuid) -> Self {
        let cards_rx = service.subscribe_cards();
        let house = cards_rx.borrow().clone();
        let (start_tx, start_rx) = mpsc::unbounded_channel();
        let (sheet_tx, sheet_rx) = mpsc::unbounded_channel();
        let (style_tx, style_rx) = mpsc::unbounded_channel();
        let (side_tx, side_rx) = mpsc::unbounded_channel();
        service.sheet_task(viewer_id, sheet_tx.clone());
        Self {
            service,
            viewer_id,
            cards_rx,
            shown: house.clone(),
            house,
            replays: HashMap::new(),
            unsettled: HashMap::new(),
            start_tx,
            start_rx,
            sheet_tx,
            sheet_rx,
            style_tx,
            style_rx,
            picking: None,
            side_tx,
            side_rx,
            sheet: None,
        }
    }

    /// The cards as this session draws them.
    pub(crate) fn cards(&self) -> &HashMap<Uuid, SparCard> {
        &self.shown
    }

    pub(crate) fn card(&self, message_id: Uuid) -> Option<&SparCard> {
        self.shown.get(&message_id)
    }

    /// The owner's record and style, once read.
    pub(crate) fn sheet(&self) -> Option<SparSheet> {
        self.sheet
    }

    pub(crate) fn start_spar(&self, challenger_username: String, target: SparTarget) {
        self.service.start_spar_task(
            self.viewer_id,
            challenger_username,
            target,
            self.start_tx.clone(),
        );
    }

    pub(crate) fn set_style(&self, style: SparStyle) {
        self.service
            .set_style_task(self.viewer_id, style, self.style_tx.clone());
    }

    /// Back the pet in `corner` of the bout on `message_id`'s card, while
    /// its weigh-in lasts. The service is the judge of that; what the card
    /// already says is answered here and saves the trip. `None` when the
    /// message is no spar card.
    pub(crate) fn pick_side(
        &mut self,
        message_id: Uuid,
        corner: SparCorner,
        now_utc: DateTime<Utc>,
    ) -> Option<Banner> {
        let card = self.house.get(&message_id)?;
        if card.challenger_id == self.viewer_id || card.defender_id == self.viewer_id {
            return Some(Banner::error(OWN_SPAR));
        }
        match card.scene(now_utc) {
            Scene::WeighIn { .. } => {
                if self.picking.is_none() {
                    self.picking = Some(message_id);
                    self.service.pick_corner_task(
                        card.id,
                        self.viewer_id,
                        corner,
                        self.side_tx.clone(),
                    );
                }
                None
            }
            Scene::Live { .. } | Scene::Settled { .. } => Some(Banner::error(SIDES_PICKED)),
        }
    }

    /// Enter on `message_id`'s card: play a bout the house has seen end
    /// again from its first beat, for this session. `None` when the message
    /// is no spar card, else what to say.
    pub(crate) fn replay(&mut self, message_id: Uuid, now_utc: DateTime<Utc>) -> Option<Banner> {
        let card = self.house.get(&message_id)?;
        Some(match card.scene(now_utc) {
            Scene::WeighIn { .. } => {
                match card.challenger_id == self.viewer_id || card.defender_id == self.viewer_id {
                    true => Banner::success(OWN_SPAR),
                    false => Banner::success(&format!(
                        "1 backs {}, 2 backs {} for {} chips: {} back if your pet wins, your stake back on a draw. Each backer: +{CHEER_PERCENT}% for their pet to win a tied beat.",
                        card.bout.fighter(SparCorner::Challenger).name,
                        card.bout.fighter(SparCorner::Defender).name,
                        thousands(STAKE_CHIPS),
                        thousands(STAKE_CHIPS * PAYOUT_TIMES)
                    )),
                }
            }
            Scene::Live { .. } => Banner::success("Still going: a replay waits for the end."),
            Scene::Settled { .. } => {
                self.replays.insert(
                    message_id,
                    now_utc - chrono::Duration::seconds(WEIGH_IN_SECS),
                );
                self.show();
                Banner::success("Playing it again.")
            }
        })
    }

    /// Rebuild `shown` from `house` and the replays under way.
    fn show(&mut self) {
        self.replays
            .retain(|message_id, _| self.house.contains_key(message_id));
        if self.replays.is_empty() {
            self.shown = self.house.clone();
            return;
        }
        let mut shown = (*self.house).clone();
        for (message_id, started) in &self.replays {
            if let Some(card) = shown.get_mut(message_id) {
                card.created = *started;
            }
        }
        self.shown = Arc::new(shown);
    }

    pub(crate) fn tick(&mut self, now_utc: DateTime<Utc>) -> SparTick {
        let mut tick = SparTick::default();

        if self.cards_rx.has_changed().unwrap_or(false) {
            self.house = self.cards_rx.borrow_and_update().clone();
            self.show();
            tick.cards_changed = true;
        }

        // Move every card that is not settled along its clock.
        let mut unsettled = HashMap::new();
        let mut sheet_moved = false;
        let mut replays_over = Vec::new();
        for (message_id, card) in self.shown.iter() {
            let phase = card.scene(now_utc).coarse().phase();
            match phase {
                Phase::WeighIn { .. } | Phase::Live { .. } => {
                    if self.unsettled.get(message_id) != Some(&phase) {
                        tick.cards_changed = true;
                    }
                    unsettled.insert(*message_id, phase);
                }
                Phase::Settled => {
                    if !self.unsettled.contains_key(message_id) {
                        continue;
                    }
                    tick.cards_changed = true;
                    match self.replays.contains_key(message_id) {
                        true => replays_over.push(*message_id),
                        false => {
                            // A rug nobody held may have been the viewer's,
                            // their pet put away: its bout takes it off
                            // their sheet.
                            sheet_moved |= card.challenger_id == self.viewer_id
                                || card.defender_id == self.viewer_id
                                || match card.stake {
                                    SparStake::Claim => true,
                                    SparStake::Friendly | SparStake::Title => false,
                                };
                        }
                    }
                }
            }
        }
        self.unsettled = unsettled;
        if !replays_over.is_empty() {
            for message_id in replays_over {
                self.replays.remove(&message_id);
            }
            self.show();
        }
        // The sheet moves when the house has seen the result, not before.
        if sheet_moved {
            self.service
                .sheet_task(self.viewer_id, self.sheet_tx.clone());
        }

        while let Ok(outcome) = self.start_rx.try_recv() {
            tick.banner = Some(start_banner(&outcome));
        }

        while let Ok(sheet) = self.sheet_rx.try_recv() {
            self.sheet = Some(sheet);
        }
        while let Ok(sheet) = self.style_rx.try_recv() {
            self.sheet = Some(sheet);
            tick.banner = Some(style_banner(sheet.style));
        }

        while let Ok(result) = self.side_rx.try_recv() {
            let card = self
                .picking
                .take()
                .and_then(|message_id| self.house.get(&message_id));
            tick.banner = Some(side_banner(card, self.viewer_id, result));
        }

        tick
    }
}

/// The banner for a `/spar` that settled.
fn start_banner(outcome: &SparStartOutcome) -> Banner {
    match outcome {
        SparStartOutcome::Started {
            card,
            settled_restless,
        } => {
            let mut note = format!(
                "⚔ {} vs {} in #lounge: first beat in {WEIGH_IN_SECS}s",
                card.bout.fighter(SparCorner::Challenger).name,
                card.bout.fighter(SparCorner::Defender).name
            );
            match card.challenger_stake {
                0 => {}
                stake => note.push_str(&format!(
                    " · {} chips on your pet, {} if it takes the rug",
                    thousands(stake),
                    thousands(stake * PAYOUT_TIMES)
                )),
            }
            if *settled_restless {
                note.push_str(" · settled restlessness");
            }
            Banner::success(&note)
        }
        SparStartOutcome::Refused(refusal) => Banner::error(&refusal.message()),
        SparStartOutcome::Failed => Banner::error("Could not start pet spar right now."),
    }
}

/// The banner for a stored `/spar style`: what the pet favors now, and the
/// style that reads it.
fn style_banner(style: SparStyle) -> Banner {
    Banner::success(&format!(
        "Your pet fights {} now: it favors the {}. Strong against {} pets, weak against {} ones.",
        style.as_str(),
        favored(style).label(),
        read_by(style).as_str(),
        counter_of(style).as_str()
    ))
}

const OWN_SPAR: &str = "Your pet is in this one: you are on its side.";
const SIDES_PICKED: &str = "The weigh-in is over: sides are picked.";
const SPAR_GONE: &str = "This spar is no longer available.";

/// What `viewer_id`'s pick of a side on `card` came to. A pick that landed
/// says what the corner is worth with them in it, whether or not the card
/// has heard of the pick yet.
fn side_banner(card: Option<&SparCard>, viewer_id: Uuid, result: SparCornerResult) -> Banner {
    let Some(card) = card else {
        return Banner::error(SPAR_GONE);
    };
    let pet = |corner: SparCorner| card.bout.fighter(corner).name.as_str();
    match result {
        SparCornerResult::Settled { corner, outcome } => match outcome {
            CornerOutcome::Picked => {
                let others = card
                    .corners
                    .iter()
                    .filter(|pick| pick.corner == corner && pick.user_id != viewer_id)
                    .count();
                let worth = match cheer_percent(others + 1) {
                    CHEER_PERCENT_CAP => format!("Its corner is full: +{CHEER_PERCENT_CAP}%."),
                    percent => format!("Its corner is at +{percent}%."),
                };
                Banner::success(&format!(
                    "You are backing {} for {} chips! {worth}",
                    pet(corner),
                    thousands(STAKE_CHIPS)
                ))
            }
            CornerOutcome::AlreadyPicked(mine) => {
                Banner::error(&format!("You already back {}.", pet(mine)))
            }
            CornerOutcome::Closed => Banner::error(SIDES_PICKED),
            CornerOutcome::OwnSpar => Banner::error(OWN_SPAR),
            CornerOutcome::NotFound => Banner::error(SPAR_GONE),
        },
        SparCornerResult::Broke => Banner::error(&format!(
            "Backing a pet costs {} chips.",
            thousands(STAKE_CHIPS)
        )),
        SparCornerResult::Failed => Banner::error("Could not pick a side right now."),
    }
}

#[cfg(test)]
#[path = "card_test.rs"]
mod card_test;
