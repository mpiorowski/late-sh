// Orchestration for the live-game rosters: one connect-with-retry task per
// door whose host serves watch sessions (spawned from main.rs), following the
// host's `list` stream and publishing each block as a snapshot every session
// reads. The roster drives the live rows on the hub's rail and the live
// strip's target. Each block is published as rows that carry the players'
// late.sh usernames, looked up by handle before the block goes out, so every
// live surface names the person rather than their arcade handle.
//
// While the stream is down the published roster is empty, never stale: a
// list of games nobody can open is worse than no list.
//
// It also counts who is watching (`OpenWatches`): the people with a watch
// open on a game, across every session of this process, which is all of
// them (service-ssh runs as one replica). This is the count every `N
// watching` shows. The host's own count on the roster line is of streams,
// which previews and the player's own screen inflate, so it is parsed and
// ignored.
//
// It also resolves the watch-chat rooms: one permanent chat room per player,
// per door (`ChatRoom::get_or_create_watch_room`), created the first time
// anyone needs it and cached for the life of the process, since a room never
// changes once it exists.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use late_core::db::Db;
use late_core::models::arcade_handle::ArcadeHandle;
use late_core::models::chat_room::ChatRoom;
use late_core::shutdown::CancellationToken;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use super::proxy::{LiveGame, WatchTarget, run_roster_stream};
use super::state::{LiveGameKey, LiveRow, SpectateGame};
use crate::render_signal::RenderSignal;

/// Backoff between roster-stream attempts (host restarts, rollouts, network
/// blips). Short: the hub shows nobody playing until it reconnects.
const RETRY_DELAY: Duration = Duration::from_secs(10);

/// Longest the roster task waits on a block's usernames. It publishes
/// nothing meanwhile, so a stuck query would otherwise hold the roster, and
/// the reconnect once the stream ends, behind it.
const USERNAME_LOOKUP_TIMEOUT: Duration = Duration::from_secs(3);

type Roster = Arc<Vec<LiveRow>>;

/// Where a player's watch-chat room stands in the process-wide cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RoomSlot {
    /// A lookup is in flight; nobody else needs to start one.
    Resolving,
    Ready(Uuid),
}

type ChatRooms = Arc<Mutex<HashMap<(SpectateGame, String), RoomSlot>>>;

/// For each live game, each user with its watch open and how many of their
/// sessions hold it.
type Held = Arc<Mutex<HashMap<LiveGameKey, HashMap<Uuid, usize>>>>;

/// Who has a watch open on which game, process wide. A watch counts from
/// `state::State::open` until the [`OpenWatch`] it holds drops, which is
/// every way an open watch ends (Esc, the game ending, the away window, the
/// session going), so nothing decrements by hand. A preview never counts,
/// an away watch still does, and a user in two sessions counts once.
#[derive(Clone, Default)]
pub struct OpenWatches {
    held: Held,
}

impl OpenWatches {
    pub fn new() -> Self {
        Self::default()
    }

    /// Count `user_id` as watching `key` for as long as the guard lives.
    pub fn open(&self, key: LiveGameKey, user_id: Uuid) -> OpenWatch {
        let mut held = self.held.lock().expect("open watches mutex");
        *held.entry(key).or_default().entry(user_id).or_insert(0) += 1;
        OpenWatch {
            key,
            user_id,
            held: self.held.clone(),
        }
    }

    /// People with `key`'s watch open.
    pub fn watchers_of(&self, key: LiveGameKey) -> usize {
        let held = self.held.lock().expect("open watches mutex");
        held.get(&key).map_or(0, HashMap::len)
    }
}

/// One session's open watch on one game, as [`OpenWatches`] counts it.
/// Dropping it is the only way out of the count.
pub struct OpenWatch {
    key: LiveGameKey,
    user_id: Uuid,
    held: Held,
}

impl Drop for OpenWatch {
    fn drop(&mut self) {
        let mut held = self.held.lock().expect("open watches mutex");
        let users = held.get_mut(&self.key).expect("an open watch is held");
        let sessions = users.get_mut(&self.user_id).expect("an open watch is held");
        *sessions -= 1;
        if *sessions == 0 {
            users.remove(&self.user_id);
        }
        if users.is_empty() {
            held.remove(&self.key);
        }
    }
}

/// One door's published roster: the roster task's sender, and this holder's
/// read position on it.
#[derive(Clone)]
struct RosterFeed {
    tx: Arc<watch::Sender<Roster>>,
    rx: watch::Receiver<Roster>,
}

impl RosterFeed {
    fn new() -> Self {
        let (tx, rx) = watch::channel(Arc::new(Vec::new()));
        Self {
            tx: Arc::new(tx),
            rx,
        }
    }

    /// Whether the roster changed since this holder last looked. Marks it
    /// seen.
    fn tick(&mut self) -> bool {
        match self.rx.has_changed() {
            Ok(true) => {
                self.rx.borrow_and_update();
                true
            }
            Ok(false) | Err(_) => false,
        }
    }
}

