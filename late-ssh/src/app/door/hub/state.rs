//! Games hub: the dedicated landing screen for the immersive door games
//! (Lateania, DCSS, NetHack, Green Dragon, ...). It is a selector, a grouped
//! sidebar of games on the left with the selected game's full landing page
//! rendered beside it — not a scroll. Up/down (or j/k, h/l) change the
//! selection, wrapping at both ends; Enter launches the selected game;
//! Ctrl+J/K (or Ctrl+Down/Up) scroll a landing too long for the terminal.
//! Under the cards the rail pins a `live` section: one row per game someone
//! is playing right now on a door whose host serves watch sessions. Those
//! rows are part of the same selection ([`rail_step`]); sitting on one
//! previews that game in the landing's place, Enter opens the full watch
//! with its chat (`door::spectate`), and `t` on a watchable card flips
//! whether the player sees their own watchers' chat.
//! Adding a future door game is a
//! new `HubGame` entry with a `group()` arm plus a `draw_landing` for it, not a
//! new top-level screen. Minecraft and Vintage Story are the cards with nothing
//! to launch: those servers are played from the game client, so their landings
//! are information only.
//! Night City heads the sidebar for runners only ([`HubGame::roster`]): its
//! card is the night city's front door, and Enter takes the same descent as
//! `0` on the Lounge (`deadchannel/city/input.rs`). Realm is the house's
//! standing world (`door/realm`): one season at a time, its card the way in
//! for players and watchers alike. Atlas is the shared dark map (`atlas`).

use std::cell::Cell;

use tokio::sync::oneshot;

use crate::app::common::primitives::Screen;
use crate::app::games::chips::cooldown::CooldownTimers;
use crate::app::state::App;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HubGame {
    NightCity,
    Lateania,
    Realm,
    Atlas,
    Minecraft,
    VintageStory,
    Rebels,
    Nethack,
    Dcss,
    Brogue,
    Usurper,
    GreenDragon,
    Dopewars,
    Bashquest,
    Codekeep,
    Zork,
    Darkroom,
}

/// Sidebar groups, in display order. Every game maps to exactly one, and
/// `HubGame::ALL` keeps each group's games adjacent so a group's header
/// renders once (asserted in `state_test.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HubGroup {
    House,
    Roguelikes,
    Remakes,
    Servers,
    Doors,
}

impl HubGroup {
    pub fn label(self) -> &'static str {
        match self {
            HubGroup::House => "the house",
            HubGroup::Roguelikes => "roguelikes",
            HubGroup::Remakes => "remakes",
            HubGroup::Servers => "servers",
            HubGroup::Doors => "doors",
        }
    }
}

impl HubGame {
    /// Selector order, top to bottom: the house games first (Night City,
    /// the runners' own card, sliced off for everyone else by
    /// [`HubGame::roster`], then Lateania, ours from the ground up, then the
    /// Realm, the house's one standing world), the roguelikes by stature, the remakes (our own build of A Dark Room,
    /// then the Zork Trilogy behind our own edition and save menus, then
    /// BashQuest), the
    /// servers we host and you play from a game client (Minecraft, Vintage
    /// Story), then the
    /// doors: Green Dragon (our native LORD remake, filed with the BBS doors
    /// it descends from) and the foreign upstream terminal games hosted on a
    /// PTY.
    pub const ALL: [HubGame; 17] = [
        HubGame::NightCity,
        HubGame::Lateania,
        HubGame::Realm,
        HubGame::Atlas,
        HubGame::Dcss,
        HubGame::Nethack,
        HubGame::Brogue,
        HubGame::Darkroom,
        HubGame::Zork,
        HubGame::Bashquest,
        HubGame::Minecraft,
        HubGame::VintageStory,
        HubGame::GreenDragon,
        HubGame::Usurper,
        HubGame::Dopewars,
        HubGame::Rebels,
        HubGame::Codekeep,
    ];

