use std::cell::{Cell, RefCell};

use late_core::models::artboard_piece::GalleryCounts;
use late_core::models::chat_message_gild::GildCounts;
use late_core::models::chips::MonthChips;
use late_core::models::field::FieldTotals;
use late_core::models::profile::Profile;
use late_core::models::profile_award::ProfileAward;
use late_core::models::showcase::Showcase;
use ratatui::layout::Rect;
use tokio::sync::watch;
use uuid::Uuid;

use crate::app::bonsai::state::BonsaiState;
use crate::app::hub::aquarium::state::AquariumState;
use crate::app::pet::svc::ProfilePet;
use crate::app::profile::ledger::LedgerRow;
use crate::app::profile::svc::{ProfileLadder, ProfileRunner, ProfileService, ProfileSnapshot};

/// The vertical extent the last draw measured: how tall the composed body
/// is, how many rows the viewport showed, and where the chips section
/// starts. `draw` takes `&self`, so these are interior-mutable, the same
/// way `popup_area` is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScrollExtent {
    pub(crate) content_height: u16,
    pub(crate) viewport_height: u16,
    pub(crate) chips_top: Option<u16>,
}

impl ScrollExtent {
    fn max_offset(self) -> u16 {
        self.content_height.saturating_sub(self.viewport_height)
    }
}

pub(crate) struct ProfileModalState {
    profile_service: ProfileService,
    /// This session's user: the profile is their own when it is the one
    /// viewed (the poster's hint is for its owner).
    own_user_id: Uuid,
    /// The viewed user's own showcases, newest first, loaded with the
    /// profile rather than filtered out of the capped shared feed.
    showcases: Vec<Showcase>,
    viewed_user_id: Option<Uuid>,
    fallback_name: String,
    profile: Option<Profile>,
    chip_balance: Option<i64>,
    ladder: ProfileLadder,
    /// Read-only bonsai for the viewed user. Built non-persisting, so
    /// viewing never mutates the owner's tree.
    bonsai: Option<BonsaiState>,
    aquarium_fish: Vec<(String, usize)>,
    /// The viewed user's pet, owners only, in its last inferred mood.
    pet: Option<ProfilePet>,
    /// The viewed user's runner, standing runners only.
    runner: Option<ProfileRunner>,
    /// Lazily built/ticked for the aquarium panel. Interior mutability so the
    /// immutable `draw` path can animate and rebuild on resize.
    aquarium: RefCell<Option<AquariumState>>,
    aquarium_area: Cell<Rect>,
    /// The modal's outer popup rect from the last render, so a click landing
    /// outside it can dismiss the modal. Interior-mutable: published by the
    /// immutable `draw` path.
    popup_area: Cell<Rect>,
    profile_awards: Vec<ProfileAward>,
    gild_counts: GildCounts,
    gallery_counts: GalleryCounts,
    field_totals: FieldTotals,
    chip_ledger: Vec<LedgerRow>,
    chips_month: MonthChips,
    snapshot_rx: Option<watch::Receiver<ProfileSnapshot>>,
    /// First body row shown. Clamped against `extent` on every move, and
    /// again by `draw` once the body has been measured.
    scroll_offset: Cell<u16>,
    extent: Cell<ScrollExtent>,
    /// Set by `/chips`: the next draw that knows where the chips section
    /// is scrolls there and clears this.
    jump_to_chips: Cell<bool>,
}

impl Drop for ProfileModalState {
    fn drop(&mut self) {
        self.prune_current_channel();
    }
}

impl ProfileModalState {
    pub(crate) fn new(profile_service: ProfileService, own_user_id: Uuid) -> Self {
        Self {
            profile_service,
            own_user_id,
            showcases: Vec::new(),
            viewed_user_id: None,
            fallback_name: String::new(),
            profile: None,
            chip_balance: None,
            ladder: ProfileLadder::default(),
            bonsai: None,
            aquarium_fish: Vec::new(),
            pet: None,
            runner: None,
            aquarium: RefCell::new(None),
            aquarium_area: Cell::new(Rect::default()),
            popup_area: Cell::new(Rect::default()),
            profile_awards: Vec::new(),
            gild_counts: GildCounts::default(),
            gallery_counts: GalleryCounts::default(),
            field_totals: FieldTotals::default(),
            chip_ledger: Vec::new(),
            chips_month: MonthChips::default(),
            snapshot_rx: None,
            scroll_offset: Cell::new(0),
            extent: Cell::new(ScrollExtent::default()),
            jump_to_chips: Cell::new(false),
        }
    }

