//! What the card on the Games hub knows of the player's captain: read when
//! the card comes on show, and again when the map says something came of the
//! ship. It takes no helm and makes nobody a captain.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use tokio::sync::{broadcast, watch as channel};
use uuid::Uuid;

use super::watch;
use crate::app::atlas::service::command::{CaptainEvent, CaptainState};
use crate::app::atlas::service::rows::HouseSnapshot;
use crate::app::atlas::svc::AtlasService;
use crate::app::atlas::unit::CaptainId;

pub struct Glance {
    svc: AtlasService,
    user_id: Uuid,
    username: String,
    house_rx: channel::Receiver<Option<Arc<HouseSnapshot>>>,
    event_rx: broadcast::Receiver<CaptainEvent>,
    house: Option<Arc<HouseSnapshot>>,
    /// `None` until read, and for whoever never opened the atlas.
    captain: Option<Box<CaptainState>>,
    step: Option<i64>,
}

impl Glance {
    pub fn new(svc: AtlasService, user_id: Uuid, username: String) -> Glance {
        let glance = Glance {
            house_rx: svc.subscribe_house(),
            event_rx: svc.subscribe_captain_events(),
            svc,
            user_id,
            username,
            house: None,
            captain: None,
            step: None,
        };
        glance.read();
        glance
    }

    /// Whether there is something new to draw.
    pub fn tick(&mut self, now: DateTime<Utc>) -> bool {
        let is_heard = self.hear();
        let is_seen = self.look();
        let step = self
            .house
            .as_deref()
            .and_then(|house| watch::step(house, now));
        let is_later = step != self.step;
        self.step = step;
        is_heard || is_seen || is_later
    }

    /// The map and the captain, once both are known.
    pub fn known(&self) -> Option<(&HouseSnapshot, &CaptainState)> {
        self.house.as_deref().zip(self.captain.as_deref())
    }

    fn read(&self) {
        self.svc
            .find_captain_task(self.user_id, self.username.clone());
    }

    /// Whatever a session of theirs is told of the captain is as good as
    /// what was asked for here.
    fn hear(&mut self) -> bool {
        use broadcast::error::TryRecvError;
        let mut is_new = false;
        loop {
            let event = match self.event_rx.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Lagged(_)) => {
                    self.read();
                    continue;
                }
                Err(TryRecvError::Empty | TryRecvError::Closed) => return is_new,
            };
            if event.user_id() != self.user_id {
                continue;
            }
            let state = match event {
                CaptainEvent::Changed { .. } => {
                    self.read();
                    None
                }
                CaptainEvent::Captain { state, .. }
                | CaptainEvent::Answer { state, .. }
                | CaptainEvent::HelmTaken { state, .. }
                | CaptainEvent::HelmHeld { state, .. } => state,
                CaptainEvent::HelmUnreached { .. }
                | CaptainEvent::HelmKept { .. }
                | CaptainEvent::HelmLost { .. } => None,
            };
            if let Some(state) = state {
                self.captain = Some(state);
                is_new = true;
            }
        }
    }

    fn look(&mut self) -> bool {
        if !self.house_rx.has_changed().unwrap_or(false) {
            return false;
        }
        let Some(new) = self.house_rx.borrow_and_update().clone() else {
            return false;
        };
        let is_behind = self.captain.as_ref().is_some_and(|state| {
            watch::is_behind(
                &state.captain.whereabouts,
                self.house.as_deref(),
                &new,
                CaptainId(self.user_id),
            )
        });
        self.house = Some(new);
        if is_behind {
            self.read();
        }
        true
    }
}