    /// The sidebar a session sees. Runners (`App::is_runner`) get every
    /// card with Night City on top; everyone else gets the rest, so the card
    /// is not there to select, let alone launch. The atlas' card is there
    /// for nobody while its switch is off (`Config::atlas_enabled`).
    pub fn roster(is_runner: bool, atlas_enabled: bool) -> &'static [HubGame] {
        const NO_ATLAS: [HubGame; HubGame::ALL.len() - 1] = without_atlas();
        match (is_runner, atlas_enabled) {
            (true, true) => &HubGame::ALL,
            (false, true) => &HubGame::ALL[1..],
            (true, false) => &NO_ATLAS,
            (false, false) => &NO_ATLAS[1..],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HubGame::NightCity => "Night City",
            HubGame::Lateania => "Lateania",
            HubGame::Realm => "Realm",
            HubGame::Atlas => "Atlas",
            HubGame::Minecraft => "Minecraft",
            HubGame::VintageStory => "Vintage Story",
            HubGame::Rebels => "Rebels",
            HubGame::Nethack => "NetHack",
            HubGame::Dcss => "DCSS",
            HubGame::Brogue => "Brogue",
            HubGame::Usurper => "Usurper",
            HubGame::GreenDragon => "Green Dragon",
            HubGame::Dopewars => "dopewars",
            HubGame::Bashquest => "BashQuest",
            HubGame::Codekeep => "CodeKeep",
            HubGame::Zork => "Zork Trilogy",
            HubGame::Darkroom => crate::app::door::darkroom::data::TITLE,
        }
    }

    /// The stored card an Enter on this one writes down
    /// (`late_core::models::door_opening::DoorCard`, through
    /// `svc::GamesHubService`); the two server cards launch nothing and
    /// write nothing.
    pub fn card(self) -> Option<late_core::models::door_opening::DoorCard> {
        use late_core::models::door_opening::DoorCard;
        match self {
            HubGame::NightCity => Some(DoorCard::NightCity),
            HubGame::Lateania => Some(DoorCard::Lateania),
            HubGame::Realm => Some(DoorCard::Realm),
            HubGame::Atlas => Some(DoorCard::Atlas),
            HubGame::Minecraft | HubGame::VintageStory => None,
            HubGame::Rebels => Some(DoorCard::Rebels),
            HubGame::Nethack => Some(DoorCard::Nethack),
            HubGame::Dcss => Some(DoorCard::Dcss),
            HubGame::Brogue => Some(DoorCard::Brogue),
            HubGame::Usurper => Some(DoorCard::Usurper),
            HubGame::GreenDragon => Some(DoorCard::GreenDragon),
            HubGame::Dopewars => Some(DoorCard::Dopewars),
            HubGame::Bashquest => Some(DoorCard::Bashquest),
            HubGame::Codekeep => Some(DoorCard::Codekeep),
            HubGame::Zork => Some(DoorCard::Zork),
            HubGame::Darkroom => Some(DoorCard::Darkroom),
        }
    }

    pub fn group(self) -> HubGroup {
        match self {
            HubGame::NightCity | HubGame::Lateania | HubGame::Realm | HubGame::Atlas => {
                HubGroup::House
            }
            HubGame::Dcss | HubGame::Nethack | HubGame::Brogue => HubGroup::Roguelikes,
            HubGame::Darkroom | HubGame::Zork | HubGame::Bashquest => HubGroup::Remakes,
            HubGame::Minecraft | HubGame::VintageStory => HubGroup::Servers,
            HubGame::GreenDragon
            | HubGame::Usurper
            | HubGame::Dopewars
            | HubGame::Rebels
            | HubGame::Codekeep => HubGroup::Doors,
        }
    }

    /// The pushed-config slot this game reads from, for the doors that take
    /// one. Brogue keeps its config per-player upstream already; the rest have
    /// no config file at all.
    pub fn rc_game(self) -> Option<late_core::models::door_rc::DoorRcGame> {
        use late_core::models::door_rc::DoorRcGame;
        match self {
            HubGame::Nethack => Some(DoorRcGame::Nethack),
            HubGame::Dcss => Some(DoorRcGame::Dcss),
            HubGame::NightCity
            | HubGame::Lateania
            | HubGame::Realm
            | HubGame::Atlas
            | HubGame::Minecraft
            | HubGame::VintageStory
            | HubGame::Rebels
            | HubGame::Brogue
            | HubGame::Usurper
            | HubGame::GreenDragon
            | HubGame::Dopewars
            | HubGame::Bashquest
            | HubGame::Zork
            | HubGame::Codekeep
            | HubGame::Darkroom => None,
        }
    }

    /// The watchable door behind this card, for the doors whose hosts serve
    /// watch sessions (the hub's `t` key, which flips the player's watcher
    /// chat).
    pub fn spectate_game(self) -> Option<crate::app::door::spectate::state::SpectateGame> {
        use crate::app::door::spectate::state::SpectateGame;
        match self {
            HubGame::Dcss => Some(SpectateGame::Dcss),
            HubGame::Nethack => Some(SpectateGame::Nethack),
            HubGame::Brogue => Some(SpectateGame::Brogue),
            HubGame::Zork => Some(SpectateGame::Zork),
            HubGame::NightCity
            | HubGame::Lateania
            | HubGame::Realm
            | HubGame::Atlas
            | HubGame::Minecraft
            | HubGame::VintageStory
            | HubGame::Rebels
            | HubGame::Usurper
            | HubGame::GreenDragon
            | HubGame::Dopewars
            | HubGame::Bashquest
            | HubGame::Codekeep
            | HubGame::Darkroom => None,
        }
    }

    /// The screen a live session of this game resumes on, or `None` when the
    /// game is not live right now. This is the one definition of door
    /// liveness: the backtick cycle's door leg ([`live_doors`]) and the
    /// sidebar's in-progress pips both read it, so they cannot drift. Three
    /// models. Lateania has no detached session, so its test is the recency
    /// window a backtick detach arms (`App::lateania_recently_active`): hop
    /// out and the door stays live for the shared door window
    /// ([`crate::app::door::game::IDLE_WINDOW`]), hopping in re-joins the
    /// saved character. The roguelikes and the Zork Trilogy count a running
    /// (attached or detached) game: a door sitting on its launcher or menus
    /// is not live, and their own `tick` drops a game after the same window
    /// without input. Dark Room and Green Dragon keep their loaded state
    /// across a hop, so being loaded is the test; `App::tick` saves and drops
    /// them once the player has been away past
    /// [`crate::app::door::game::IDLE_WINDOW`], which is what ends it.
    /// The PTY doors (Usurper, dopewars, BashQuest, Rebels, CodeKeep) end
    /// their session on leaving the screen, so they are never live. Minecraft
    /// and Vintage Story have no session here at all, and Night City is not a door: the street
    /// keeps a runner standing on its own (`deadchannel/street`). The Realm
    /// board stays open across a hop, so an open board is the test;
    /// `App::tick` closes it after the same window off screen. The atlas has
    /// nothing to hop back to: its page closes on the way out and the ship
    /// flies on without it.
    pub(crate) fn live_screen(self, app: &App) -> Option<Screen> {
        match self {
            HubGame::Lateania => app.lateania_recently_active().then_some(Screen::Lateania),
            HubGame::Realm => app.realm.board.is_some().then_some(Screen::Realm),
            HubGame::Dcss => app
                .dcss_state
                .as_ref()
                .is_some_and(|state| state.is_running())
                .then_some(Screen::Dcss),
            HubGame::Nethack => app
                .nethack_state
                .as_ref()
                .is_some_and(|state| state.is_running())
                .then_some(Screen::Nethack),
            HubGame::Brogue => app
                .brogue_state
                .as_ref()
                .is_some_and(|state| state.is_running())
                .then_some(Screen::Brogue),
            HubGame::Zork => app
                .zork_state
                .as_ref()
                .is_some_and(|state| state.is_running())
                .then_some(Screen::Zork),
            HubGame::Darkroom => app.darkroom_state.is_some().then_some(Screen::Darkroom),
            HubGame::GreenDragon => app
                .greendragon_state
                .is_some()
                .then_some(Screen::GreenDragon),
            HubGame::NightCity
            | HubGame::Atlas
            | HubGame::Minecraft
            | HubGame::VintageStory
            | HubGame::Usurper
            | HubGame::Dopewars
            | HubGame::Bashquest
            | HubGame::Rebels
            | HubGame::Codekeep => None,
        }
    }
}