    pub(crate) fn open(&mut self, user_id: Uuid, fallback_name: impl Into<String>) {
        self.prune_current_channel();
        self.viewed_user_id = Some(user_id);
        self.fallback_name = fallback_name.into();
        self.scroll_offset.set(0);
        self.extent.set(ScrollExtent::default());
        self.jump_to_chips.set(false);
        self.profile_awards.clear();
        self.gild_counts = GildCounts::default();
        self.gallery_counts = GalleryCounts::default();
        self.field_totals = FieldTotals::default();
        self.chip_ledger.clear();
        self.chips_month = MonthChips::default();
        self.aquarium_fish.clear();
        self.pet = None;
        *self.aquarium.get_mut() = None;
        let mut snapshot_rx = self.profile_service.subscribe_snapshot(user_id);
        let snapshot = snapshot_rx.borrow().clone();
        self.apply_snapshot(snapshot);
        snapshot_rx.mark_changed();
        self.snapshot_rx = Some(snapshot_rx);
        self.profile_service.find_profile(user_id);
    }

    /// `/chips`: land on the chips section as soon as the body has been
    /// measured (the next draw).
    pub(crate) fn jump_to_chips(&self) {
        self.jump_to_chips.set(true);
    }

    pub(crate) fn close(&mut self) {
        self.prune_current_channel();
        self.viewed_user_id = None;
        self.fallback_name.clear();
        self.profile = None;
        self.chip_balance = None;
        self.bonsai = None;
        self.aquarium_fish.clear();
        self.pet = None;
        *self.aquarium.get_mut() = None;
        self.profile_awards.clear();
        self.gild_counts = GildCounts::default();
        self.gallery_counts = GalleryCounts::default();
        self.field_totals = FieldTotals::default();
        self.chip_ledger.clear();
        self.chips_month = MonthChips::default();
        self.scroll_offset.set(0);
        self.extent.set(ScrollExtent::default());
        self.jump_to_chips.set(false);
        self.snapshot_rx = None;
    }

    /// Returns true when this tick drained a snapshot into the open modal.
    pub(crate) fn tick(&mut self) -> bool {
        let Some(rx) = &mut self.snapshot_rx else {
            return false;
        };

        match rx.has_changed() {
            Ok(true) => {
                let snapshot = rx.borrow_and_update().clone();
                self.apply_snapshot(snapshot);
                true
            }
            Ok(false) => false,
            Err(e) => {
                tracing::error!(%e, "failed to receive profile modal snapshot");
                false
            }
        }
    }

    /// True while the modal draws a live aquarium (the viewed profile owns
    /// fish): the reef ticks during draw, so it needs frames while visible.
    pub(crate) fn aquarium_animating(&self) -> bool {
        !self.aquarium_fish.is_empty()
    }

    fn apply_snapshot(&mut self, snapshot: ProfileSnapshot) {
        let matches = self.viewed_user_id.is_some() && snapshot.user_id == self.viewed_user_id;
        if !matches {
            self.profile = None;
            self.chip_balance = None;
            self.ladder = ProfileLadder::default();
            self.bonsai = None;
            self.profile_awards.clear();
            self.gild_counts = GildCounts::default();
            self.gallery_counts = GalleryCounts::default();
            self.field_totals = FieldTotals::default();
            self.chip_ledger.clear();
            self.chips_month = MonthChips::default();
            self.showcases.clear();
            if !self.aquarium_fish.is_empty() {
                self.aquarium_fish.clear();
                *self.aquarium.get_mut() = None;
            }
            self.pet = None;
            self.runner = None;
            return;
        }

        self.profile = snapshot.profile;
        self.chip_balance = snapshot.chip_balance;
        self.ladder = snapshot.ladder;
        self.profile_awards = snapshot.profile_awards;
        self.gild_counts = snapshot.gild_counts;
        self.gallery_counts = snapshot.gallery_counts;
        self.field_totals = snapshot.field_totals;
        self.chip_ledger = snapshot.chip_ledger;
        self.chips_month = snapshot.chips_month;
        self.showcases = snapshot.showcases;

        if snapshot.aquarium_fish != self.aquarium_fish {
            self.aquarium_fish = snapshot.aquarium_fish;
            *self.aquarium.get_mut() = None;
        }
        self.pet = snapshot.pet;
        self.runner = snapshot.runner;

        self.bonsai = match (self.viewed_user_id, snapshot.bonsai) {
            (Some(_), Some(tree)) => Some(BonsaiState::view_only(
                tree,
                snapshot.bonsai_decay_protection,
            )),
            _ => None,
        };
    }