/// The published rosters plus this holder's read position, the shared
/// watch-chat room cache, and the open-watch count. Cloned into every
/// session, so each clone tracks its own "seen" for [`Self::tick`].
#[derive(Clone)]
pub struct LiveGamesService {
    db: Db,
    dcss: RosterFeed,
    nethack: RosterFeed,
    brogue: RosterFeed,
    zork: RosterFeed,
    chat_rooms: ChatRooms,
    open_watches: OpenWatches,
}

impl LiveGamesService {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            dcss: RosterFeed::new(),
            nethack: RosterFeed::new(),
            brogue: RosterFeed::new(),
            zork: RosterFeed::new(),
            chat_rooms: Arc::new(Mutex::new(HashMap::new())),
            open_watches: OpenWatches::new(),
        }
    }

    /// Count `user_id` as watching `key` for as long as the guard lives; the
    /// watch's `State` holds it while open.
    pub fn open_watch(&self, key: LiveGameKey, user_id: Uuid) -> OpenWatch {
        self.open_watches.open(key, user_id)
    }

    /// People with `key`'s watch open, process wide.
    pub fn watchers_of(&self, key: LiveGameKey) -> usize {
        self.open_watches.watchers_of(key)
    }

    /// The open-watch count itself, for a reader that lists many games at
    /// once (the `now` tile's live rows) and its tests, which need no roster.
    pub fn open_watches(&self) -> &OpenWatches {
        &self.open_watches
    }

    fn feed(&self, game: SpectateGame) -> &RosterFeed {
        match game {
            SpectateGame::Dcss => &self.dcss,
            SpectateGame::Nethack => &self.nethack,
            SpectateGame::Brogue => &self.brogue,
            SpectateGame::Zork => &self.zork,
        }
    }

    /// The watch-chat room for `playname`'s runs of `game`, once resolved.
    pub fn chat_room_id(&self, game: SpectateGame, playname: &str) -> Option<Uuid> {
        let rooms = self.chat_rooms.lock().expect("watch chat rooms mutex");
        match rooms.get(&(game, playname.to_string())) {
            Some(RoomSlot::Ready(room_id)) => Some(*room_id),
            Some(RoomSlot::Resolving) | None => None,
        }
    }

    /// Resolve (creating on first use) the watch-chat room for `playname`'s
    /// runs of `game`. A no-op when it is already resolved or in flight. A
    /// failure clears the slot, so the next watch or launch tries again;
    /// callers ask once per watch, never every tick.
    pub fn resolve_chat_room_task(
        &self,
        game: SpectateGame,
        playname: String,
        repaint: Option<Arc<RenderSignal>>,
    ) {
        let key = (game, playname);
        {
            let mut rooms = self.chat_rooms.lock().expect("watch chat rooms mutex");
            if rooms.contains_key(&key) {
                return;
            }
            rooms.insert(key.clone(), RoomSlot::Resolving);
        }
        let db = self.db.clone();
        let chat_rooms = self.chat_rooms.clone();
        tokio::spawn(async move {
            let resolved = watch_room_id(&db, game, &key.1).await;
            let mut rooms = chat_rooms.lock().expect("watch chat rooms mutex");
            match resolved {
                Ok(room_id) => {
                    rooms.insert(key, RoomSlot::Ready(room_id));
                }
                Err(e) => {
                    tracing::warn!(
                        error = ?e,
                        game = game.watch_door().key(),
                        playname = %key.1,
                        "failed to resolve watch chat room"
                    );
                    crate::metrics::record_door_watch_chat_room_failure(game.watch_door());
                    rooms.remove(&key);
                }
            }
            drop(rooms);
            if let Some(sig) = &repaint {
                sig.wake();
            }
        });
    }

    /// The live games of `game`, oldest first.
    pub fn roster(&self, game: SpectateGame) -> Roster {
        self.feed(game).rx.borrow().clone()
    }

    /// Every live game across the watchable doors, in the order the Games
    /// hub's rail lists them: door by door, oldest game first.
    pub fn live_rows(&self) -> Vec<LiveRow> {
        SpectateGame::ALL
            .into_iter()
            .flat_map(|game| self.roster(game).to_vec())
            .collect()
    }

    /// Publish `roster` as `game`'s live games, as the roster task does for
    /// a block from the host whose usernames could not be looked up, so app
    /// flows can be driven without a door host.
    #[cfg(test)]
    pub(crate) fn publish_roster_for_tests(&self, game: SpectateGame, roster: Vec<LiveGame>) {
        self.feed(game)
            .tx
            .send_replace(Arc::new(live_rows_of(game, roster, &HashMap::new())));
    }

    /// Publish `room_id` as the resolved watch-chat room of `playname`'s
    /// runs of `game`, as `resolve_chat_room_task` does once the lookup
    /// lands, so a flow can hold a link's room without awaiting it.
    #[cfg(test)]
    pub(crate) fn publish_chat_room_for_tests(
        &self,
        game: SpectateGame,
        playname: &str,
        room_id: Uuid,
    ) {
        self.chat_rooms
            .lock()
            .expect("watch chat rooms mutex")
            .insert((game, playname.to_string()), RoomSlot::Ready(room_id));
    }

    /// Whether any roster changed since this holder last looked. Marks them
    /// all seen.
    pub fn tick(&mut self) -> bool {
        // Every feed is drained, so none is left reading as changed.
        let dcss = self.dcss.tick();
        let nethack = self.nethack.tick();
        let brogue = self.brogue.tick();
        let zork = self.zork.tick();
        dcss || nethack || brogue || zork
    }

    /// Spawn `game`'s roster loop: connect, follow, look up each block's
    /// usernames, publish; on any end (host rollout, network drop, broken
    /// stream) publish an empty roster and reconnect after [`RETRY_DELAY`].
    /// A failed or timed-out username lookup still publishes the block, its
    /// rows naming the handles, and the next block tries again.
    pub fn start_task(
        &self,
        game: SpectateGame,
        target: WatchTarget,
        shutdown: CancellationToken,
    ) -> tokio::task::JoinHandle<()> {
        let publish = self.feed(game).tx.clone();
        let db = self.db.clone();
        tokio::spawn(async move {
            loop {
                let (tx, mut rx) = mpsc::channel::<Vec<LiveGame>>(8);
                let follow = async {
                    while let Some(roster) = rx.recv().await {
                        let usernames = match roster_usernames(&db, &roster).await {
                            Ok(usernames) => usernames,
                            Err(e) => {
                                tracing::warn!(
                                    error = ?e,
                                    game = game.watch_door().key(),
                                    "failed to look up live players' usernames"
                                );
                                crate::metrics::record_door_watch_username_failure(
                                    game.watch_door(),
                                );
                                HashMap::new()
                            }
                        };
                        publish.send_replace(Arc::new(live_rows_of(game, roster, &usernames)));
                    }
                };
                let result = tokio::select! {
                    (result, ()) = async { tokio::join!(run_roster_stream(target.clone(), tx), follow) } => result,
                    _ = shutdown.cancelled() => return,
                };
                publish.send_replace(Arc::new(Vec::new()));
                match result {
                    Ok(()) => tracing::info!(
                        game = game.watch_door().key(),
                        "door roster stream ended; reconnecting"
                    ),
                    Err(e) => {
                        tracing::warn!(
                            error = ?e,
                            game = game.watch_door().key(),
                            "door roster stream failed; retrying"
                        );
                        crate::metrics::record_door_watch_roster_failure(game.watch_door());
                    }
                }
                tokio::select! {
                    _ = tokio::time::sleep(RETRY_DELAY) => {}
                    _ = shutdown.cancelled() => return,
                }
            }
        })
    }
}