/// [`HubGame::ALL`] but for the atlas.
const fn without_atlas() -> [HubGame; HubGame::ALL.len() - 1] {
    let mut rest = [HubGame::NightCity; HubGame::ALL.len() - 1];
    let (mut from, mut to) = (0, 0);
    while from < HubGame::ALL.len() {
        if !matches!(HubGame::ALL[from], HubGame::Atlas) {
            rest[to] = HubGame::ALL[from];
            to += 1;
        }
        from += 1;
    }
    rest
}

/// The sidebar of this session ([`HubGame::roster`]).
pub(crate) fn roster_of(app: &App) -> &'static [HubGame] {
    HubGame::roster(app.is_runner(), app.atlas_enabled)
}

// `roster` slices Night City off the front for non-runners: it must be the
// first card, or the slice would hide some other game.
const _: () = assert!(matches!(HubGame::ALL[0], HubGame::NightCity));

/// Whether the hub paints on the ambience edge: Night City's landing rains
/// and flickers like the street it opens onto (`tick.rs` drives both).
pub(crate) fn animates(app: &App) -> bool {
    app.screen == Screen::Games
        && app.games_hub_state.selected_game(roster_of(app)) == HubGame::NightCity
}

/// Whether the atlas' card is the one on show, which says what is new there
/// while it is.
pub(crate) fn shows_atlas(app: &App) -> bool {
    app.screen == Screen::Games
        && app.games_hub_state.selected_game(roster_of(app)) == HubGame::Atlas
}

/// The door games with a live session, by their live-game screens, in sidebar
/// order ([`HubGame::ALL`]). The backtick cycle's door leg.
pub(crate) fn live_doors(app: &App) -> Vec<Screen> {
    HubGame::ALL
        .into_iter()
        .filter_map(|game| game.live_screen(app))
        .collect()
}