    pub(crate) fn showcases(&self) -> &[Showcase] {
        &self.showcases
    }

    pub(crate) fn bonsai(&self) -> Option<&BonsaiState> {
        self.bonsai.as_ref()
    }

    pub(crate) fn aquarium_fish(&self) -> &[(String, usize)] {
        &self.aquarium_fish
    }

    pub(crate) fn pet(&self) -> Option<&ProfilePet> {
        self.pet.as_ref()
    }

    pub(crate) fn runner(&self) -> Option<&ProfileRunner> {
        self.runner.as_ref()
    }

    /// Whose profile is up, `None` while the modal is closed.
    pub(crate) fn viewed_user_id(&self) -> Option<Uuid> {
        self.viewed_user_id
    }

    /// The profile on show is this session's own.
    pub(crate) fn viewing_own(&self) -> bool {
        self.viewed_user_id == Some(self.own_user_id)
    }

    pub(crate) fn aquarium_cell(&self) -> &RefCell<Option<AquariumState>> {
        &self.aquarium
    }

    /// Advance the open modal's live reef one animation step. App::tick
    /// drives this on its half-rate edge; draw only paints. False while no
    /// reef is built yet (it is built lazily by the first draw, which the
    /// modal-opening input frame forces).
    pub(crate) fn step_reef(&mut self) -> bool {
        match self.aquarium.get_mut() {
            Some(aquarium) => {
                aquarium.tick();
                true
            }
            None => false,
        }
    }

    pub(crate) fn aquarium_area(&self) -> &Cell<Rect> {
        &self.aquarium_area
    }

    /// Record the outer popup rect each render, so `input` can tell an inside
    /// click from an outside one (click-outside dismisses the modal).
    pub(crate) fn set_popup_area(&self, area: Rect) {
        self.popup_area.set(area);
    }

    pub(crate) fn popup_area(&self) -> Rect {
        self.popup_area.get()
    }

    pub(crate) fn profile_awards(&self) -> &[ProfileAward] {
        &self.profile_awards
    }

    pub(crate) fn gild_counts(&self) -> GildCounts {
        self.gild_counts
    }

    pub(crate) fn gallery_counts(&self) -> GalleryCounts {
        self.gallery_counts
    }

    pub(crate) fn field_totals(&self) -> FieldTotals {
        self.field_totals
    }

    pub(crate) fn chip_ledger(&self) -> &[LedgerRow] {
        &self.chip_ledger
    }

    pub(crate) fn chips_month(&self) -> MonthChips {
        self.chips_month
    }

    pub(crate) fn profile(&self) -> Option<&Profile> {
        self.profile.as_ref()
    }

    pub(crate) fn chip_balance(&self) -> Option<i64> {
        self.chip_balance
    }

    pub(crate) fn ladder(&self) -> ProfileLadder {
        self.ladder
    }

    pub(crate) fn fallback_name(&self) -> &str {
        &self.fallback_name
    }

    pub(crate) fn scroll_offset(&self) -> u16 {
        self.scroll_offset.get()
    }

    pub(crate) fn scroll_by(&self, delta: i16) {
        let next = self.scroll_offset.get() as i32 + delta as i32;
        self.scroll_offset
            .set(next.clamp(0, self.extent.get().max_offset() as i32) as u16);
    }

    pub(crate) fn scroll_to_top(&self) {
        self.scroll_offset.set(0);
    }

    pub(crate) fn scroll_to_bottom(&self) {
        self.scroll_offset.set(self.extent.get().max_offset());
    }

    /// Record what the last draw measured, then settle the offset: clamp it
    /// to the new extent, and honour a pending `/chips` jump once the chips
    /// section has a known row. Called by `draw`.
    pub(crate) fn set_scroll_extent(&self, extent: ScrollExtent) {
        self.extent.set(extent);
        if self.jump_to_chips.get()
            && let Some(top) = extent.chips_top
        {
            self.scroll_offset.set(top);
            self.jump_to_chips.set(false);
        }
        self.scroll_by(0);
    }

    fn prune_current_channel(&self) {
        if let Some(user_id) = self.viewed_user_id {
            self.profile_service.prune_user_snapshot_channel(user_id);
        }
    }
}