/// `game`'s roster block as rows. This is the boundary for the hosts'
/// playnames: a roster line whose name is not a handle (`LiveGameKey::new`)
/// is no row, so nothing downstream can hold a game it cannot key.
/// `usernames` is keyed by playname (`ArcadeHandle::usernames_by_handles`).
fn live_rows_of(
    game: SpectateGame,
    roster: Vec<LiveGame>,
    usernames: &HashMap<String, String>,
) -> Vec<LiveRow> {
    roster
        .into_iter()
        .filter_map(|entry| {
            let key = LiveGameKey::new(game, &entry.playname)?;
            let username = usernames.get(&entry.playname).cloned();
            Some(LiveRow {
                key,
                entry,
                username,
            })
        })
        .collect()
}

/// The late.sh usernames behind a roster block's playnames, given up after
/// [`USERNAME_LOOKUP_TIMEOUT`].
async fn roster_usernames(db: &Db, roster: &[LiveGame]) -> Result<HashMap<String, String>> {
    let handles: Vec<String> = roster.iter().map(|game| game.playname.clone()).collect();
    let lookup = async {
        let client = db.get().await.context("getting db client")?;
        ArcadeHandle::usernames_by_handles(&client, &handles)
            .await
            .context("looking up usernames by handle")
    };
    match tokio::time::timeout(USERNAME_LOOKUP_TIMEOUT, lookup).await {
        Ok(usernames) => usernames,
        Err(_elapsed) => Err(anyhow!(
            "username lookup timed out after {USERNAME_LOOKUP_TIMEOUT:?}"
        )),
    }
}

/// The id of the watch-chat room for `playname`'s runs of `game`, creating
/// the room when this is the first time anyone needs it.
async fn watch_room_id(db: &Db, game: SpectateGame, playname: &str) -> Result<Uuid> {
    let client = db.get().await.context("getting db client")?;
    let room = ChatRoom::get_or_create_watch_room(&client, game.watch_door(), playname)
        .await
        .context("ensuring watch chat room")?;
    Ok(room.id)
}

#[cfg(test)]
#[path = "svc_test.rs"]
mod svc_test;