/// One selectable row of the rail: a game card (its index in the session's
/// roster), or a live game (its index among the live rows under the cards).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailEntry {
    Card(usize),
    Live(usize),
}

/// One step along the rail from `current`: `cards` cards first, then `live`
/// live rows, wrapping at both ends. Up from the first card lands on the last
/// live row (the last card when nobody is playing).
pub fn rail_step(cards: usize, live: usize, current: RailEntry, forward: bool) -> RailEntry {
    let total = cards + live;
    let at = match current {
        RailEntry::Card(index) => index,
        RailEntry::Live(index) => cards + index,
    };
    let next = match forward {
        true => (at + 1) % total,
        false => (at + total - 1) % total,
    };
    match next.checked_sub(cards) {
        Some(index) => RailEntry::Live(index),
        None => RailEntry::Card(next),
    }
}

/// Per-session hub state: which game card is selected, and how far its
/// landing is scrolled. Every selection call takes the session's roster
/// ([`HubGame::roster`]): it changes when a runner joins or leaves
/// #deadchannel, and the selection is a game, not a row, so it stays put.
#[derive(Default)]
pub struct State {
    /// The chosen card; `None` until one is chosen, which shows the top of
    /// the roster. A choice the roster no longer holds (Night City after
    /// leaving #deadchannel) shows the top too.
    selected: Option<HubGame>,
    /// Rows the selected landing is scrolled down. Back to the top whenever the
    /// selection changes.
    scroll: u16,
    /// How far the selected landing could scroll on the last frame, recorded by
    /// `hub::ui::draw_games_hub`. Input has no layout to measure, so it clamps
    /// to what was last drawn.
    max_scroll: Cell<u16>,
    /// The account's payout timers, as last read; `None` until the first read
    /// lands, and the landings print only the fixed window line until then.
    timers: Option<CooldownTimers>,
    /// The read in flight, from [`State::request_timers`] to [`State::tick`].
    timers_reply: Option<oneshot::Receiver<CooldownTimers>>,
}

impl State {
    /// The selected card's row in `roster`.
    pub fn selected(&self, roster: &[HubGame]) -> usize {
        match self.selected {
            Some(game) => roster.iter().position(|g| *g == game).unwrap_or(0),
            None => 0,
        }
    }

    pub fn selected_game(&self, roster: &[HubGame]) -> HubGame {
        roster[self.selected(roster)]
    }

    pub fn select(&mut self, roster: &[HubGame], index: usize) {
        if let Some(game) = roster.get(index) {
            self.select_game(roster, *game);
        }
    }

    /// A different game starts at the top of its landing; re-selecting the
    /// one `roster` already shows (the top card too, before any choice was
    /// made) keeps the reader's place.
    pub fn select_game(&mut self, roster: &[HubGame], game: HubGame) {
        if self.selected_game(roster) != game {
            self.scroll = 0;
        }
        self.selected = Some(game);
    }

    pub fn scroll(&self) -> u16 {
        self.scroll
    }

    /// Where the renderer records the selected landing's scroll range.
    pub fn max_scroll(&self) -> &Cell<u16> {
        &self.max_scroll
    }

    /// Scroll the landing one row down, stopping at the range last drawn.
    pub fn scroll_down(&mut self) {
        self.scroll = self.scroll.saturating_add(1).min(self.max_scroll.get());
    }

    /// Scroll the landing one row up. Clamps to the range last drawn first, so
    /// after a resize shortens the landing the first press already moves it.
    pub fn scroll_up(&mut self) {
        self.scroll = self.scroll.min(self.max_scroll.get()).saturating_sub(1);
    }

    /// Start a fresh read of the payout timers: the returned sender goes to
    /// `svc::GamesHubService::load_timers_task`. The timers already shown
    /// stay up until the new ones land, or the read fails.
    pub fn request_timers(&mut self) -> oneshot::Sender<CooldownTimers> {
        let (reply, receiver) = oneshot::channel();
        self.timers_reply = Some(receiver);
        reply
    }

    pub fn timers(&self) -> Option<&CooldownTimers> {
        self.timers.as_ref()
    }

    /// Take a read that has landed or failed. Returns whether the timers
    /// changed.
    pub fn tick(&mut self) -> bool {
        let Some(receiver) = self.timers_reply.as_mut() else {
            return false;
        };
        match receiver.try_recv() {
            Ok(timers) => {
                self.timers_reply = None;
                let changed = self.timers.as_ref() != Some(&timers);
                self.timers = Some(timers);
                changed
            }
            Err(oneshot::error::TryRecvError::Empty) => false,
            // The read failed and was logged where it ran. The timers shown
            // go with it: they may predate a payout, and would say "pays now"
            // for a milestone inside its window.
            Err(oneshot::error::TryRecvError::Closed) => {
                self.timers_reply = None;
                self.timers.take().is_some()
            }
        }
    }
}
