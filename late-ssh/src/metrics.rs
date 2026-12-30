use late_core::models::article::NewsShareReward;
use late_core::models::chat_message_gild::GildTier;
use late_core::models::chat_room::WatchDoor;
use late_core::models::chips::Difficulty;
use late_core::models::daily_streak::StreakDay;
use late_core::models::door_opening::DoorCard;
use late_core::models::leaderboard::DailyPuzzle;
use late_core::models::media_queue_item::SongQueueReward;
use late_core::models::user::RadioStation;

use crate::app::activity::event::ActivityGame;
use crate::app::arcade::share::ShareCardKind;
use crate::app::arcade::sliding_puzzle::svc::SlidingPuzzleArtLoad;
use crate::app::artboard::gallery::svc::{GalleryCardOutcome, VoteCallOutcome};
use crate::app::audio::client_state::ClientPlatform;
use crate::app::audio::nudge::RadioNudgeSpot;
use crate::app::audio::radio_meta::polled::PolledFeed;
use crate::app::audio::radio_meta::svc::PollOutcome;
use crate::app::audio::svc::{BoothFavoriteOutcome, ThumbnailFetch};
use crate::app::bonsai::state::BonsaiAction;
use crate::app::bonsai::svc::BonsaiActionResult;
use crate::app::calendar::svc::{CalendarAnnouncement, CalendarOp, CalendarWrite};
use crate::app::chat::headline::Headline;
use crate::app::chat::news::svc::{
    BodyFetchOutcome, NewsCardOutcome, NewsSaveOutcome, NewsThumbnailFetch, XMediaLookup,
};
use crate::app::chat::svc::{GildRefusal, SendRefusal};
use crate::app::clubhouse::nightcap::svc::{NightcapHouseFailure, NightcapOrderResult};
use crate::app::clubhouse::state::Tutorial;
use crate::app::clubhouse::whats_next::state::Answer as WhatsNextAnswer;
use crate::app::comeback::state::{Beat as ComebackBeat, Moment as ComebackMoment};
use crate::app::common::primitives::Screen;
use crate::app::deadchannel::haunt::state::GateVerdict;
use crate::app::door::ingest::svc::DoorKind;
use crate::app::door::realm::svc::{
    RealmChatRoomAttach, RealmFightResult, RealmNightOutcome, RealmOrderOutcome, RealmPayout,
    RealmSeasonOpen, RealmSnapshotRowError,
};
use crate::app::door::zork::protocol::{Action as ZorkAction, Edition as ZorkEdition};
use crate::app::games::chips::svc::{GiftDrinkRefusal, RoundRefusal};
use crate::app::leaderboard::svc::AwardAnnouncementOutcome;
use crate::app::lobby::daily::svc::{DailyWinPayout, PoolShotOutcome, SnapshotRowError};
use crate::app::pet::spar::svc::{SparBellLabel, SparCornerLabel, SparPayoutLabel, SparStartLabel};
use crate::app::pet::svc::{PetAction, PetActionResult, TreatBeat, VisitBeat};
use crate::app::pot::svc::{PotRefusal, PotReminderOutcome};
use crate::app::presence::svc::PulseSampleOutcome;
use crate::app::referral::svc::{NewcomerMinuteResult, ReferralAttachOutcome, ReferralSettlement};
use crate::app::video::state::{StreamPicture, StreamPlace, WatchOutcome, WatchSource};
use crate::ircd::conn::{IrcHistoryOutcome, IrcHistoryRequest};
use crate::paired_clients::StreamSound;
use crate::pg_listener::Refresh;
use crate::terminal_probe::ProbeBacklog;
use late_core::models::article_body::BodyStatus;
use late_core::models::calendar::CalendarRefusalKind;
use late_core::models::referral::ReferralSource;

/// What put the away screensaver up (`App::sync_away`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreensaverTrigger {
    /// Thirty quiet minutes (`common::away::AWAY_AFTER`).
    Idle,
    /// `/brb`.
    Brb,
}

/// What a chunk of a session's SSH output was: a drawn frame (the ratatui
/// diff) or a terminal command written after it (image transmissions, OSC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputKind {
    Frame,
    Command,
}

/// Why the render loop drew a frame. The loop can only distinguish its two
/// wake sources; event-driven renders currently ride the world tick, so they
/// count as `WorldTick` until the loop becomes event-driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderReason {
    /// Keystroke or resize, rendered without advancing world time.
    Input,
    /// The 66ms world tick, which advanced animations first.
    WorldTick,
}

/// How a chat-translation request resolved. `Translated` and `SameLanguage`
/// are the variants that spent an API call; the others are the cache and the
/// guardrails doing their job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslationResult {
    CacheHit,
    Translated,
    /// The model judged the message already in the target language; cached,
    /// renders as nothing.
    SameLanguage,
    Failed,
    CapExhausted,
    Stale,
}

/// How a request for a chat video's one-line description resolved.
/// `Written` and `Nothing` are the variants that spent the calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoBlurbResult {
    CacheHit,
    Written,
    /// The video has no description, or one that says nothing about it;
    /// kept, renders as nothing.
    Nothing,
    CapExhausted,
    /// AI or the YouTube Data API is unconfigured for this deployment.
    Unavailable,
    /// The video's claim is out: another replica is asking, or a call
    /// failed inside the claim's ten minutes.
    ClaimedElsewhere,
    Failed,
}

/// How a `/summary` catch-up request resolved. `Summarized` is the variant
/// that spent an API call; the rest are the guardrails and the empty case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummaryResult {
    Summarized,
    /// Nothing in the window to summarize; no call spent.
    Empty,
    /// Collapsed into a request already running for the same user and room.
    InFlight,
    Cooldown,
    CapExhausted,
    /// AI is disabled or unconfigured for this deployment.
    Unavailable,
    Failed,
}

/// How one write to @bartender's memory of a patron resolved
/// (`app/ai/bartender_memory.rs`). The failures are the ones nobody else
/// sees: an exchange is stored off the reply path, and a failed remember or
/// wipe gets no line in the room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BartenderMemoryWrite {
    /// An exchange kept once the patron's tail closed.
    ExchangeStored,
    /// A "remember" request written down.
    RequestedStored,
    /// Either kind, turned away: the patron said "forget me" after it.
    TurnedAway,
    /// Either kind, already stored for that message.
    AlreadyStored,
    /// "forget me" landed, whether or not there was anything to wipe.
    Wiped,
    ExchangeFailed,
    RequestedFailed,
    WipeFailed,
}

/// How one post of the herald (`app/herald`) resolved. `Posted` is the
/// variant that spent the instance's calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeraldPostResult {
    Posted,
    /// Nothing to post in the slot that day, or nothing clean.
    Skipped,
    /// Another replica held the slot's claim.
    Lost,
    Failed,
}

/// How one network's leg of the herald's post went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeraldDeliveryResult {
    Delivered,
    Failed,
}

/// What the herald's look (`app/herald/look.rs`) came to, once per look
/// it runs: a day's fresh pick or an admin's preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeraldLookResult {
    /// The model saw nothing to warn about.
    Clean,
    /// The model put a warning on the picture: it stays unposted.
    Warned,
    /// AI is off, so nobody looked. It stays unposted.
    Unseen,
    /// A card late.sh drew from its own words (the week's scoreboard, the
    /// paper's front page): nothing for the model to see, so no call.
    Drawn,
    /// The call failed or answered nothing usable: the post fails, and the next
    /// check asks again.
    Failed,
}

/// What the herald's brief (`app/herald/brief.rs`) came to, once per
/// announcement it words: a day's fresh pick or an admin's preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeraldBriefResult {
    /// The model compressed the note.
    Model,
    /// AI is off: the note as written, cut.
    AsWritten,
    /// The model failed: the note as written, cut.
    Failed,
}

/// What the herald's write-up (`app/herald/writeup.rs`) came to, once per
/// project it asks about: a day's fresh pick or an admin's preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeraldProjectResult {
    /// The model wrote the post.
    Written,
    /// The model turned the project down; the next one drawn is tried.
    Refused,
    /// AI is off: no project post.
    AiOff,
    /// The model failed: no project post, and the project stays owed.
    Failed,
}

/// What the herald's #lounge line for a posted project came to, once per
/// project post. `Failed` is lost: the post is settled and never retried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeraldLoungeResult {
    Posted,
    Failed,
}

/// How one roll call (`app/audio`, every `ROLL_CALL_INTERVAL` on every
/// replica) went: `Called` wrote this replica's online radio and YouTube
/// listeners down for the day, `Failed` stopped at the first listener it
/// could not write (the ones before it are written, and the next call
/// fills the gap: a listener already written is a no-op).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RollCallResult {
    Called,
    Failed,
}

/// Whether a door opened from the Games hub (`app/door/hub`) was written
/// to `door_openings`: `Failed` is one opening short in the paper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorOpeningResult {
    Recorded,
    Failed,
}

/// Whether the Games hub's payout timers (`app/door/hub`) were read when it
/// opened: `Failed` leaves the landings on the fixed window line alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayoutTimersRead {
    Loaded,
    Failed,
}

/// How one page of The Late Edition (`app/paper`) came off the press.
/// `Printed` is a page with text on it: a room page, READING and OUTSIDE
/// spent a model call for it, YESTERDAY is counted from late.sh's own rows
/// and spends none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaperPrintResult {
    Printed,
    /// Under the message threshold, or nothing to write about; no call.
    Quiet,
    /// Another replica held the claim; no call.
    Lost,
    Failed,
}

/// How a request to open the paper resolved. `Login`, `Command`, and
/// `Browse` (`←`/`→` in the open paper) are the ways a reader got it; the
/// rest are why they did not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaperOpenResult {
    Login,
    Command,
    Browse,
    /// Nothing printed for today's edition.
    Empty,
    /// `/paper YYYY-MM-DD` named an edition the press never printed.
    NotPrinted,
    /// This account's login pop for the edition was already claimed.
    AlreadyShown,
    Failed,
}

/// How one source's fetch in the nightly job press (`app/jobs`) went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobsFetchResult {
    Fetched,
    Failed,
    /// One item of a source (an HN comment, a Jobicy tag) that failed and
    /// was skipped; the rest of the source still lands.
    ItemSkipped,
}

/// How one posting's model read ended. Every variant but `Failed` settles
/// the row; `Failed` keeps it pending for the next night.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobsReadResult {
    Queued,
    Active,
    Dropped,
    Dead,
    Failed,
}

/// How a replica's check of the day's press run ended. `Ran` is the one
/// that spent the calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobsPressResult {
    Ran,
    /// Another replica holds or held the day's claim; nothing spent.
    Lost,
    Failed,
}

/// How a person's own write on the Jobs shelf ended: a posting saved, one
/// taken down, refused at the per-person cap, or failed in the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobsPostResult {
    Posted,
    Retracted,
    AtCap,
    Failed,
}

/// How a hang attempt on the Artboard gallery ended. `Hung` is the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GalleryHangResult {
    Hung,
    /// The account's pieces for the UTC day were already up.
    DailyCap,
    /// The same cells already hang this month.
    Duplicate,
    Failed,
}

/// How an applause toggle on a gallery piece ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GalleryApplauseResult {
    Applauded,
    Withdrawn,
    OwnPiece,
    NotFound,
    Closed,
    Failed,
}

/// How a hanger's own take-down resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GalleryTakeDownResult {
    TakenDown,
    NotFound,
    NotYours,
    Closed,
    Failed,
}

/// How a five-minute online-time flush resolved. `Failed` means the batch is
/// retained in memory for retry; a sustained run of failures is accruing time
/// that dies with the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnlineTimeFlushResult {
    Flushed,
    Failed,
}

/// One rung of the first-contact ladder actually reaching a person (GAME.md,
/// First contact). The two hit beats count won DB claims, never local dice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstContactBeat {
    GlitchBurst,
    NameFlicker,
    WhisperDelivered,
    /// The breakthrough played on a won invitation claim; the DM follows.
    Breakthrough,
    /// The invitation accepted: `/join #deadchannel` created the runner.
    RunnerCreated,
}

/// One fight command settling on the runner row (`deadchannel/fight`).
/// `Refused` is a command the row turned down (no rations, signal down,
/// the armorer's or patch's no); `Outfitted` is a piece bought at the
/// armorer; `Patched` is the signal bought back at patch; `SteppedDown`
/// is a fight started against the glyph a level down; `Deposited` and
/// `Withdrew` are the locker, `Borrowed` and `Repaid` the bits machine,
/// `Reset` the step off the ledge; `Failed` is the write not landing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FightBeat {
    Started,
    SteppedDown,
    /// A step onto a bright glyph's node.
    Bright,
    Resumed,
    /// A card played, the fight still on.
    Played,
    /// A turn ended, both standing.
    Round,
    /// A card drafted into the deck.
    Drafted,
    /// A rest on the road: the static out of the deck.
    Cleared,
    /// A cache on the road taken.
    Cached,
    Won,
    /// The Old Signal put down: a mark and the reset.
    Slain,
    Lost,
    Escaped,
    Outfitted,
    Patched,
    Deposited,
    Withdrew,
    Borrowed,
    Repaid,
    Reset,
    /// A glass poured at Dead Air.
    Drank,
    /// A piece bought off the blade cart.
    Carted,
    /// A draft inked at INK.
    Inked,
    /// A lounge glyph's leavings onto the sheet (`deadchannel/lounge`).
    Pocketed,
    /// A bet at the ring off the hand (`deadchannel/ring`).
    Staked,
    /// The ring's pay onto the hand: winnings, a refund, a purse.
    Collected,
    /// A bout fought: the sheet told, the gate cleared if one stood.
    RingFought,
    /// A step, a crossing or an answer turned down at the ring's gate: a
    /// marked runner at a draft level who has not fought their bout.
    RingOwed,
    /// A step onto the crossing: a sleeper on the row.
    Crossed,
    /// The sleeper's answer: the one who crossed them on the row.
    Answered,
    /// A rival put down.
    Ambushed,
    /// The signal dropped to a rival.
    Downed,
    Refused,
    Failed,
    /// The lookout beside an answer or a reload did not read; the
    /// answer stood, the session got an empty lookout.
    LookoutFailed,
}

/// One beat of the lounge spawns (`deadchannel/lounge`): a spawn landed,
/// a hit on it, it put down, it slipped away; a hitter paid, one with no
/// standing runner left unpaid, a pay that erred; a hit the row turned
/// down (already hit, nothing live, signal down), a hit that did not land;
/// a row that moved but could not be announced to the replicas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoungeBeat {
    Spawned,
    Hit,
    Slain,
    Slipped,
    Paid,
    PayLeft,
    PayFailed,
    HitRefused,
    HitFailed,
    NotifyFailed,
}

/// One beat of the ring (`deadchannel/ring`): a call made, turned down by
/// the row, accepted, declined, lapsed, or left unanswered and started as
/// a bout against the called runner's deck; a bet taken or turned down; a
/// round locked, a round the clock forced, a round resolved, a bout
/// ended; a fighter's end settled on their sheet, a bet paid, one whose
/// runner had left, a settle or a pay that erred; a deck set; a row that
/// moved but could not be announced; an ask that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingBeat {
    Called,
    CallRefused,
    Accepted,
    AcceptRefused,
    Declined,
    Expired,
    NoShow,
    Bet,
    BetRefused,
    Locked,
    TimedOut,
    Resolved,
    Ended,
    Settled,
    Paid,
    PayLeft,
    SettleFailed,
    DeckSet,
    Failed,
}

/// One beat of the atlas (`app/atlas`): a trip flown by hand, order by order;
/// a fight that ended, one of four; every deed of the house's log, once
/// each; what the clock brought in; the helm, taken, held or lost; a
/// refusal, by which rule said it; a failure, by what failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtlasBeat {
    SiteFound,
    Named,
    OutpostStarted,
    Delivered,
    OutpostStanding,
    VoyageLaunched,
    Jumped,
    SlippedPast,
    Scanned,
    /// A jump to the source, or a scan of it, before the house has its fix.
    HeardStatic,
    Searched,
    EventChosen,
    Faced,
    FightWon,
    FightLeft,
    FightFoeLeft,
    FightLost,
    VoyageDocked,
    HandedOver,
    SentOut,
    Bought,
    TowCalled,
    DockWork,
    ReportRead,
    Scouted,
    Lit,
    LockOpened,
    CrewLost,
    Wrecked,
    WreckRecovered,
    WentAdrift,
    FuelPassed,
    OutpostRaised,
    WaveBeaten,
    SectorHeld,
    SectorTakenBack,
    SectorsDim,
    SectorsLost,
    BearingTaken,
    FixMade,
    NightDone,
    VoiceBeaten,
    HeartBeaten,
    WorldOpened,
    SiegeOpened,
    SiegeHeld,
    SiegeLost,
    VoiceSilenced,
    VoiceReturned,
    HeartOpened,
    HeartShut,
    WorldEnded,
    ExpeditionWon,
    ExpeditionHeld,
    ExpeditionTookBack,
    ExpeditionEvent,
    ExpeditionStill,
    ExpeditionTurnedBack,
    ExpeditionAlreadyLit,
    ExpeditionStatic,
    CameHome,
    Towed,
    HelmTaken,
    HelmTakenOver,
    HelmHeld,
    HelmLost,
    RefusedHelm,
    RefusedDock,
    RefusedOutpost,
    RefusedNotAtTheHelm,
    RefusedNoFight,
    RefusedName,
    RefusedNoReport,
    CaptainLoadFailed,
    CaptainCommandFailed,
    HelmFailed,
    CheckpointFailed,
    HouseSettleFailed,
    NightFailed,
    PublicWriteFailed,
    EncounterUnreadable,
    CaptainUnreadable,
    ReportUnreadable,
    WreckUnreadable,
    SiegeUnreadable,
    DeedUnreadable,
}

/// What became of a sector of the atlas at the edge of the light.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtlasGround {
    Dimmed,
    Lost,
    Held,
    TakenBack,
}

/// The Old Signal's chips after a kill (`fight/svc.rs::pay_mark`): `Paid`
/// landed, `InsideMonth` is the 30-day gate refusing a second mark, `Failed`
/// is the grant erroring, the debt left on the row for the next touch to
/// retry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OldSignalPayout {
    Paid,
    InsideMonth,
    Failed,
}

/// A look written at the tailor's mirror (`app/deadchannel/tailor`):
/// `Worn` landed, `NoRunner` found no standing runner to dress, `Failed`
/// is the write not landing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TailorBeat {
    Worn,
    NoRunner,
    Failed,
}

/// A poster at PRINTS (`app/deadchannel/poster`): `Saved` and `Burned`
/// landed, `NoRunner` found no standing runner to hang it on or take it
/// off, `Failed` is the write not landing. The read when the panel opens:
/// `ReadFailed` is the wall not read (the panel cannot open on it),
/// `Undecodable` a stored poster that is no canvas (the panel opens on a
/// bare wall).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PosterBeat {
    Saved,
    Burned,
    NoRunner,
    Failed,
    ReadFailed,
    Undecodable,
}

/// What the presence wire did (`app/presence`): `Published` a notify
/// sent, `PublishFailed` one that did not land (the next heartbeat carries
/// it again), `Heard` another replica's batch folded in, `Rejected` a
/// payload that failed to parse, `Expired` a remote session dropped
/// because its replica went quiet (a dead replica, or a leaver missed
/// across a LISTEN reconnect).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceWire {
    Published,
    PublishFailed,
    Heard,
    Rejected,
    Expired,
}

/// Which presence records a replica counts (`app/presence`): `Local` its
/// own sessions, `All` every live record it holds, its own and every other
/// replica's. `All` should read the same on every replica.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceScope {
    Local,
    All,
}

/// A stage of a session's start, from TCP accept to the first frame on
/// the user's screen. `Total` is the whole span; the other three add up
/// to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStartStage {
    /// Accept to key accepted: SSH handshake plus the user lookup.
    Auth,
    /// Key accepted to the `App` built: channel and pty requests plus every
    /// preload in `pty_request`.
    Bootstrap,
    /// `App` built to the first frame written to the channel.
    FirstFrame,
    Total,
}

/// Whether the session's account was created by this connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionUser {
    New,
    Returning,
}

/// What the session's terminal sits behind: plain ssh, or the `late` CLI,
/// which passes the terminal's bytes through untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionClient {
    Ssh,
    Cli,
}

impl SessionClient {
    /// The `client` metric label, also the field the session wire summary
    /// logs (`ssh.rs`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Ssh => "ssh",
            Self::Cli => "cli",
        }
    }
}

/// One step of a drain handoff (`app/handoff`): the draining pod asked an idle
/// session's CLI to move, or a person asked from the quit modal, and the new
/// session was built on the resume point the CLI carried back. `Sent` plus
/// `Requested` minus `Resumed` is the moves that never landed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoffStage {
    Sent,
    /// A person pressed `r restart` in the quit modal, on any pod.
    Requested,
    Resumed,
    /// The CLI carried back a resume point this server cannot read (a format
    /// from another version); the session started as a fresh one.
    Unparsed,
}

/// How one terminal round-trip probe ended (`terminal_probe.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalProbeOutcome {
    Answered,
    /// No reply within the probe timeout.
    Unanswered,
}

/// What a paired CLI's latency sample timed (`late-cli/src/latency.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliLatencyKind {
    /// An SSH keepalive and its reply: the network and both SSH stacks,
    /// without the terminal.
    SshRtt,
    /// The server's status query leaving the CLI for the terminal, to the
    /// terminal's answer coming back: the user's terminal alone.
    Terminal,
}

/// Which board of a daily puzzle ended: the shared daily or a personal one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArcadeMode {
    Daily,
    Personal,
}

/// The difficulty of a finished Arcade board. `Single` is a game with one
/// board a day and no difficulty (Le Word, Rubik's Cube, Quartets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArcadeDifficulty {
    Easy,
    Medium,
    Hard,
    DrawOne,
    DrawThree,
    Single,
}

impl ArcadeDifficulty {
    /// The label of a board on one of the three shared tiers.
    pub const fn of(difficulty: Difficulty) -> Self {
        match difficulty {
            Difficulty::Easy => Self::Easy,
            Difficulty::Medium => Self::Medium,
            Difficulty::Hard => Self::Hard,
        }
    }
}

/// How an Arcade board ended. Only Le Word (out of guesses), Minesweeper
/// and Chess Puzzle (out of lives) and Quartets (out of strikes) can be
/// lost; the rest end solved or not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArcadeFinish {
    Won,
    Lost,
}

/// How one load of a database-claimed daily's puzzle and saved progress
/// ended (`arcade/daily_load.rs`), at connect, after a failed load, or at
/// the UTC rollover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArcadeDailyLoad {
    Loaded,
    Failed,
}

/// Whether a session's second of attention had a key press behind it
/// recently (`Active`) or is a terminal left open (`Idle`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Active,
    Idle,
}

/// How long the account behind a session has existed, for the counters
/// that split newcomers from regulars: its first day, its first week, or
/// older. Three buckets, so the series count stays fixed; the per-person
/// funnel stays a database question (`AUDIENCE.md`, Measuring).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tenure {
    DayOne,
    FirstWeek,
    Regular,
}

impl Tenure {
    /// The bucket an account created at `created` sits in at `now`.
    pub fn of(created: chrono::DateTime<chrono::Utc>, now: chrono::DateTime<chrono::Utc>) -> Self {
        let age = now.signed_duration_since(created);
        match age {
            age if age < chrono::Duration::days(1) => Self::DayOne,
            age if age < chrono::Duration::days(7) => Self::FirstWeek,
            _ => Self::Regular,
        }
    }
}

/// Where inside a screen a session's attention landed. Most screens are one
/// place (`Whole`); Home splits by what the chat pane shows, the Arcade and
/// the House Table by open game, Profiles by shelf, the Artboard by what
/// fills the board area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A one-place screen, the Arcade lobby, the House Table with no table
    /// open, a Home room not loaded yet, or an Artboard not yet joined.
    Whole,
    Home(HomeRoom),
    /// The open Arcade board or House Table game.
    Game(ActivityGame),
    /// The minefield, the Arcade's shared board, while it is the open one.
    Minefield,
    /// The Mural, the same shared board on its second game.
    Mural,
    /// The Quilt, the same shared board on its third.
    Quilt,
    /// The shared board while the house votes on the next one.
    BoardVote,
    MapShelf,
    PeopleShelf,
    JobsShelf,
    ArtboardCanvas,
    /// The gallery pane (a section's list or one piece) over the board.
    ArtboardGallery,
}

/// What fills Home: one kind of chat room or a synthetic rail entry. A kind,
/// never a room id, so the label set stays closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeRoom {
    /// #lounge, drawn as the Home card.
    Lounge,
    Language,
    PublicTopic,
    PrivateTopic,
    Dm,
    Deadchannel,
    /// A room whose kind has no name here yet.
    OtherRoom,
    Feeds,
    News,
    /// Any cyberspace entry: the feed, its notifications, a pinned room or
    /// C-Mail conversation.
    Cyberspace,
    Notifications,
    Discover,
    Showcase,
    Work,
}

/// How one attempt of a notify-driven re-read (`pg_listener::read_until_ok`)
/// ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshOutcome {
    Ok,
    Failed,
}

/// A runner going through the door after the ladder is done. Leaving keeps
/// the character (the row stays, `left_at` is stamped), so the two sides
/// are one counter: the gap between them is how many runners are standing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerDoor {
    /// `/leave #deadchannel`: the gate closed on every replica.
    Left,
    /// An invited rejoin brought a runner who had left back, same look.
    Returned,
}

/// How one bio screen (the first-contact eligibility gate's AI leg)
/// resolved. `Passed` and `Failed` are the verdicts that spent an API call
/// and landed; the rest are the reasons a claim produced no verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BioScreenOutcome {
    Passed,
    Failed,
    /// The model answered with nothing usable; the pending claim stays and
    /// is retried after the stale window.
    Unavailable,
    /// The call itself broke (network, API error).
    CallFailed,
    /// Another session on any replica already holds the claim.
    LostClaim,
    /// The bio changed while the call was in flight; the verdict was
    /// dropped and the new text gets its own screen.
    TextChanged,
}

/// Why an inbound SSH TCP connection was closed before the SSH handshake.
/// Every variant is a socket the accept loop dropped on the floor; none of
/// them ever reached russh, so they cost no permit, task, or buffers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SshRejectReason {
    /// The trusted proxy never delivered a PROXY protocol header in time.
    ProxyHeader,
    /// The per-IP attempt rate limiter refused the connection.
    RateLimited,
    /// The IP already holds `max_conns_per_ip` open connections.
    PerIpLimit,
    /// The global `max_conns_global` semaphore is exhausted.
    GlobalLimit,
}

/// How a viewer's watch stream of a live door game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorWatchOutcome {
    /// The host closed the stream: the game ended, or was never live.
    Closed,
    /// The viewer ended the watch: another rail row, leaving the hub with a
    /// preview, the off-screen window running out.
    Left,
    /// Connect, auth, or a broken frame stream.
    Failed,
}

/// How one Zork play session (one interpreter on the `late-zork` host)
/// ended, as the client's tick saw it. The exit statuses are the host's
/// contract (`door/zork/CONTEXT.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZorkSessionEnd {
    /// The player quit the story (exit 0).
    Quit,
    /// A checkpointed return to the menus (exit 20): RESTORE, or the save
    /// half of an edition switch.
    Returned,
    /// The selected save was invalid or unavailable (exit 21).
    SaveRejected,
    /// The host refused the launch for now (exit 75): another session of
    /// this account holds the game, or the host is shutting down.
    Busy,
    /// Any other exit status, or the channel closing without one: the
    /// interpreter or the host bridge broke.
    Crashed,
    /// Connect, auth, or the launch request failed, or the stream broke.
    ConnectFailed,
    /// Twenty minutes without game input; the client closed the session.
    Idle,
}

/// How a switch away from a live Zork game (another edition, a manual load,
/// a new game) resolved. The old game must checkpoint and exit before the
/// next one starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZorkSwitchResult {
    /// The old game checkpointed and the next one launched.
    Switched,
    /// The old game closed without a successful checkpoint exit.
    SaveFailed,
    /// No exit within the return timeout; the old game stays open.
    TimedOut,
}

/// How a read of the account's six Zork save slots (the menu's metadata,
/// its own `list` request) resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZorkCatalogueRead {
    Read,
    Failed,
}

/// What F3 did on a player's own Zork game: type the newest command a
/// watcher suggested into the story's prompt, or nothing, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZorkSuggestion {
    /// The suggestion went onto the empty prompt line.
    Typed,
    /// The story was not at an empty prompt (the player was typing, a
    /// confirmation or pagination was up), so nothing was typed.
    NotAtPrompt,
    /// No fresh suggestion was waiting.
    NoneWaiting,
}

/// The band count a paired CLI's `viz` frame arrived with. CLIs from before
/// the 16-band analyzer send 8, which the pair socket stretches to 16.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VizWireBands {
    Eight,
    Sixteen,
}

#[cfg(feature = "otel")]
mod inner {
    use super::{AtlasBeat, AtlasGround};
    use std::sync::{Arc, OnceLock};

    use late_core::models::user::{AsciiPiece, AsciiSelection};

    use opentelemetry::{
        KeyValue, global,
        metrics::{Counter, Gauge, Histogram, ObservableGauge, UpDownCounter},
    };
    use tokio::sync::Semaphore;

    use crate::app::activity::event::GameFamily;
    use crate::app::clubhouse::whats_next::state::Choice as WhatsNextChoice;

    use super::BartenderMemoryWrite;
    use super::BoothFavoriteOutcome;
    use super::DoorKind;
    use super::GalleryCardOutcome;
    use super::Headline;
    use super::HomeRoom;
    use super::PosterBeat;
    use super::PulseSampleOutcome;
    use super::RadioNudgeSpot;
    use super::ScreensaverTrigger;
    use super::ShareCardKind;
    use super::SlidingPuzzleArtLoad;
    use super::StreakDay;
    use super::VoteCallOutcome;
    use super::WhatsNextAnswer;
    use super::{
        ActivityGame, ArcadeDailyLoad, ArcadeDifficulty, ArcadeFinish, ArcadeMode,
        AwardAnnouncementOutcome, BioScreenOutcome, DailyPuzzle, DailyWinPayout, DoorCard,
        DoorOpeningResult, DoorWatchOutcome, FightBeat, FirstContactBeat, GalleryApplauseResult,
        GalleryHangResult, GalleryTakeDownResult, GateVerdict, GiftDrinkRefusal, GildRefusal,
        GildTier, HeraldBriefResult, HeraldDeliveryResult, HeraldLookResult, HeraldLoungeResult,
        HeraldPostResult, HeraldProjectResult, JobsFetchResult, JobsPostResult, JobsPressResult,
        JobsReadResult, LoungeBeat, NewsShareReward, NightcapHouseFailure, NightcapOrderResult,
        OldSignalPayout, OnlineTimeFlushResult, OutputKind, PaperOpenResult, PaperPrintResult,
        PayoutTimersRead, Place, PoolShotOutcome, PotRefusal, PotReminderOutcome, Presence,
        PresenceScope, PresenceWire, RadioStation, RealmChatRoomAttach, RealmFightResult,
        RealmNightOutcome, RealmOrderOutcome, RealmPayout, RealmSeasonOpen, RealmSnapshotRowError,
        Refresh, RefreshOutcome, RenderReason, RingBeat, RollCallResult, RoundRefusal, RunnerDoor,
        Screen, SendRefusal, SessionStartStage, SessionUser, SnapshotRowError, SongQueueReward,
        SshRejectReason, SummaryResult, TailorBeat, ThumbnailFetch, TranslationResult,
        VideoBlurbResult, VizWireBands, WatchDoor,
    };
    use super::{
        BodyFetchOutcome, BodyStatus, StreamPicture, StreamPlace, StreamSound, WatchOutcome,
        WatchSource,
    };
    use super::{BonsaiAction, BonsaiActionResult};
    use super::{CalendarAnnouncement, CalendarOp, CalendarRefusalKind, CalendarWrite};
    use super::{
        CliLatencyKind, ClientPlatform, HandoffStage, ProbeBacklog, SessionClient,
        TerminalProbeOutcome,
    };
    use super::{ComebackBeat, ComebackMoment};
    use super::{IrcHistoryOutcome, IrcHistoryRequest};
    use super::{NewcomerMinuteResult, ReferralAttachOutcome, ReferralSettlement, ReferralSource};
    use super::{NewsCardOutcome, NewsSaveOutcome, NewsThumbnailFetch, XMediaLookup};
    use super::{PetAction, PetActionResult, TreatBeat, VisitBeat};
    use super::{PollOutcome, PolledFeed};
    use super::{SparBellLabel, SparCornerLabel, SparPayoutLabel, SparStartLabel};
    use super::{Tenure, Tutorial};
    use super::{
        ZorkAction, ZorkCatalogueRead, ZorkEdition, ZorkSessionEnd, ZorkSuggestion,
        ZorkSwitchResult,
    };
    use crate::app::bonsai::state::BranchAction;
    use crate::app::chat::news::body::BodyFetchFailure;
    use crate::app::referral::state::AttachRefusal;

    fn meter() -> opentelemetry::metrics::Meter {
        global::meter("late-ssh")
    }

    fn render_reason_label(reason: RenderReason) -> &'static str {
        match reason {
            RenderReason::Input => "input",
            RenderReason::WorldTick => "tick",
        }
    }

    fn game_label(game: ActivityGame) -> &'static str {
        match game {
            ActivityGame::Asterion => "asterion",
            ActivityGame::Blackjack => "blackjack",
            ActivityGame::Brogue => "brogue",
            ActivityGame::Chess => "chess",
            ActivityGame::ChessPuzzle => "chess_puzzle",
            ActivityGame::WordWheel => "word_wheel",
            ActivityGame::Quartets => "quartets",
            ActivityGame::Darkroom => "darkroom",
            ActivityGame::Dcss => "dcss",
            ActivityGame::GreenDragon => "greendragon",
            ActivityGame::LeWord => "le_word",
            ActivityGame::Minesweeper => "minesweeper",
            ActivityGame::Mud => "mud",
            ActivityGame::Nethack => "nethack",
            ActivityGame::Netwalk => "netwalk",
            ActivityGame::Nonogram => "nonogram",
            ActivityGame::Poker => "poker",
            ActivityGame::Realm => "realm",
            ActivityGame::RubiksCube => "rubiks_cube",
            ActivityGame::SlidingPuzzle => "sliding_puzzle",
            ActivityGame::Sshattrick => "sshattrick",
            ActivityGame::Ssnake => "ssnake",
            ActivityGame::Solitaire => "solitaire",
            ActivityGame::Sudoku => "sudoku",
            ActivityGame::TicTacToe => "tictactoe",
            ActivityGame::Lateris => "tetris",
            ActivityGame::TwentyFortyEight => "2048",
            ActivityGame::Tron => "tron",
            ActivityGame::Snake => "snake",
            ActivityGame::Traffic => "traffic",
        }
    }

    fn ssh_connections_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_connections_total")
                .with_description("Total inbound SSH connections accepted by the server")
                .build()
        })
    }

    fn ssh_sessions_active() -> &'static UpDownCounter<i64> {
        static METRIC: OnceLock<UpDownCounter<i64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .i64_up_down_counter("late_ssh_sessions_active")
                .with_description("Current number of authenticated active SSH sessions")
                .build()
        })
    }

    fn ws_pair_success_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_ws_pair_success_total")
                .with_description("Successful CLI/webview websocket pair connections")
                .build()
        })
    }

    fn ws_pair_rejected_unknown_token_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_ws_pair_rejected_unknown_token_total")
                .with_description(
                    "Websocket pair attempts rejected because no live session owned the token",
                )
                .build()
        })
    }

    fn pair_viz_frames_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pair_viz_frames_total")
                .with_description("Spectrum frames accepted from paired CLIs, by wire band count")
                .build()
        })
    }

    fn cli_pair_usage_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_cli_pair_usage_total")
                .with_description("Total CLI pair sessions by SSH mode and client platform")
                .build()
        })
    }

    fn cli_pair_active() -> &'static UpDownCounter<i64> {
        static METRIC: OnceLock<UpDownCounter<i64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .i64_up_down_counter("late_ssh_cli_pair_active")
                .with_description(
                    "Current active CLI pair sessions by SSH mode and client platform",
                )
                .build()
        })
    }

    fn renders_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_renders_total")
                .with_description("Frames actually drawn, by render loop wake reason")
                .build()
        })
    }

    fn renders_skipped_clean_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_renders_skipped_clean_total")
                .with_description(
                    "Render passes skipped because neither input nor the world tick changed visible state",
                )
                .build()
        })
    }

    fn render_frame_drops_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_render_frame_drops_total")
                .with_description("Frames dropped because the SSH channel was busy")
                .build()
        })
    }

    fn frame_bytes() -> &'static Histogram<u64> {
        static METRIC: OnceLock<Histogram<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_histogram("late_ssh_frame_bytes")
                .with_description(
                    "Bytes of each drawn frame handed to the SSH channel, by render reason",
                )
                .with_unit("By")
                .with_boundaries(vec![
                    64.0, 256.0, 1024.0, 4096.0, 8192.0, 16384.0, 32768.0, 65536.0, 131072.0,
                    262144.0, 524288.0, 1048576.0,
                ])
                .build()
        })
    }

    fn session_output_bytes_per_second() -> &'static Histogram<f64> {
        static METRIC: OnceLock<Histogram<f64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .f64_histogram("late_ssh_session_output_bytes_per_second")
                .with_description(
                    "One session's SSH output rate (frames and terminal commands), one sample per session per 10 s window",
                )
                .with_boundaries(vec![
                    128.0, 512.0, 1024.0, 2048.0, 4096.0, 8192.0, 16384.0, 32768.0, 65536.0,
                    131072.0, 262144.0, 524288.0, 1048576.0,
                ])
                .build()
        })
    }

    fn output_bytes_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_output_bytes_total")
                .with_description(
                    "Bytes handed to the SSH channel, by the screen and place the session was on, whether anyone was at the keys, and frame or terminal command",
                )
                .build()
        })
    }

    fn terminal_probes_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_terminal_probes_total")
                .with_description(
                    "Terminal round-trip probes (DSR status queries), by client and whether the terminal answered",
                )
                .build()
        })
    }

    fn terminal_rtt_seconds() -> &'static Histogram<f64> {
        static METRIC: OnceLock<Histogram<f64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .f64_histogram("late_ssh_terminal_rtt_seconds")
                .with_description(
                    "Server write to the user's terminal answering, by client and the bytes the session wrote in the second before the probe",
                )
                .with_unit("s")
                .with_boundaries(TRIP_BOUNDARIES.to_vec())
                .build()
        })
    }

    fn cli_latency_seconds() -> &'static Histogram<f64> {
        static METRIC: OnceLock<Histogram<f64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .f64_histogram("late_ssh_cli_latency_seconds")
                .with_description(
                    "Round trips a paired CLI timed: ssh_rtt is the transport alone, terminal is the user's terminal alone",
                )
                .with_unit("s")
                .with_boundaries(TRIP_BOUNDARIES.to_vec())
                .build()
        })
    }

    /// Shared by the two round-trip histograms so the CLI's split lines up
    /// with the server's whole trip bucket for bucket.
    const TRIP_BOUNDARIES: [f64; 16] = [
        0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.15, 0.2, 0.3, 0.5, 0.75, 1.0, 2.0, 5.0, 10.0, 30.0,
    ];

    fn render_stall_skips_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_render_stall_skips_total")
                .with_description(
                    "Render passes skipped because a session's unacked SSH output exceeded the budget",
                )
                .build()
        })
    }

    fn render_stall_disconnects_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_render_stall_disconnects_total")
                .with_description(
                    "Sessions disconnected after staying over the SSH output budget too long",
                )
                .build()
        })
    }

    fn render_input_budget_hits_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_render_input_budget_hits_total")
                .with_description(
                    "Render passes that stopped draining input at the per-pass budget with input still queued",
                )
                .build()
        })
    }

    fn render_pass_seconds() -> &'static Histogram<f64> {
        static METRIC: OnceLock<Histogram<f64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .f64_histogram("late_ssh_render_pass_seconds")
                .with_description(
                    "Time one render pass held the app lock (input drain, tick, draw), by render reason and the screen it ended on",
                )
                .with_unit("s")
                .with_boundaries(vec![
                    0.001, 0.002, 0.004, 0.008, 0.016, 0.033, 0.066, 0.132, 0.25, 0.5, 1.0,
                ])
                .build()
        })
    }

    fn chat_messages_sent_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_chat_messages_sent_total")
                .with_description("Chat messages successfully sent")
                .build()
        })
    }

    fn chat_headlines_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_chat_headlines_total")
                .with_description("Headlines the house posted and pinned, by kind")
                .build()
        })
    }

    fn chat_messages_edited_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_chat_messages_edited_total")
                .with_description("Chat messages successfully edited")
                .build()
        })
    }

    fn gild_tier_label(tier: GildTier) -> &'static str {
        match tier {
            GildTier::Bronze => "bronze",
            GildTier::Silver => "silver",
            GildTier::Gold => "gold",
        }
    }

    fn gild_refusal_label(refusal: GildRefusal) -> &'static str {
        match refusal {
            GildRefusal::MessageNotFound => "message_not_found",
            GildRefusal::NotAMember => "not_a_member",
            GildRefusal::NotPublic => "not_public",
            GildRefusal::GameRoom => "game_room",
            GildRefusal::SelfGild => "self_gild",
            GildRefusal::BotAuthor => "bot_author",
            GildRefusal::OnCooldown => "on_cooldown",
            GildRefusal::AlreadyGilded => "already_gilded",
            GildRefusal::HeldHigher => "held_higher",
            GildRefusal::InsufficientChips => "insufficient_chips",
        }
    }

    fn send_refusal_label(refusal: &SendRefusal) -> &'static str {
        match refusal {
            SendRefusal::NotAMember => "not_a_member",
            SendRefusal::Banned => "banned",
            SendRefusal::AnnouncementsAdminOnly => "announcements_admin_only",
            SendRefusal::ReportOnly(_) => "report_only",
            SendRefusal::SlowMode { .. } => "slow_mode",
            SendRefusal::LinkCooldown { .. } => "link_cooldown",
            SendRefusal::TooLong { .. } => "too_long",
        }
    }

    fn bonsai_action_label(action: BonsaiAction) -> &'static str {
        match action {
            BonsaiAction::Water => "water",
            BonsaiAction::Branch(BranchAction::Bend { .. }) => "bend",
            BonsaiAction::Branch(BranchAction::Prune) => "prune",
            BonsaiAction::Branch(BranchAction::Split) => "split",
            BonsaiAction::Branch(BranchAction::Pinch) => "pinch",
        }
    }

    fn bonsai_action_result_label(result: BonsaiActionResult) -> &'static str {
        match result {
            BonsaiActionResult::Stored => "stored",
            BonsaiActionResult::Refused => "refused",
            BonsaiActionResult::Failed => "failed",
        }
    }

    fn bonsai_actions_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_bonsai_actions_total")
                .with_description("Bonsai care actions, by action and how they settled")
                .build()
        })
    }

    fn pet_action_label(action: PetAction) -> &'static str {
        match action {
            PetAction::Pat => "pat",
            PetAction::CountDay => "count_day",
            PetAction::Hatch => "hatch",
            PetAction::Grow => "grow",
            PetAction::Earn => "earn",
            PetAction::Give => "give",
            PetAction::Play => "play",
            PetAction::SeenVisits => "seen_visits",
            PetAction::Species => "species",
            PetAction::Reset => "reset",
            PetAction::VisitPat => "visit_pat",
            PetAction::VisitCall => "visit_call",
        }
    }

    fn pet_action_result_label(result: PetActionResult) -> &'static str {
        match result {
            PetActionResult::Stored => "stored",
            PetActionResult::Refused => "refused",
            PetActionResult::Failed => "failed",
        }
    }

    fn pet_treat_beat_label(beat: TreatBeat) -> &'static str {
        match beat {
            TreatBeat::Earned => "earned",
            TreatBeat::Given => "given",
            TreatBeat::Refused => "refused",
        }
    }

    fn pet_visit_beat_label(beat: VisitBeat) -> &'static str {
        match beat {
            VisitBeat::Pat => "pat",
            VisitBeat::Call => "call",
            VisitBeat::Refused => "refused",
        }
    }

    fn pet_actions_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pet_actions_total")
                .with_description("Pet commands and visits, by action and how they settled")
                .build()
        })
    }

    fn pet_days_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pet_days_total")
                .with_description("Days together counted: an owner's first key of a UTC day")
                .build()
        })
    }

    fn pet_stage_ups_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pet_stage_ups_total")
                .with_description("Pets entering a stage, by the stage entered")
                .build()
        })
    }

    fn pet_treats_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pet_treats_total")
                .with_description("Pet treats, by kind and beat (earned, given, refused)")
                .build()
        })
    }

    fn pet_visits_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pet_visits_total")
                .with_description("Visits to someone else's pet, by beat (pat, call, refused)")
                .build()
        })
    }

    fn pet_spar_start_label(outcome: SparStartLabel) -> &'static str {
        match outcome {
            SparStartLabel::Friendly => "friendly",
            SparStartLabel::Claim => "claim",
            SparStartLabel::Title => "title",
            SparStartLabel::Refused => "refused",
            SparStartLabel::Failed => "failed",
        }
    }

    fn pet_spar_corner_label(outcome: SparCornerLabel) -> &'static str {
        match outcome {
            SparCornerLabel::Picked => "picked",
            SparCornerLabel::Refused => "refused",
            SparCornerLabel::Failed => "failed",
        }
    }

    fn pet_spar_bell_label(outcome: SparBellLabel) -> &'static str {
        match outcome {
            SparBellLabel::Rolled => "rolled",
            SparBellLabel::Already => "already",
            SparBellLabel::Failed => "failed",
        }
    }

    fn pet_spar_bells_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pet_spar_bells_total")
                .with_description(
                    "Bells rung on a pet spar by this replica, by how they settled (it rolled the bout, another replica already had, failed)",
                )
                .build()
        })
    }

    fn pet_spar_payout_label(outcome: SparPayoutLabel) -> &'static str {
        match outcome {
            SparPayoutLabel::Paid => "paid",
            SparPayoutLabel::Already => "already",
            SparPayoutLabel::Failed => "failed",
        }
    }

    fn pet_spar_payouts_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pet_spar_payouts_total")
                .with_description(
                    "Pet spar stake payouts tried by this replica, by how they settled (it paid the stakes, another replica already had, failed)",
                )
                .build()
        })
    }

    fn pet_spars_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pet_spars_total")
                .with_description(
                    "/spar requests, by how they settled (the stake of one that started, refused, failed)",
                )
                .build()
        })
    }

    fn pet_spar_corners_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pet_spar_corners_total")
                .with_description("Corner picks on a pet spar, by how they settled")
                .build()
        })
    }

    fn round_refusal_label(refusal: RoundRefusal) -> &'static str {
        match refusal {
            RoundRefusal::EmptyHouse => "empty_house",
            RoundRefusal::AllHolding => "all_holding",
            RoundRefusal::InsufficientChips { .. } => "insufficient_chips",
        }
    }

    fn gift_drink_refusal_label(refusal: GiftDrinkRefusal) -> &'static str {
        match refusal {
            GiftDrinkRefusal::UnknownRecipient => "unknown_recipient",
            GiftDrinkRefusal::SelfGift => "self_gift",
            GiftDrinkRefusal::BotRecipient => "bot_recipient",
            GiftDrinkRefusal::AllHolding => "all_holding",
            GiftDrinkRefusal::InsufficientChips => "insufficient_chips",
        }
    }

    fn ssnake_chips_withheld_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_ssnake_chips_withheld_total")
                .with_description(
                    "Super Snake winnings not banked because the player hit the daily limit",
                )
                .build()
        })
    }

    fn poker_loss_limit_refusals_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_poker_loss_limit_refusals_total")
                .with_description("Poker seats refused because the player hit the daily loss limit")
                .build()
        })
    }

    fn gift_drinks_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_gift_drinks_total")
                .with_description("Drinks left on one named patron's tab that settled")
                .build()
        })
    }

    fn gift_drink_chips_burned_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_gift_drink_chips_burned_total")
                .with_description("Chips destroyed by gift drinks (the whole price)")
                .build()
        })
    }

    fn gift_drinks_refused_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_gift_drinks_refused_total")
                .with_description("Gift drinks refused, by reason (none were charged)")
                .build()
        })
    }

    fn rounds_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_rounds_total")
                .with_description("Rounds bought for the house that settled")
                .build()
        })
    }

    fn round_drinks_granted_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_round_drinks_granted_total")
                .with_description("Drink credits handed out by rounds")
                .build()
        })
    }

    fn round_drinks_cashed_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_round_drinks_cashed_total")
                .with_description(
                    "Round credits actually drunk (the gap against granted is what expired)",
                )
                .build()
        })
    }

    fn round_chips_burned_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_round_chips_burned_total")
                .with_description("Chips destroyed by rounds (the whole price)")
                .build()
        })
    }

    fn rounds_refused_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_rounds_refused_total")
                .with_description("Rounds refused, by reason (none were charged)")
                .build()
        })
    }

    fn nightcap_order_label(result: NightcapOrderResult) -> &'static str {
        match result {
            NightcapOrderResult::Poured => "poured",
            NightcapOrderResult::Comped => "comped",
            NightcapOrderResult::Bounced => "bounced",
            NightcapOrderResult::Failed => "failed",
        }
    }

    fn nightcap_orders_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_nightcap_orders_total")
                .with_description("Single-drink orders at the Nightcap bar, by how they settled")
                .build()
        })
    }

    fn nightcap_house_failure_label(failure: NightcapHouseFailure) -> &'static str {
        match failure {
            NightcapHouseFailure::CreditCount => "credit_count",
            NightcapHouseFailure::HouseLine => "house_line",
        }
    }

    fn nightcap_house_failures_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_nightcap_house_failures_total")
                .with_description(
                    "Nightcap off-thread work that failed (a stale free-drink count, a house line never posted), by which",
                )
                .build()
        })
    }

    fn pot_refusal_label(refusal: PotRefusal) -> &'static str {
        match refusal {
            PotRefusal::Closed => "closed",
            PotRefusal::CapReached { .. } => "cap_reached",
            PotRefusal::InsufficientChips { .. } => "insufficient_chips",
        }
    }

    fn field_refusal_label(refusal: crate::app::field::svc::FieldRefusal) -> &'static str {
        use crate::app::field::svc::FieldRefusal;
        match refusal {
            FieldRefusal::BoardMoved => "board_moved",
            FieldRefusal::AlreadyOpen => "already_open",
            FieldRefusal::Flagged { .. } => "flagged",
            FieldRefusal::NothingThere => "nothing_there",
            FieldRefusal::DigitSeen { .. } => "digit_seen",
            FieldRefusal::DigitTried { .. } => "digit_tried",
            FieldRefusal::VoteClosed => "vote_closed",
            FieldRefusal::RationSpent { .. } => "ration_spent",
            FieldRefusal::CraterToday { .. } => "crater_today",
            FieldRefusal::MarkCap { .. } => "mark_cap",
            FieldRefusal::NotOpenYet { .. } => "not_open_yet",
        }
    }

    fn atlas_ground_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_atlas_ground_total")
                .with_description("atlas sectors gone dim, lost to the dark, held and taken back")
                .build()
        })
    }

    fn atlas_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_atlas_total")
                .with_description(
                    "atlas trips, fights, landings, finds, outposts, sieges, refusals and failures, by beat",
                )
                .build()
        })
    }

    fn field_opens_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_field_opens_total")
                .with_description(
                    "Opens asked of the house field, by result (opened, crater, refused, failed) and, for a refusal, its reason; a refusal spent nothing",
                )
                .build()
        })
    }

    fn field_cells_opened_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_field_cells_opened_total")
                .with_description("Cells uncovered on the house field, floods counted whole")
                .build()
        })
    }

    fn field_openings_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_field_openings_total")
                .with_description("House field openings due for #lounge, by how the claim ended")
                .build()
        })
    }

    fn field_boards_cleared_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_field_boards_cleared_total")
                .with_description("House field boards cleared, by game; each opens a vote")
                .build()
        })
    }

    fn field_boards_raised_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_field_boards_raised_total")
                .with_description("House field boards raised by a vote, by game")
                .build()
        })
    }

    fn field_votes_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_field_votes_total")
                .with_description("Votes on the next house field board, by result and game")
                .build()
        })
    }

    fn field_rewards_paid_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_field_rewards_paid_total")
                .with_description("Hands paid their share of a cleared house field board")
                .build()
        })
    }

    fn field_marks_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_field_marks_total")
                .with_description(
                    "Marks asked of the house field, by result (flag, question, cleared, refused, failed) and, for a refusal, its reason",
                )
                .build()
        })
    }

    fn pot_tickets_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pot_tickets_total")
                .with_description("Pot tickets bought")
                .build()
        })
    }

    fn pot_chips_in_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pot_chips_in_total")
                .with_description("Chips paid into pots for tickets")
                .build()
        })
    }

    fn pot_buys_refused_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pot_buys_refused_total")
                .with_description("Pot ticket buys refused, by reason (none were charged)")
                .build()
        })
    }

    fn pot_draws_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pot_draws_total")
                .with_description("Pots drawn with a winner")
                .build()
        })
    }

    fn pot_tickets_drawn_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pot_tickets_drawn_total")
                .with_description("Tickets in the field at each pot draw")
                .build()
        })
    }

    fn pot_chips_out_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pot_chips_out_total")
                .with_description("Chips paid out by pot draws; the gap to chips_in is the burn")
                .build()
        })
    }

    fn pot_reminder_label(outcome: PotReminderOutcome) -> &'static str {
        match outcome {
            PotReminderOutcome::Posted => "posted",
            PotReminderOutcome::Failed => "failed",
        }
    }

    fn award_announcement_label(outcome: AwardAnnouncementOutcome) -> &'static str {
        match outcome {
            AwardAnnouncementOutcome::Posted => "posted",
            AwardAnnouncementOutcome::ClaimFailed => "claim_failed",
            AwardAnnouncementOutcome::PostFailed => "post_failed",
        }
    }

    fn award_announcements_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_award_announcements_total")
                .with_description(
                    "The monthly award roll in #lounge, by outcome; a month with no posted roll is a rollover nobody heard about",
                )
                .build()
        })
    }

    fn referral_source_label(source: ReferralSource) -> &'static str {
        match source {
            ReferralSource::Ssh => "ssh",
            ReferralSource::Settings => "settings",
        }
    }

    fn referral_attach_label(outcome: ReferralAttachOutcome) -> &'static str {
        match outcome {
            ReferralAttachOutcome::Attached => "attached",
            ReferralAttachOutcome::Refused(AttachRefusal::UnknownCode) => "unknown_code",
            ReferralAttachOutcome::Refused(AttachRefusal::OwnCode) => "own_code",
            ReferralAttachOutcome::Refused(AttachRefusal::WindowClosed) => "window_closed",
            ReferralAttachOutcome::Refused(AttachRefusal::InviterNewer) => "inviter_newer",
            ReferralAttachOutcome::Refused(AttachRefusal::AlreadyInvited) => "already_invited",
            ReferralAttachOutcome::Failed => "failed",
        }
    }

    fn referral_settlement_label(settlement: ReferralSettlement) -> &'static str {
        match settlement {
            ReferralSettlement::Qualified => "qualified",
            ReferralSettlement::Expired => "expired",
            ReferralSettlement::Paid => "paid",
            ReferralSettlement::Deferred => "deferred",
            ReferralSettlement::Failed => "failed",
        }
    }

    fn newcomer_minute_label(result: NewcomerMinuteResult) -> &'static str {
        match result {
            NewcomerMinuteResult::Counted => "counted",
            NewcomerMinuteResult::AlreadyCounted => "already_counted",
            NewcomerMinuteResult::Failed => "failed",
        }
    }

    fn referral_attaches_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_referral_attaches_total")
                .with_description("Invite codes offered by new accounts, by source and outcome")
                .build()
        })
    }

    fn referral_settlements_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_referral_settlements_total")
                .with_description(
                    "Referral status moves made by the sweeper, by outcome; each paid one minted the reward and the welcome bonus, and deferred is a payout the monthly cap stopped",
                )
                .build()
        })
    }

    fn newcomer_minutes_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_newcomer_minutes_total")
                .with_description(
                    "Active minutes reported by young accounts' sessions, by result; already_counted is a second session typing in the same minute",
                )
                .build()
        })
    }

    fn pot_reminders_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pot_reminders_total")
                .with_description(
                    "The pot's last call in #lounge, by outcome; a quiet week with no posted line is a reminder that never fired",
                )
                .build()
        })
    }

    fn calendar_write_label(write: CalendarWrite) -> &'static str {
        match write {
            CalendarWrite::BoardPosted => "board_posted",
            CalendarWrite::PersonalPosted => "personal_posted",
            CalendarWrite::Edited => "edited",
            CalendarWrite::Deleted => "deleted",
            CalendarWrite::StaffDeleted => "staff_deleted",
            CalendarWrite::RsvpIn => "rsvp_in",
            CalendarWrite::RsvpOut => "rsvp_out",
        }
    }

    fn calendar_op_label(op: CalendarOp) -> &'static str {
        match op {
            CalendarOp::Load => "load",
            CalendarOp::Open => "open",
            CalendarOp::Save => "save",
            CalendarOp::Delete => "delete",
            CalendarOp::Rsvp => "rsvp",
            CalendarOp::Announce => "announce",
        }
    }

    fn calendar_announcement_label(announcement: CalendarAnnouncement) -> &'static str {
        match announcement {
            CalendarAnnouncement::Posted => "posted",
            CalendarAnnouncement::Starting => "starting",
        }
    }

    fn calendar_writes_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_calendar_writes_total")
                .with_description(
                    "Settled writes to the events board and personal calendars, by what the write was",
                )
                .build()
        })
    }

    fn calendar_refusals_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_calendar_refusals_total")
                .with_description("Calendar writes refused, by the rule that refused them")
                .build()
        })
    }

    fn calendar_failures_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_calendar_failures_total")
                .with_description("Calendar operations that failed in the database, by operation")
                .build()
        })
    }

    fn calendar_announcements_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_calendar_announcements_total")
                .with_description(
                    "Board lines handed to #lounge: a post, or a start claimed by this replica",
                )
                .build()
        })
    }

    fn chat_gilds_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_chat_gilds_total")
                .with_description("Chat message gilds bought, by tier")
                .build()
        })
    }

    fn chat_gilds_refused_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_chat_gilds_refused_total")
                .with_description("Chat message gilds refused, by reason (none were charged)")
                .build()
        })
    }

    fn chat_sends_refused_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_chat_sends_refused_total")
                .with_description("Chat sends refused by a room rule, by reason")
                .build()
        })
    }

    fn daily_win_payouts_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_daily_win_payouts_total")
                .with_description(
                    "Daily correspondence match wins by what the chips did (paid, or refused by a lobby gate)",
                )
                .build()
        })
    }

    fn daily_snapshot_rows_rejected_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_daily_snapshot_rows_rejected_total")
                .with_description(
                    "Daily match rows left out of the lobby snapshot, by reason, counted once per replica when a row first goes missing. `unknown_game` is expected during a rolling deploy that adds a game; anything else is a corrupt row or a build that cannot read what another wrote",
                )
                .build()
        })
    }

    fn realm_payouts_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_realm_payouts_total")
                .with_description(
                    "Realm pot settlements by outcome: one per place paid (or found already paid, on a retry), one per game that had nothing to pay, one per credit that failed and is left for the sweeper",
                )
                .build()
        })
    }

    fn realm_seasons_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_realm_seasons_total")
                .with_description(
                    "Realm season openings by the sweeper, by outcome: opened, standing (another replica opened it first), failed",
                )
                .build()
        })
    }

    fn realm_chat_room_attachments_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_realm_chat_room_attachments_total")
                .with_description(
                    "Chat rooms the sweeper attached to a standing realm world from before rooms were born with it, by outcome: attached, failed",
                )
                .build()
        })
    }

    fn realm_chat_rooms_reaped_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_realm_chat_rooms_reaped_total")
                .with_description(
                    "Realm chat rooms hard-deleted by the sweeper 30 days after their world ended",
                )
                .build()
        })
    }

    fn realm_nights_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_realm_nights_total")
                .with_description(
                    "Realm campaign nights, one per day turned over, by outcome: resolved, won, dissolved, failed (nothing written, the next sweep retries)",
                )
                .build()
        })
    }

    fn realm_fights_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_realm_fights_total")
                .with_description(
                    "Realm campaign fights resolved at the night, one per target (fizzled: one per order no longer legal), by result: taken, held, bounced, fizzled",
                )
                .build()
        })
    }

    fn realm_orders_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_realm_orders_total")
                .with_description(
                    "Realm campaign orders given, by outcome: placed, withdrawn, refused (by the rules, for free)",
                )
                .build()
        })
    }

    fn realm_snapshot_rows_rejected_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_realm_snapshot_rows_rejected_total")
                .with_description(
                    "Realm game rows left out of the Lobby snapshot, by reason, counted once per replica when a row first goes missing: a corrupt row or a build that cannot read what another wrote",
                )
                .build()
        })
    }

    fn irc_history_requests_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_irc_history_requests_total")
                .with_description(
                    "IRC history reads by who asked (a CHATHISTORY command, or the automatic replay after JOIN) and how they resolved. `failed` is a database error; `rate_limited`, `invalid_request`, `invalid_target`, and `invalid_reference` are refusals a client loop would repeat",
                )
                .build()
        })
    }

    fn pool_shots_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pool_shots_total")
                .with_description(
                    "Daily pool shots by how they ended. `truncated` is a physics bug reaching production: the simulator gave up at its guard rails and the half-played rack was still written as the match",
                )
                .build()
        })
    }

    fn news_shares_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_news_shares_total")
                .with_description("News articles published, from the composer or an RSS share")
                .build()
        })
    }

    fn news_x_media_lookups_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_news_x_media_lookups_total")
                .with_description(
                    "fxtwitter lookups behind X shares, the only NSFW gate on that path",
                )
                .build()
        })
    }

    fn news_body_fetches_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_news_body_fetches_total")
                .with_description(
                    "News reader body steps by how they ended: ready, skipped (a video or an X post), store_failed, or why the page could not be read",
                )
                .build()
        })
    }

    fn news_reader_opens_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_news_reader_opens_total")
                .with_description("News reader opens by the body status they found")
                .build()
        })
    }

    fn video_watches_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_video_watches_total")
                .with_description(
                    "Video watches by source (news, chat) and step: opened (the player), setup (the setup box instead), played, ended, failed, lost",
                )
                .build()
        })
    }

    fn stream_sound_switches_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_stream_sound_switches_total")
                .with_description(
                    "F5 switches of a stream playing in the terminal, by the sound it went to: stream, music",
                )
                .build()
        })
    }

    fn stream_picture_switches_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_stream_picture_switches_total")
                .with_description(
                    "F4 steps of a stream's picture, by where the key was pressed (own_room: the stream's room, elsewhere: a room it followed the user into) and the size it went to: small, mid, full, off",
                )
                .build()
        })
    }

    fn pulse_samples_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_pulse_samples_total")
                .with_description(
                    "Headcount samples for Home's pulse tile by outcome: recorded, write_failed, or read_failed",
                )
                .build()
        })
    }

    fn news_saves_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_news_saves_total")
                .with_description(
                    "News shelf saves by outcome: saved, unsaved, or full (the shelf refused an eleventh)",
                )
                .build()
        })
    }

    fn news_cards_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_news_cards_total")
                .with_description(
                    "News share cards in #lounge by outcome: posted, refused (room rules), post_failed, link_failed (posted but not pointed at its story)",
                )
                .build()
        })
    }

    fn news_thumbnails_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_news_thumbnails_total")
                .with_description(
                    "YouTube thumbnail fetches for News video stories, once per story per replica",
                )
                .build()
        })
    }

    fn gallery_vote_calls_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_gallery_vote_calls_total")
                .with_description(
                    "Artboard gallery closing-week vote calls in #lounge by outcome: posted, refused (room rules), claim_failed, post_failed (claimed, so lost), link_failed (posted, but Enter on it opens nothing)",
                )
                .build()
        })
    }

    fn gallery_cards_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_gallery_cards_total")
                .with_description(
                    "Artboard gallery piece cards in #lounge by outcome: posted, refused (room rules), post_failed, link_failed (posted but not pointed at its piece), piece_gone",
                )
                .build()
        })
    }

    fn news_share_chips_paid_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_news_share_chips_paid_total")
                .with_description("Chips minted as News share rewards")
                .build()
        })
    }

    fn radio_meta_polls_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_radio_meta_polls_total")
                .with_description("Now-playing polls of third-party radio providers")
                .build()
        })
    }

    fn roll_call_result_label(result: RollCallResult) -> &'static str {
        match result {
            RollCallResult::Called => "called",
            RollCallResult::Failed => "failed",
        }
    }

    fn radio_roll_calls_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_radio_roll_calls_total")
                .with_description(
                    "Roll calls (online radio and YouTube listeners written to radio_listens and youtube_listens) by result",
                )
                .build()
        })
    }

    fn radio_listeners_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_radio_listeners_total")
                .with_description(
                    "Online accounts with an unmuted paired client on the radio source at each roll call, by station",
                )
                .build()
        })
    }

    fn youtube_listeners_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_youtube_listeners_total")
                .with_description("Online accounts with an unmuted paired client on the YouTube source at each roll call")
                .build()
        })
    }

    /// One roll call: its result, how many listeners it found on each
    /// station (a listener is one account on one station), and how many
    /// were on YouTube.
    pub fn record_roll_call(
        result: RollCallResult,
        stations: &[(RadioStation, u64)],
        youtube: u64,
    ) {
        radio_roll_calls_total().add(
            1,
            &[KeyValue::new("result", roll_call_result_label(result))],
        );
        for (station, count) in stations {
            radio_listeners_total().add(*count, &[KeyValue::new("station", station.as_str())]);
        }
        youtube_listeners_total().add(youtube, &[]);
    }

    fn booth_thumbnails_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_booth_thumbnails_total")
                .with_description(
                    "YouTube thumbnail fetches for the live strip, once per track per replica",
                )
                .build()
        })
    }

    fn booth_favorites_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_booth_favorites_total")
                .with_description(
                    "Booth favorites steps by step (load, add, remove) and outcome; load counts every read, the one each write ends on included",
                )
                .build()
        })
    }

    fn songs_queued_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_songs_queued_total")
                .with_description("YouTube tracks queued, from the booth, a URL, or history")
                .build()
        })
    }

    fn song_queue_chips_paid_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_song_queue_chips_paid_total")
                .with_description("Chips minted as jukebox submission rewards")
                .build()
        })
    }

    fn game_wins_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_game_wins_total")
                .with_description("Games won by game name and family (Lateania counts mob kills)")
                .build()
        })
    }

    fn pg_refresh_seconds() -> &'static Histogram<f64> {
        static METRIC: OnceLock<Histogram<f64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .f64_histogram("late_ssh_pg_refresh_seconds")
                .with_description(
                    "Notify-driven re-reads of shared state, one attempt each, by domain and outcome",
                )
                .with_unit("s")
                .with_boundaries(vec![0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0])
                .build()
        })
    }

    fn session_start_seconds() -> &'static Histogram<f64> {
        static METRIC: OnceLock<Histogram<f64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .f64_histogram("late_ssh_session_start_seconds")
                .with_description(
                    "Time from TCP accept to the first frame on screen, by stage and new or returning user",
                )
                .with_unit("s")
                .with_boundaries(vec![
                    0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 10.0, 20.0, 30.0, 60.0,
                ])
                .build()
        })
    }

    fn arcade_finishes_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_arcade_finishes_total")
                .with_description(
                    "Arcade daily-puzzle boards ended on a session, by game, mode, difficulty and finish",
                )
                .build()
        })
    }

    fn arcade_daily_loads_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_arcade_daily_loads_total")
                .with_description(
                    "Loads of a database-claimed Arcade daily (puzzle and saved progress), by game and outcome",
                )
                .build()
        })
    }

    fn attention_seconds_total() -> &'static Counter<f64> {
        static METRIC: OnceLock<Counter<f64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .f64_counter("late_ssh_attention_seconds_total")
                .with_description(
                    "Session seconds spent per screen and place inside it, split by recent input",
                )
                .with_unit("s")
                .build()
        })
    }

    fn first_contact_beats_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_first_contact_beats_total")
                .with_description("First-contact ladder beats delivered, by beat")
                .build()
        })
    }

    fn deadchannel_fights_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_deadchannel_fights_total")
                .with_description("deadchannel fight commands settled on the runner row, by beat")
                .build()
        })
    }

    fn deadchannel_old_signal_payouts_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_deadchannel_old_signal_payouts_total")
                .with_description(
                    "Old Signal kills by what the chips did (paid, refused by the month's gate, or the grant failing)",
                )
                .build()
        })
    }

    fn presence_records() -> &'static Gauge<u64> {
        static METRIC: OnceLock<Gauge<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_gauge("late_ssh_presence_records")
                .with_description(
                    "presence records a replica holds, its own sessions (local) or every one (all)",
                )
                .build()
        })
    }

    fn presence_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_presence_total")
                .with_description("presence (tavern, stools, street) on the wire, by beat")
                .build()
        })
    }

    fn deadchannel_tailor_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_deadchannel_tailor_total")
                .with_description("deadchannel looks written at the tailor's mirror, by beat")
                .build()
        })
    }

    fn deadchannel_poster_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_deadchannel_poster_total")
                .with_description("deadchannel posters saved and burned at PRINTS, by beat")
                .build()
        })
    }

    fn deadchannel_lounge_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_deadchannel_lounge_total")
                .with_description("deadchannel lounge spawns, hits, and pay, by beat")
                .build()
        })
    }

    fn deadchannel_ring_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_deadchannel_ring_total")
                .with_description("deadchannel ring calls, bets, rounds, and pay, by beat")
                .build()
        })
    }

    fn runner_door_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_runner_door_total")
                .with_description("Runners leaving and returning to #deadchannel, by direction")
                .build()
        })
    }

    fn first_contact_bio_screens_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_first_contact_bio_screens_total")
                .with_description("First-contact bio screens, by outcome")
                .build()
        })
    }

    fn first_contact_gate_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_first_contact_gate_total")
                .with_description(
                    "First-contact eligibility gate evaluations at connect (one per session, not per person), by verdict",
                )
                .build()
        })
    }

    fn first_contact_gate_verdict_label(verdict: GateVerdict) -> &'static str {
        match verdict {
            GateVerdict::Passed => "passed",
            GateVerdict::TooFewHours => "too_few_hours",
            GateVerdict::TooFewSettings => "too_few_settings",
            GateVerdict::BioTooShort => "bio_too_short",
            GateVerdict::BioAiOff => "bio_ai_off",
            GateVerdict::BioUnscreened => "bio_unscreened",
            GateVerdict::BioPending => "bio_pending",
            GateVerdict::BioFailed => "bio_failed",
        }
    }

    fn first_contact_beat_label(beat: FirstContactBeat) -> &'static str {
        match beat {
            FirstContactBeat::GlitchBurst => "glitch_burst",
            FirstContactBeat::NameFlicker => "name_flicker",
            FirstContactBeat::WhisperDelivered => "whisper_delivered",
            FirstContactBeat::Breakthrough => "breakthrough",
            FirstContactBeat::RunnerCreated => "runner_created",
        }
    }

    fn runner_door_label(door: RunnerDoor) -> &'static str {
        match door {
            RunnerDoor::Left => "left",
            RunnerDoor::Returned => "returned",
        }
    }

    fn bio_screen_outcome_label(outcome: BioScreenOutcome) -> &'static str {
        match outcome {
            BioScreenOutcome::Passed => "passed",
            BioScreenOutcome::Failed => "failed",
            BioScreenOutcome::Unavailable => "unavailable",
            BioScreenOutcome::CallFailed => "call_failed",
            BioScreenOutcome::LostClaim => "lost_claim",
            BioScreenOutcome::TextChanged => "text_changed",
        }
    }

    pub fn record_first_contact_beat(beat: FirstContactBeat) {
        first_contact_beats_total()
            .add(1, &[KeyValue::new("beat", first_contact_beat_label(beat))]);
    }

    pub fn record_runner_door(door: RunnerDoor) {
        runner_door_total().add(1, &[KeyValue::new("direction", runner_door_label(door))]);
    }

    fn fight_beat_label(beat: FightBeat) -> &'static str {
        match beat {
            FightBeat::Started => "started",
            FightBeat::SteppedDown => "stepped_down",
            FightBeat::Bright => "bright",
            FightBeat::Resumed => "resumed",
            FightBeat::Played => "played",
            FightBeat::Round => "round",
            FightBeat::Drafted => "drafted",
            FightBeat::Cleared => "cleared",
            FightBeat::Cached => "cached",
            FightBeat::Won => "won",
            FightBeat::Slain => "slain",
            FightBeat::Lost => "lost",
            FightBeat::Escaped => "escaped",
            FightBeat::Outfitted => "outfitted",
            FightBeat::Patched => "patched",
            FightBeat::Deposited => "deposited",
            FightBeat::Withdrew => "withdrew",
            FightBeat::Borrowed => "borrowed",
            FightBeat::Repaid => "repaid",
            FightBeat::Drank => "drank",
            FightBeat::Carted => "carted",
            FightBeat::Inked => "inked",
            FightBeat::Pocketed => "pocketed",
            FightBeat::Staked => "staked",
            FightBeat::Collected => "collected",
            FightBeat::RingFought => "ring_fought",
            FightBeat::RingOwed => "ring_owed",
            FightBeat::Crossed => "crossed",
            FightBeat::Answered => "answered",
            FightBeat::Ambushed => "ambushed",
            FightBeat::Downed => "downed",
            FightBeat::Reset => "reset",
            FightBeat::Refused => "refused",
            FightBeat::Failed => "failed",
            FightBeat::LookoutFailed => "lookout_failed",
        }
    }

    fn tailor_beat_label(beat: TailorBeat) -> &'static str {
        match beat {
            TailorBeat::Worn => "worn",
            TailorBeat::NoRunner => "no_runner",
            TailorBeat::Failed => "failed",
        }
    }

    pub fn record_deadchannel_tailor(beat: TailorBeat) {
        deadchannel_tailor_total().add(1, &[KeyValue::new("beat", tailor_beat_label(beat))]);
    }

    fn poster_beat_label(beat: PosterBeat) -> &'static str {
        match beat {
            PosterBeat::Saved => "saved",
            PosterBeat::Burned => "burned",
            PosterBeat::NoRunner => "no_runner",
            PosterBeat::Failed => "failed",
            PosterBeat::ReadFailed => "read_failed",
            PosterBeat::Undecodable => "undecodable",
        }
    }

    pub fn record_deadchannel_poster(beat: PosterBeat) {
        deadchannel_poster_total().add(1, &[KeyValue::new("beat", poster_beat_label(beat))]);
    }

    fn lounge_beat_label(beat: LoungeBeat) -> &'static str {
        match beat {
            LoungeBeat::Spawned => "spawned",
            LoungeBeat::Hit => "hit",
            LoungeBeat::Slain => "slain",
            LoungeBeat::Slipped => "slipped",
            LoungeBeat::Paid => "paid",
            LoungeBeat::PayLeft => "pay_left",
            LoungeBeat::PayFailed => "pay_failed",
            LoungeBeat::HitRefused => "hit_refused",
            LoungeBeat::HitFailed => "hit_failed",
            LoungeBeat::NotifyFailed => "notify_failed",
        }
    }

    pub fn record_deadchannel_lounge(beat: LoungeBeat) {
        deadchannel_lounge_total().add(1, &[KeyValue::new("beat", lounge_beat_label(beat))]);
    }

    fn ring_beat_label(beat: RingBeat) -> &'static str {
        match beat {
            RingBeat::Called => "called",
            RingBeat::CallRefused => "call_refused",
            RingBeat::Accepted => "accepted",
            RingBeat::AcceptRefused => "accept_refused",
            RingBeat::Declined => "declined",
            RingBeat::Expired => "expired",
            RingBeat::NoShow => "no_show",
            RingBeat::Bet => "bet",
            RingBeat::BetRefused => "bet_refused",
            RingBeat::Locked => "locked",
            RingBeat::TimedOut => "timed_out",
            RingBeat::Resolved => "resolved",
            RingBeat::Ended => "ended",
            RingBeat::Settled => "settled",
            RingBeat::Paid => "paid",
            RingBeat::PayLeft => "pay_left",
            RingBeat::SettleFailed => "settle_failed",
            RingBeat::DeckSet => "deck_set",
            RingBeat::Failed => "failed",
        }
    }

    fn atlas_beat_label(beat: AtlasBeat) -> &'static str {
        match beat {
            AtlasBeat::SiteFound => "site_found",
            AtlasBeat::Named => "named",
            AtlasBeat::OutpostStarted => "outpost_started",
            AtlasBeat::Delivered => "delivered",
            AtlasBeat::OutpostStanding => "outpost_standing",
            AtlasBeat::VoyageLaunched => "voyage_launched",
            AtlasBeat::Jumped => "jumped",
            AtlasBeat::SlippedPast => "slipped_past",
            AtlasBeat::Scanned => "scanned",
            AtlasBeat::HeardStatic => "heard_static",
            AtlasBeat::Searched => "searched",
            AtlasBeat::EventChosen => "event_chosen",
            AtlasBeat::Faced => "faced",
            AtlasBeat::FightWon => "fight_won",
            AtlasBeat::FightLeft => "fight_left",
            AtlasBeat::FightFoeLeft => "fight_foe_left",
            AtlasBeat::FightLost => "fight_lost",
            AtlasBeat::VoyageDocked => "voyage_docked",
            AtlasBeat::HandedOver => "handed_over",
            AtlasBeat::SentOut => "sent_out",
            AtlasBeat::Bought => "bought",
            AtlasBeat::TowCalled => "tow_called",
            AtlasBeat::DockWork => "dock_work",
            AtlasBeat::ReportRead => "report_read",
            AtlasBeat::Scouted => "scouted",
            AtlasBeat::Lit => "lit",
            AtlasBeat::LockOpened => "lock_opened",
            AtlasBeat::CrewLost => "crew_lost",
            AtlasBeat::Wrecked => "wrecked",
            AtlasBeat::WreckRecovered => "wreck_recovered",
            AtlasBeat::WentAdrift => "went_adrift",
            AtlasBeat::FuelPassed => "fuel_passed",
            AtlasBeat::OutpostRaised => "outpost_raised",
            AtlasBeat::WaveBeaten => "wave_beaten",
            AtlasBeat::SectorHeld => "sector_held",
            AtlasBeat::SectorTakenBack => "sector_taken_back",
            AtlasBeat::SectorsDim => "sectors_dim",
            AtlasBeat::SectorsLost => "sectors_lost",
            AtlasBeat::BearingTaken => "bearing_taken",
            AtlasBeat::FixMade => "fix_made",
            AtlasBeat::NightDone => "night_done",
            AtlasBeat::VoiceBeaten => "voice_beaten",
            AtlasBeat::HeartBeaten => "heart_beaten",
            AtlasBeat::WorldOpened => "world_opened",
            AtlasBeat::SiegeOpened => "siege_opened",
            AtlasBeat::SiegeHeld => "siege_held",
            AtlasBeat::SiegeLost => "siege_lost",
            AtlasBeat::VoiceSilenced => "voice_silenced",
            AtlasBeat::VoiceReturned => "voice_returned",
            AtlasBeat::HeartOpened => "heart_opened",
            AtlasBeat::HeartShut => "heart_shut",
            AtlasBeat::WorldEnded => "world_ended",
            AtlasBeat::ExpeditionWon => "expedition_won",
            AtlasBeat::ExpeditionHeld => "expedition_held",
            AtlasBeat::ExpeditionTookBack => "expedition_took_back",
            AtlasBeat::ExpeditionEvent => "expedition_event",
            AtlasBeat::ExpeditionStill => "expedition_still",
            AtlasBeat::ExpeditionTurnedBack => "expedition_turned_back",
            AtlasBeat::ExpeditionAlreadyLit => "expedition_already_lit",
            AtlasBeat::ExpeditionStatic => "expedition_static",
            AtlasBeat::CameHome => "came_home",
            AtlasBeat::Towed => "towed",
            AtlasBeat::HelmTaken => "helm_taken",
            AtlasBeat::HelmTakenOver => "helm_taken_over",
            AtlasBeat::HelmHeld => "helm_held",
            AtlasBeat::HelmLost => "helm_lost",
            AtlasBeat::RefusedHelm => "refused_helm",
            AtlasBeat::RefusedDock => "refused_dock",
            AtlasBeat::RefusedOutpost => "refused_outpost",
            AtlasBeat::RefusedNotAtTheHelm => "refused_not_at_the_helm",
            AtlasBeat::RefusedNoFight => "refused_no_fight",
            AtlasBeat::RefusedName => "refused_name",
            AtlasBeat::RefusedNoReport => "refused_no_report",
            AtlasBeat::CaptainLoadFailed => "captain_load_failed",
            AtlasBeat::CaptainCommandFailed => "captain_command_failed",
            AtlasBeat::HelmFailed => "helm_failed",
            AtlasBeat::CheckpointFailed => "checkpoint_failed",
            AtlasBeat::HouseSettleFailed => "house_settle_failed",
            AtlasBeat::NightFailed => "night_failed",
            AtlasBeat::PublicWriteFailed => "public_write_failed",
            AtlasBeat::EncounterUnreadable => "encounter_unreadable",
            AtlasBeat::CaptainUnreadable => "captain_unreadable",
            AtlasBeat::ReportUnreadable => "report_unreadable",
            AtlasBeat::WreckUnreadable => "wreck_unreadable",
            AtlasBeat::SiegeUnreadable => "siege_unreadable",
            AtlasBeat::DeedUnreadable => "deed_unreadable",
        }
    }

    pub fn record_atlas(beat: AtlasBeat) {
        atlas_total().add(1, &[KeyValue::new("beat", atlas_beat_label(beat))]);
    }

    fn atlas_ground_label(ground: AtlasGround) -> &'static str {
        match ground {
            AtlasGround::Dimmed => "dimmed",
            AtlasGround::Lost => "lost",
            AtlasGround::Held => "held",
            AtlasGround::TakenBack => "taken_back",
        }
    }

    pub fn record_atlas_ground(ground: AtlasGround, sectors: usize) {
        atlas_ground_total().add(
            sectors as u64,
            &[KeyValue::new("ground", atlas_ground_label(ground))],
        );
    }

    pub fn record_deadchannel_ring(beat: RingBeat) {
        deadchannel_ring_total().add(1, &[KeyValue::new("beat", ring_beat_label(beat))]);
    }

    fn presence_wire_label(beat: PresenceWire) -> &'static str {
        match beat {
            PresenceWire::Published => "published",
            PresenceWire::PublishFailed => "publish_failed",
            PresenceWire::Heard => "heard",
            PresenceWire::Rejected => "rejected",
            PresenceWire::Expired => "expired",
        }
    }

    pub fn record_presence(beat: PresenceWire) {
        presence_total().add(1, &[KeyValue::new("beat", presence_wire_label(beat))]);
    }

    fn presence_scope_label(scope: PresenceScope) -> &'static str {
        match scope {
            PresenceScope::Local => "local",
            PresenceScope::All => "all",
        }
    }

    pub fn record_presence_records(scope: PresenceScope, count: usize) {
        presence_records().record(
            count as u64,
            &[KeyValue::new("scope", presence_scope_label(scope))],
        );
    }

    pub fn record_deadchannel_fight(beat: FightBeat) {
        deadchannel_fights_total().add(1, &[KeyValue::new("beat", fight_beat_label(beat))]);
    }

    fn old_signal_payout_label(payout: OldSignalPayout) -> &'static str {
        match payout {
            OldSignalPayout::Paid => "paid",
            OldSignalPayout::InsideMonth => "inside_month",
            OldSignalPayout::Failed => "failed",
        }
    }

    pub fn record_deadchannel_old_signal_payout(payout: OldSignalPayout) {
        deadchannel_old_signal_payouts_total().add(
            1,
            &[KeyValue::new("outcome", old_signal_payout_label(payout))],
        );
    }

    pub fn record_first_contact_bio_screen(outcome: BioScreenOutcome) {
        first_contact_bio_screens_total().add(
            1,
            &[KeyValue::new("outcome", bio_screen_outcome_label(outcome))],
        );
    }

    /// One gate evaluation at connect. Only staff (admins and moderators)
    /// reach the gate, so the verdict is the whole label set.
    pub fn record_first_contact_gate(verdict: GateVerdict) {
        first_contact_gate_total().add(
            1,
            &[KeyValue::new(
                "verdict",
                first_contact_gate_verdict_label(verdict),
            )],
        );
    }

    fn ssh_connections_rejected_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_connections_rejected_total")
                .with_description(
                    "Inbound SSH TCP connections closed before the handshake, by reason",
                )
                .build()
        })
    }

    fn ssh_reject_reason_label(reason: SshRejectReason) -> &'static str {
        match reason {
            SshRejectReason::ProxyHeader => "proxy_header",
            SshRejectReason::RateLimited => "rate_limited",
            SshRejectReason::PerIpLimit => "per_ip_limit",
            SshRejectReason::GlobalLimit => "global_limit",
        }
    }

    pub fn record_ssh_connection_rejected(reason: SshRejectReason) {
        ssh_connections_rejected_total().add(
            1,
            &[KeyValue::new("reason", ssh_reject_reason_label(reason))],
        );
    }

    pub fn record_ssh_connection() {
        ssh_connections_total().add(1, &[]);
    }

    pub fn add_ssh_session(delta: i64) {
        ssh_sessions_active().add(delta, &[]);
    }

    pub fn record_ws_pair_success() {
        ws_pair_success_total().add(1, &[]);
    }

    pub fn record_ws_pair_rejected_unknown_token() {
        ws_pair_rejected_unknown_token_total().add(1, &[]);
    }

    fn viz_wire_bands_label(bands: VizWireBands) -> &'static str {
        match bands {
            VizWireBands::Eight => "8",
            VizWireBands::Sixteen => "16",
        }
    }

    pub fn record_pair_viz_frame(bands: VizWireBands) {
        pair_viz_frames_total().add(1, &[KeyValue::new("bands", viz_wire_bands_label(bands))]);
    }

    pub fn record_cli_pair_usage(ssh_mode: &str, platform: &str) {
        cli_pair_usage_total().add(
            1,
            &[
                KeyValue::new("ssh_mode", ssh_mode.to_string()),
                KeyValue::new("platform", platform.to_string()),
            ],
        );
    }

    pub fn add_cli_pair_active(delta: i64, ssh_mode: &str, platform: &str) {
        cli_pair_active().add(
            delta,
            &[
                KeyValue::new("ssh_mode", ssh_mode.to_string()),
                KeyValue::new("platform", platform.to_string()),
            ],
        );
    }

    pub fn record_render(reason: RenderReason) {
        renders_total().add(1, &[KeyValue::new("reason", render_reason_label(reason))]);
    }

    pub fn record_render_skipped_clean() {
        renders_skipped_clean_total().add(1, &[]);
    }

    pub fn record_render_frame_drop() {
        render_frame_drops_total().add(1, &[]);
    }

    pub fn record_frame_bytes(reason: RenderReason, bytes: usize) {
        frame_bytes().record(
            bytes as u64,
            &[KeyValue::new("reason", render_reason_label(reason))],
        );
    }

    pub fn record_session_output_rate(client: SessionClient, bytes_per_second: f64) {
        session_output_bytes_per_second()
            .record(bytes_per_second, &[KeyValue::new("client", client.label())]);
    }

    pub fn record_output_bytes(
        screen: Screen,
        place: Place,
        presence: Presence,
        kind: OutputKind,
        bytes: usize,
    ) {
        output_bytes_total().add(
            bytes as u64,
            &[
                KeyValue::new("screen", screen_label(screen)),
                KeyValue::new("place", place_label(place)),
                KeyValue::new("presence", presence_label(presence)),
                KeyValue::new("kind", output_kind_label(kind)),
            ],
        );
    }

    fn output_kind_label(kind: OutputKind) -> &'static str {
        match kind {
            OutputKind::Frame => "frame",
            OutputKind::Command => "command",
        }
    }

    fn terminal_probe_outcome_label(outcome: TerminalProbeOutcome) -> &'static str {
        match outcome {
            TerminalProbeOutcome::Answered => "answered",
            TerminalProbeOutcome::Unanswered => "unanswered",
        }
    }

    pub fn record_terminal_probe(client: SessionClient, outcome: TerminalProbeOutcome) {
        terminal_probes_total().add(
            1,
            &[
                KeyValue::new("client", client.label()),
                KeyValue::new("outcome", terminal_probe_outcome_label(outcome)),
            ],
        );
    }

    fn probe_backlog_label(backlog: ProbeBacklog) -> &'static str {
        match backlog {
            ProbeBacklog::None => "none",
            ProbeBacklog::Small => "small",
            ProbeBacklog::Medium => "medium",
            ProbeBacklog::Large => "large",
        }
    }

    pub fn record_terminal_rtt(client: SessionClient, backlog: ProbeBacklog, seconds: f64) {
        terminal_rtt_seconds().record(
            seconds,
            &[
                KeyValue::new("client", client.label()),
                KeyValue::new("backlog", probe_backlog_label(backlog)),
            ],
        );
    }

    fn cli_latency_kind_label(kind: CliLatencyKind) -> &'static str {
        match kind {
            CliLatencyKind::SshRtt => "ssh_rtt",
            CliLatencyKind::Terminal => "terminal",
        }
    }

    pub fn record_cli_latency(kind: CliLatencyKind, platform: ClientPlatform, seconds: f64) {
        cli_latency_seconds().record(
            seconds,
            &[
                KeyValue::new("kind", cli_latency_kind_label(kind)),
                KeyValue::new("platform", platform.metric_label().unwrap_or("unknown")),
            ],
        );
    }

    pub fn record_render_stall_skip() {
        render_stall_skips_total().add(1, &[]);
    }

    pub fn record_render_stall_disconnect() {
        render_stall_disconnects_total().add(1, &[]);
    }

    pub fn record_render_input_budget_hit() {
        render_input_budget_hits_total().add(1, &[]);
    }

    pub fn record_render_pass(reason: RenderReason, screen: Screen, seconds: f64) {
        render_pass_seconds().record(
            seconds,
            &[
                KeyValue::new("reason", render_reason_label(reason)),
                KeyValue::new("screen", screen_label(screen)),
            ],
        );
    }

    pub fn record_chat_message_sent() {
        chat_messages_sent_total().add(1, &[]);
    }

    pub fn record_chat_message_edited() {
        chat_messages_edited_total().add(1, &[]);
    }

    /// A headline written to its room (`app/chat/headline.rs`).
    pub fn record_chat_headline(headline: Headline) {
        chat_headlines_total().add(1, &[KeyValue::new("headline", headline.label())]);
    }

    fn game_family_label(family: GameFamily) -> &'static str {
        match family {
            GameFamily::ArcadeDaily => "arcade_daily",
            GameFamily::ArcadeScore => "arcade_score",
            GameFamily::Door => "door",
            GameFamily::Lateania => "lateania",
            GameFamily::Table => "table",
            GameFamily::Match => "match",
        }
    }

    pub fn record_game_win(game: ActivityGame) {
        game_wins_total().add(
            1,
            &[
                KeyValue::new("game", game_label(game)),
                KeyValue::new("family", game_family_label(game.family())),
            ],
        );
    }

    fn session_start_stage_label(stage: SessionStartStage) -> &'static str {
        match stage {
            SessionStartStage::Auth => "auth",
            SessionStartStage::Bootstrap => "bootstrap",
            SessionStartStage::FirstFrame => "first_frame",
            SessionStartStage::Total => "total",
        }
    }

    fn session_user_label(user: SessionUser) -> &'static str {
        match user {
            SessionUser::New => "new",
            SessionUser::Returning => "returning",
        }
    }

    pub fn record_session_start(
        stage: SessionStartStage,
        user: SessionUser,
        tenure: Tenure,
        seconds: f64,
    ) {
        session_start_seconds().record(
            seconds,
            &[
                KeyValue::new("stage", session_start_stage_label(stage)),
                KeyValue::new("user", session_user_label(user)),
                KeyValue::new("tenure", tenure_label(tenure)),
            ],
        );
    }

    fn refresh_label(refresh: Refresh) -> &'static str {
        match refresh {
            Refresh::RunnerLooks => "runner_looks",
            Refresh::LoungeSpawn => "lounge_spawn",
            Refresh::RingBoard => "ring_board",
            Refresh::DailyMatches => "daily_matches",
            Refresh::Pot => "pot",
            Refresh::Articles => "articles",
            Refresh::ActiveQuestBoards => "active_quest_boards",
            Refresh::ShopFlairDirectory => "shop_flair_directory",
            Refresh::CalendarNotices => "calendar_notices",
            Refresh::RealmGames => "realm_games",
            Refresh::GalleryCards => "gallery_cards",
            Refresh::PetSpars => "pet_spars",
            Refresh::Field => "field",
            Refresh::Atlas => "atlas",
        }
    }

    fn refresh_outcome_label(outcome: RefreshOutcome) -> &'static str {
        match outcome {
            RefreshOutcome::Ok => "ok",
            RefreshOutcome::Failed => "failed",
        }
    }

    pub fn record_pg_refresh(refresh: Refresh, outcome: RefreshOutcome, seconds: f64) {
        pg_refresh_seconds().record(
            seconds,
            &[
                KeyValue::new("domain", refresh_label(refresh)),
                KeyValue::new("outcome", refresh_outcome_label(outcome)),
            ],
        );
    }

    /// Report how many of chat's read permits are held on every metric
    /// export. At `total` every room-tail and discover load queues behind
    /// the semaphore. Call once per process.
    pub fn observe_chat_read_permits(permits: Arc<Semaphore>, total: usize) {
        static GAUGE: OnceLock<ObservableGauge<u64>> = OnceLock::new();
        GAUGE.get_or_init(|| {
            meter()
                .u64_observable_gauge("late_ssh_chat_read_permits_in_use")
                .with_description("Chat read permits held, out of the semaphore's fixed total")
                .with_callback(move |observer| {
                    let held = total.saturating_sub(permits.available_permits()) as u64;
                    observer.observe(held, &[]);
                })
                .build()
        });
    }

    fn arcade_mode_label(mode: ArcadeMode) -> &'static str {
        match mode {
            ArcadeMode::Daily => "daily",
            ArcadeMode::Personal => "personal",
        }
    }

    fn arcade_difficulty_label(difficulty: ArcadeDifficulty) -> &'static str {
        match difficulty {
            ArcadeDifficulty::Easy => "easy",
            ArcadeDifficulty::Medium => "medium",
            ArcadeDifficulty::Hard => "hard",
            ArcadeDifficulty::DrawOne => "draw_1",
            ArcadeDifficulty::DrawThree => "draw_3",
            ArcadeDifficulty::Single => "single",
        }
    }

    fn arcade_finish_label(finish: ArcadeFinish) -> &'static str {
        match finish {
            ArcadeFinish::Won => "won",
            ArcadeFinish::Lost => "lost",
        }
    }

    pub fn record_arcade_finish(
        puzzle: DailyPuzzle,
        mode: ArcadeMode,
        difficulty: ArcadeDifficulty,
        finish: ArcadeFinish,
    ) {
        // `DailyPuzzle::key` is the roster's own exhaustive label map.
        arcade_finishes_total().add(
            1,
            &[
                KeyValue::new("game", puzzle.key()),
                KeyValue::new("mode", arcade_mode_label(mode)),
                KeyValue::new("difficulty", arcade_difficulty_label(difficulty)),
                KeyValue::new("finish", arcade_finish_label(finish)),
            ],
        );
    }

    fn arcade_daily_load_label(load: ArcadeDailyLoad) -> &'static str {
        match load {
            ArcadeDailyLoad::Loaded => "loaded",
            ArcadeDailyLoad::Failed => "failed",
        }
    }

    /// One load of today's `puzzle` and the player's saved progress on it.
    pub fn record_arcade_daily_load(puzzle: DailyPuzzle, load: ArcadeDailyLoad) {
        arcade_daily_loads_total().add(
            1,
            &[
                KeyValue::new("game", puzzle.key()),
                KeyValue::new("outcome", arcade_daily_load_label(load)),
            ],
        );
    }

    fn screen_label(screen: Screen) -> &'static str {
        match screen {
            Screen::Dashboard => "dashboard",
            Screen::Arcade => "arcade",
            Screen::Games => "games",
            Screen::Lateania => "lateania",
            Screen::Rebels => "rebels",
            Screen::Nethack => "nethack",
            Screen::Dcss => "dcss",
            Screen::Brogue => "brogue",
            Screen::Dopewars => "dopewars",
            Screen::Bashquest => "bashquest",
            Screen::Codekeep => "codekeep",
            Screen::Zork => "zork",
            Screen::Usurper => "usurper",
            Screen::GreenDragon => "greendragon",
            Screen::Darkroom => "darkroom",
            Screen::Artboard => "artboard",
            Screen::Profiles => "profiles",
            Screen::Leaderboard => "leaderboard",
            Screen::Calendars => "calendars",
            Screen::Clubhouse => "clubhouse",
            Screen::Nightcap => "nightcap",
            Screen::City => "city",
            Screen::DailyMatch => "daily_match",
            Screen::HouseTable => "house_table",
            Screen::Realm => "realm",
            Screen::Atlas => "atlas",
            Screen::Scratchpad => "scratchpad",
        }
    }

    fn presence_label(presence: Presence) -> &'static str {
        match presence {
            Presence::Active => "active",
            Presence::Idle => "idle",
        }
    }

    fn home_room_label(room: HomeRoom) -> &'static str {
        match room {
            HomeRoom::Lounge => "lounge",
            HomeRoom::Language => "language",
            HomeRoom::PublicTopic => "topic_public",
            HomeRoom::PrivateTopic => "topic_private",
            HomeRoom::Dm => "dm",
            HomeRoom::Deadchannel => "deadchannel",
            HomeRoom::OtherRoom => "other_room",
            HomeRoom::Feeds => "feeds",
            HomeRoom::News => "news",
            HomeRoom::Cyberspace => "cyberspace",
            HomeRoom::Notifications => "notifications",
            HomeRoom::Discover => "discover",
            HomeRoom::Showcase => "showcase",
            HomeRoom::Work => "work",
        }
    }

    fn place_label(place: Place) -> &'static str {
        match place {
            Place::Whole => "none",
            Place::Home(room) => home_room_label(room),
            Place::Game(game) => game_label(game),
            Place::Minefield => "minefield",
            Place::Mural => "mural",
            Place::Quilt => "quilt",
            Place::BoardVote => "board_vote",
            Place::MapShelf => "map",
            Place::PeopleShelf => "people",
            Place::JobsShelf => "jobs",
            Place::ArtboardCanvas => "canvas",
            Place::ArtboardGallery => "gallery",
        }
    }

    fn tenure_label(tenure: Tenure) -> &'static str {
        match tenure {
            Tenure::DayOne => "day_one",
            Tenure::FirstWeek => "first_week",
            Tenure::Regular => "regular",
        }
    }

    pub fn record_attention(
        screen: Screen,
        place: Place,
        presence: Presence,
        tenure: Tenure,
        seconds: f64,
    ) {
        attention_seconds_total().add(
            seconds,
            &[
                KeyValue::new("screen", screen_label(screen)),
                KeyValue::new("place", place_label(place)),
                KeyValue::new("presence", presence_label(presence)),
                KeyValue::new("tenure", tenure_label(tenure)),
            ],
        );
    }

    fn place_visits_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_place_visits_total")
                .with_description(
                    "Arrivals on a screen (and place inside it), sampled on the 1Hz attention edge",
                )
                .build()
        })
    }

    pub fn record_place_visit(screen: Screen, place: Place, tenure: Tenure) {
        place_visits_total().add(
            1,
            &[
                KeyValue::new("screen", screen_label(screen)),
                KeyValue::new("place", place_label(place)),
                KeyValue::new("tenure", tenure_label(tenure)),
            ],
        );
    }

    fn tour_stop_label(stop: Tutorial) -> &'static str {
        match stop {
            Tutorial::Off => "off",
            Tutorial::Pending => "pending",
            Tutorial::Welcome => "welcome",
            Tutorial::VisitChat => "chat",
            Tutorial::VisitMusic => "music",
            Tutorial::VisitArcade => "arcade",
            Tutorial::VisitLobby => "lobby",
            Tutorial::VisitTable => "table",
            Tutorial::VisitBoard => "board",
            Tutorial::VisitWeek => "week",
            Tutorial::VisitGames => "games",
            Tutorial::VisitDungeon => "dungeon",
            Tutorial::VisitArtboard => "artboard",
            Tutorial::VisitMap => "map",
            Tutorial::VisitProfiles => "profiles",
            Tutorial::VisitJobs => "jobs",
            Tutorial::VisitLeaderboard => "leaderboard",
            Tutorial::VisitCalendar => "calendar",
            Tutorial::VisitLayouts => "layouts",
            Tutorial::Homecoming => "homecoming",
            Tutorial::Done => "done",
        }
    }

    fn tour_stops_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_tour_stops_total")
                .with_description(
                    "First-visit tour stops reached, the welcome box at the door included; the drop between two stops is where newcomers leave the tour",
                )
                .build()
        })
    }

    /// A first visit's tour stop reached: the welcome box when the tour
    /// begins, then every stop one Enter past the one before, so the count
    /// at each stop against the count at the next is the drop. `/onboard`
    /// reruns are not recorded.
    pub fn record_tour_stop(stop: Tutorial) {
        tour_stops_total().add(1, &[KeyValue::new("stop", tour_stop_label(stop))]);
    }

    fn tour_board_skips_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_tour_board_skips_total")
                .with_description(
                    "First-visit tours that left the board stop unsolved by its skip: read against the week stop's count",
                )
                .build()
        })
    }

    /// A first visit's tour skipped the board, confirmed.
    pub fn record_tour_board_skip() {
        tour_board_skips_total().add(1, &[]);
    }

    fn whats_next_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_tour_whats_next_total")
                .with_description(
                    "What a first-visit tour's closing box was answered with: read against the done stop's count, the boxes shown",
                )
                .build()
        })
    }

    fn whats_next_label(answer: WhatsNextAnswer) -> &'static str {
        match answer {
            WhatsNextAnswer::Took(WhatsNextChoice::HouseBoard(_)) => "house_board",
            WhatsNextAnswer::Took(WhatsNextChoice::Puzzle { .. }) => "puzzle",
            WhatsNextAnswer::Took(WhatsNextChoice::Dungeon) => "dungeon",
            WhatsNextAnswer::Took(WhatsNextChoice::SayHi) => "say_hi",
            WhatsNextAnswer::LookedAround => "look_around",
        }
    }

    /// The box a first visit's tour ends on was answered.
    pub fn record_whats_next(answer: WhatsNextAnswer) {
        whats_next_total().add(1, &[KeyValue::new("choice", whats_next_label(answer))]);
    }

    fn session_ends_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_session_ends_total")
                .with_description(
                    "Sessions ended, by the account's tenure and the screen that was up: where a newcomer was when they left",
                )
                .build()
        })
    }

    /// A session ended on `screen`: the last thing the person saw.
    pub fn record_session_end(tenure: Tenure, screen: Screen) {
        session_ends_total().add(
            1,
            &[
                KeyValue::new("tenure", tenure_label(tenure)),
                KeyValue::new("screen", screen_label(screen)),
            ],
        );
    }

    fn screensavers_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_screensavers_total")
                .with_description(
                    "Away screensavers put up, by what put them up, the selection mode and the piece",
                )
                .build()
        })
    }

    pub fn record_screensaver(
        trigger: ScreensaverTrigger,
        selection: AsciiSelection,
        piece: AsciiPiece,
    ) {
        let trigger = match trigger {
            ScreensaverTrigger::Idle => "idle",
            ScreensaverTrigger::Brb => "brb",
        };
        let selection = match selection {
            AsciiSelection::Piece(_) => "fixed",
            AsciiSelection::Random => "random",
            AsciiSelection::Randomer => "randomer",
        };
        screensavers_total().add(
            1,
            &[
                KeyValue::new("trigger", trigger),
                KeyValue::new("selection", selection),
                KeyValue::new("piece", piece.as_str()),
            ],
        );
    }

    fn share_cards_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_share_cards_total")
                .with_description("Share cards copied to the clipboard")
                .build()
        })
    }

    fn share_card_kind_label(kind: ShareCardKind) -> &'static str {
        match kind {
            ShareCardKind::Daily(puzzle) => puzzle.key(),
            ShareCardKind::Day => "day",
            ShareCardKind::Road => "road",
        }
    }

    /// One share card copied.
    pub fn record_share_card(kind: ShareCardKind) {
        share_cards_total().add(1, &[KeyValue::new("card", share_card_kind_label(kind))]);
    }

    fn daily_streak_days_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_daily_streak_days_total")
                .with_description(
                    "Days kept on the daily streak by a daily board win: the run's first, or one more",
                )
                .build()
        })
    }

    fn streak_day_label(day: StreakDay) -> &'static str {
        match day {
            StreakDay::First => "first",
            StreakDay::Kept { .. } => "kept",
        }
    }

    /// A daily board win kept the day on the streak.
    pub fn record_daily_streak_day(day: StreakDay) {
        daily_streak_days_total().add(1, &[KeyValue::new("day", streak_day_label(day))]);
    }

    fn rung_stars_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_rung_stars_total")
                .with_description("Stars earned by winning the day's rung on its day")
                .build()
        })
    }

    /// The day's rung won on its day: one star.
    pub fn record_rung_star() {
        rung_stars_total().add(1, &[]);
    }

    fn radio_nudges_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_radio_nudges_total")
                .with_description(
                    "Plain-ssh sessions told nothing plays over plain ssh, by where they reached for the music",
                )
                .build()
        })
    }

    fn radio_nudge_spot_label(spot: RadioNudgeSpot) -> &'static str {
        match spot {
            RadioNudgeSpot::Stations => "stations",
            RadioNudgeSpot::Booth => "booth",
            RadioNudgeSpot::Keys => "keys",
        }
    }

    /// A plain-ssh session reached for the music and got the nudge.
    pub fn record_radio_nudge(spot: RadioNudgeSpot) {
        radio_nudges_total().add(1, &[KeyValue::new("spot", radio_nudge_spot_label(spot))]);
    }

    fn comeback_moments_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_comeback_moments_total")
                .with_description(
                    "A comeback moment's box on a return day's login, by moment and what the login did with it",
                )
                .build()
        })
    }

    fn comeback_moment_label(moment: ComebackMoment) -> &'static str {
        match moment {
            ComebackMoment::HearIt => "hear_it",
            ComebackMoment::BigGames => "big_games",
            ComebackMoment::People => "people",
        }
    }

    fn comeback_beat_label(beat: ComebackBeat) -> &'static str {
        match beat {
            ComebackBeat::Shown => "shown",
            ComebackBeat::Taken => "taken",
            ComebackBeat::Skipped => "skipped",
        }
    }

    /// A login's comeback moment opened, was taken, or was kept for later.
    pub fn record_comeback(moment: ComebackMoment, beat: ComebackBeat) {
        comeback_moments_total().add(
            1,
            &[
                KeyValue::new("moment", comeback_moment_label(moment)),
                KeyValue::new("beat", comeback_beat_label(beat)),
            ],
        );
    }

    fn sliding_puzzle_art_load_label(load: SlidingPuzzleArtLoad) -> &'static str {
        match load {
            SlidingPuzzleArtLoad::Featured => "featured",
            SlidingPuzzleArtLoad::Empty => "empty",
            SlidingPuzzleArtLoad::Failed => "failed",
        }
    }

    fn sliding_puzzle_art_loads_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_sliding_puzzle_art_loads_total")
                .with_description(
                    "Sliding Puzzle daily art loads: a gallery piece featured, an empty backlog, or a failure",
                )
                .build()
        })
    }

    /// One session asked for the day's Sliding Puzzle art.
    pub fn record_sliding_puzzle_art(load: SlidingPuzzleArtLoad) {
        sliding_puzzle_art_loads_total().add(
            1,
            &[KeyValue::new(
                "outcome",
                sliding_puzzle_art_load_label(load),
            )],
        );
    }

    fn daily_win_payout_label(payout: DailyWinPayout) -> &'static str {
        match payout {
            DailyWinPayout::Paid => "paid",
            DailyWinPayout::Unplayed => "unplayed",
            DailyWinPayout::PairDayCapped => "pair_day_capped",
            DailyWinPayout::Failed => "failed",
        }
    }

    pub fn record_daily_win_payout(payout: DailyWinPayout) {
        daily_win_payouts_total().add(
            1,
            &[KeyValue::new("outcome", daily_win_payout_label(payout))],
        );
    }

    fn daily_snapshot_row_rejected_label(error: &SnapshotRowError) -> &'static str {
        match error {
            SnapshotRowError::UnknownGame(_) => "unknown_game",
            SnapshotRowError::NoOpponent => "no_opponent",
            SnapshotRowError::UnknownResult(_) => "unknown_result",
            SnapshotRowError::UnreadableState(_) => "unreadable_state",
        }
    }

    pub fn record_daily_snapshot_row_rejected(error: &SnapshotRowError) {
        daily_snapshot_rows_rejected_total().add(
            1,
            &[KeyValue::new(
                "reason",
                daily_snapshot_row_rejected_label(error),
            )],
        );
    }

    fn realm_payout_label(payout: RealmPayout) -> &'static str {
        match payout {
            RealmPayout::Paid => "paid",
            RealmPayout::AlreadyPaid => "already_paid",
            RealmPayout::Unearned => "unearned",
            RealmPayout::Dissolved => "dissolved",
            RealmPayout::Failed => "failed",
        }
    }

    pub fn record_realm_payout(payout: RealmPayout) {
        realm_payouts_total().add(1, &[KeyValue::new("outcome", realm_payout_label(payout))]);
    }

    fn realm_season_open_label(outcome: RealmSeasonOpen) -> &'static str {
        match outcome {
            RealmSeasonOpen::Opened => "opened",
            RealmSeasonOpen::Standing => "standing",
            RealmSeasonOpen::Failed => "failed",
        }
    }

    pub fn record_realm_season_open(outcome: RealmSeasonOpen) {
        realm_seasons_total().add(
            1,
            &[KeyValue::new("outcome", realm_season_open_label(outcome))],
        );
    }

    fn realm_chat_room_attach_label(outcome: RealmChatRoomAttach) -> &'static str {
        match outcome {
            RealmChatRoomAttach::Attached => "attached",
            RealmChatRoomAttach::Failed => "failed",
        }
    }

    pub fn record_realm_chat_room_attach(outcome: RealmChatRoomAttach) {
        realm_chat_room_attachments_total().add(
            1,
            &[KeyValue::new(
                "outcome",
                realm_chat_room_attach_label(outcome),
            )],
        );
    }

    pub fn record_realm_chat_rooms_reaped(deleted: u64) {
        realm_chat_rooms_reaped_total().add(deleted, &[]);
    }

    fn realm_night_label(outcome: RealmNightOutcome) -> &'static str {
        match outcome {
            RealmNightOutcome::Resolved => "resolved",
            RealmNightOutcome::Won => "won",
            RealmNightOutcome::Dissolved => "dissolved",
            RealmNightOutcome::Failed => "failed",
        }
    }

    pub fn record_realm_night(outcome: RealmNightOutcome) {
        realm_nights_total().add(1, &[KeyValue::new("outcome", realm_night_label(outcome))]);
    }

    fn realm_fight_label(result: RealmFightResult) -> &'static str {
        match result {
            RealmFightResult::Taken => "taken",
            RealmFightResult::Held => "held",
            RealmFightResult::Bounced => "bounced",
            RealmFightResult::Fizzled => "fizzled",
        }
    }

    pub fn record_realm_fights(result: RealmFightResult, count: u32) {
        realm_fights_total().add(
            u64::from(count),
            &[KeyValue::new("result", realm_fight_label(result))],
        );
    }

    fn realm_order_label(outcome: RealmOrderOutcome) -> &'static str {
        match outcome {
            RealmOrderOutcome::Placed => "placed",
            RealmOrderOutcome::Withdrawn => "withdrawn",
            RealmOrderOutcome::Refused => "refused",
        }
    }

    pub fn record_realm_order(outcome: RealmOrderOutcome) {
        realm_orders_total().add(1, &[KeyValue::new("outcome", realm_order_label(outcome))]);
    }

    fn realm_snapshot_row_rejected_label(error: &RealmSnapshotRowError) -> &'static str {
        match error {
            RealmSnapshotRowError::UnreadableState(_) => "unreadable_state",
        }
    }

    pub fn record_realm_snapshot_row_rejected(error: &RealmSnapshotRowError) {
        realm_snapshot_rows_rejected_total().add(
            1,
            &[KeyValue::new(
                "reason",
                realm_snapshot_row_rejected_label(error),
            )],
        );
    }

    fn irc_history_request_label(request: IrcHistoryRequest) -> &'static str {
        match request {
            IrcHistoryRequest::Explicit => "explicit",
            IrcHistoryRequest::JoinReplay => "join_replay",
        }
    }

    fn irc_history_outcome_label(outcome: IrcHistoryOutcome) -> &'static str {
        match outcome {
            IrcHistoryOutcome::Served => "served",
            IrcHistoryOutcome::RateLimited => "rate_limited",
            IrcHistoryOutcome::InvalidRequest => "invalid_request",
            IrcHistoryOutcome::InvalidTarget => "invalid_target",
            IrcHistoryOutcome::InvalidReference => "invalid_reference",
            IrcHistoryOutcome::Failed => "failed",
        }
    }

    pub fn record_irc_history(request: IrcHistoryRequest, outcome: IrcHistoryOutcome) {
        irc_history_requests_total().add(
            1,
            &[
                KeyValue::new("request", irc_history_request_label(request)),
                KeyValue::new("outcome", irc_history_outcome_label(outcome)),
            ],
        );
    }

    fn pool_shot_outcome_label(outcome: PoolShotOutcome) -> &'static str {
        match outcome {
            PoolShotOutcome::Settled => "settled",
            PoolShotOutcome::Truncated => "truncated",
            PoolShotOutcome::Rejected => "rejected",
        }
    }

    /// One daily pool shot reached the end of the only path it has. `settled`
    /// is the denominator the other two are read against: a little `rejected`
    /// is players and clients disagreeing, a rising `rejected` is a desync,
    /// and any `truncated` at all is the physics.
    pub fn record_pool_shot(outcome: PoolShotOutcome) {
        pool_shots_total().add(
            1,
            &[KeyValue::new("outcome", pool_shot_outcome_label(outcome))],
        );
    }

    /// A share pays a flat reward, so one counter tracks the shares and
    /// another the chips they minted; the two together are the sink-free
    /// half of the News economy.
    fn news_share_reward_label(reward: NewsShareReward) -> &'static str {
        match reward {
            NewsShareReward::Paid => "paid",
            NewsShareReward::RepeatUrl => "repeat_url",
            NewsShareReward::DailyCapReached => "daily_cap",
        }
    }

    pub fn record_news_shared(reward: NewsShareReward) {
        news_shares_total().add(
            1,
            &[KeyValue::new("reward", news_share_reward_label(reward))],
        );
        news_share_chips_paid_total().add(reward.chips() as u64, &[]);
    }

    /// `unavailable` is a share the gate rejected without a verdict; a run of
    /// them is an fxtwitter outage.
    fn news_x_media_lookup_label(lookup: XMediaLookup) -> &'static str {
        match lookup {
            XMediaLookup::Clean => "clean",
            XMediaLookup::Sensitive => "sensitive",
            XMediaLookup::Unavailable => "unavailable",
        }
    }

    pub fn record_news_x_media_lookup(lookup: XMediaLookup) {
        news_x_media_lookups_total().add(
            1,
            &[KeyValue::new("outcome", news_x_media_lookup_label(lookup))],
        );
    }

    /// A run of one failure label is what a site blocking the fetch, or a
    /// readability regression, looks like.
    fn news_body_fetch_label(outcome: BodyFetchOutcome) -> &'static str {
        match outcome {
            BodyFetchOutcome::Ready => "ready",
            BodyFetchOutcome::Skipped => "skipped",
            BodyFetchOutcome::StoreFailed => "store_failed",
            BodyFetchOutcome::Failed(BodyFetchFailure::Fetch) => "fetch",
            BodyFetchOutcome::Failed(BodyFetchFailure::NotHtml) => "not_html",
            BodyFetchOutcome::Failed(BodyFetchFailure::Encoding) => "encoding",
            BodyFetchOutcome::Failed(BodyFetchFailure::TooLarge) => "too_large",
            BodyFetchOutcome::Failed(BodyFetchFailure::Timeout) => "timeout",
            BodyFetchOutcome::Failed(BodyFetchFailure::Extract) => "extract",
            BodyFetchOutcome::Failed(BodyFetchFailure::Empty) => "empty",
        }
    }

    pub fn record_news_body_fetch(outcome: BodyFetchOutcome) {
        news_body_fetches_total().add(
            1,
            &[KeyValue::new("outcome", news_body_fetch_label(outcome))],
        );
    }

    fn news_body_status_label(status: BodyStatus) -> &'static str {
        match status {
            BodyStatus::Pending => "pending",
            BodyStatus::Ready { .. } => "ready",
            BodyStatus::Unavailable => "unavailable",
        }
    }

    pub fn record_news_reader_opened(status: BodyStatus) {
        news_reader_opens_total().add(1, &[KeyValue::new("body", news_body_status_label(status))]);
    }

    fn video_watch_source_label(source: &WatchSource) -> &'static str {
        match source {
            WatchSource::NewsArticle(_) => "news",
            WatchSource::ChatLink => "chat",
            WatchSource::LiveStream(_) => "stream",
        }
    }

    fn video_watch_label(outcome: WatchOutcome) -> &'static str {
        match outcome {
            WatchOutcome::Opened => "opened",
            WatchOutcome::Setup => "setup",
            WatchOutcome::Played => "played",
            WatchOutcome::Ended => "ended",
            WatchOutcome::Failed => "failed",
            WatchOutcome::Lost => "lost",
        }
    }

    /// Setup against opened is how many people want to watch and cannot;
    /// a run of failed or lost is a CLI or mpv regression. `source` is the
    /// surface that asked: a News story, a YouTube link in chat, or a live
    /// stream's room.
    pub(crate) fn record_video_watch(source: &WatchSource, outcome: WatchOutcome) {
        video_watches_total().add(
            1,
            &[
                KeyValue::new("source", video_watch_source_label(source)),
                KeyValue::new("outcome", video_watch_label(outcome)),
            ],
        );
    }

    fn stream_sound_label(sound: StreamSound) -> &'static str {
        match sound {
            StreamSound::Stream => "stream",
            StreamSound::Music => "music",
        }
    }

    /// Music against stream is how often people would rather keep the
    /// house playing under a stream.
    pub(crate) fn record_stream_sound_switch(sound: StreamSound) {
        stream_sound_switches_total().add(1, &[KeyValue::new("sound", stream_sound_label(sound))]);
    }

    /// The picture is one choice for the session; `place` is where the
    /// key was pressed, so it says whether people size it in the stream's
    /// room or once it has followed them out.
    pub(crate) fn record_stream_picture_switch(place: StreamPlace, picture: StreamPicture) {
        let place = match place {
            StreamPlace::OwnRoom => "own_room",
            StreamPlace::Elsewhere => "elsewhere",
        };
        let picture = match picture {
            StreamPicture::Small => "small",
            StreamPicture::Mid => "mid",
            StreamPicture::Full => "full",
            StreamPicture::Off => "off",
        };
        stream_picture_switches_total().add(
            1,
            &[
                KeyValue::new("place", place),
                KeyValue::new("picture", picture),
            ],
        );
    }

    fn news_save_label(outcome: NewsSaveOutcome) -> &'static str {
        match outcome {
            NewsSaveOutcome::Saved => "saved",
            NewsSaveOutcome::Unsaved => "unsaved",
            NewsSaveOutcome::Full => "full",
        }
    }

    fn pulse_sample_label(outcome: PulseSampleOutcome) -> &'static str {
        match outcome {
            PulseSampleOutcome::Recorded => "recorded",
            PulseSampleOutcome::WriteFailed => "write_failed",
            PulseSampleOutcome::ReadFailed => "read_failed",
        }
    }

    /// One a bucket per replica; a run of failures is the pulse tile going
    /// stale everywhere.
    pub fn record_pulse_sample(outcome: PulseSampleOutcome) {
        pulse_samples_total().add(1, &[KeyValue::new("outcome", pulse_sample_label(outcome))]);
    }

    /// Saved against unsaved is how much the shelf gets used; a run of
    /// full is readers wanting a bigger one.
    pub fn record_news_save(outcome: NewsSaveOutcome) {
        news_saves_total().add(1, &[KeyValue::new("outcome", news_save_label(outcome))]);
    }

    fn news_card_label(outcome: NewsCardOutcome) -> &'static str {
        match outcome {
            NewsCardOutcome::Posted => "posted",
            NewsCardOutcome::Refused => "refused",
            NewsCardOutcome::PostFailed => "post_failed",
            NewsCardOutcome::LinkFailed => "link_failed",
            NewsCardOutcome::ShareGone => "share_gone",
        }
    }

    /// Every share tries one card in #lounge; anything but posted is a
    /// share people only find in News.
    pub fn record_news_card(outcome: NewsCardOutcome) {
        news_cards_total().add(1, &[KeyValue::new("outcome", news_card_label(outcome))]);
    }

    /// A failed fetch leaves the story its ascii art until it leaves the
    /// snapshot or the replica restarts.
    pub fn record_news_thumbnail(outcome: NewsThumbnailFetch) {
        let outcome = match outcome {
            NewsThumbnailFetch::Fetched => "fetched",
            NewsThumbnailFetch::Failed => "failed",
        };
        news_thumbnails_total().add(1, &[KeyValue::new("outcome", outcome)]);
    }

    fn gallery_card_label(outcome: GalleryCardOutcome) -> &'static str {
        match outcome {
            GalleryCardOutcome::Posted => "posted",
            GalleryCardOutcome::Refused => "refused",
            GalleryCardOutcome::PostFailed => "post_failed",
            GalleryCardOutcome::LinkFailed => "link_failed",
            GalleryCardOutcome::PieceGone => "piece_gone",
        }
    }

    /// Every piece hung tries one card in #lounge.
    pub fn record_gallery_card(outcome: GalleryCardOutcome) {
        gallery_cards_total().add(1, &[KeyValue::new("outcome", gallery_card_label(outcome))]);
    }

    fn vote_call_label(outcome: VoteCallOutcome) -> &'static str {
        match outcome {
            VoteCallOutcome::Posted => "posted",
            VoteCallOutcome::Refused => "refused",
            VoteCallOutcome::ClaimFailed => "claim_failed",
            VoteCallOutcome::PostFailed => "post_failed",
            VoteCallOutcome::LinkFailed => "link_failed",
        }
    }

    /// A closing-week vote call that was due and not already claimed.
    pub fn record_gallery_vote_call(outcome: VoteCallOutcome) {
        gallery_vote_calls_total().add(1, &[KeyValue::new("outcome", vote_call_label(outcome))]);
    }

    /// Same shape as the News share: one counter for the submissions and one
    /// for the chips they minted, so the tracks that came in past the day's
    /// cap are visible beside the paid ones.
    fn song_queue_reward_label(reward: SongQueueReward) -> &'static str {
        match reward {
            SongQueueReward::Paid => "paid",
            SongQueueReward::DailyCapReached => "daily_cap",
        }
    }

    fn thumbnail_fetch_label(outcome: ThumbnailFetch) -> &'static str {
        match outcome {
            ThumbnailFetch::Fetched => "fetched",
            ThumbnailFetch::Failed => "failed",
        }
    }

    pub fn record_radio_meta_poll(feed: PolledFeed, outcome: PollOutcome) {
        let feed = match feed {
            PolledFeed::Plaza => "plaza",
            PolledFeed::CodeRadio => "coderadio",
            PolledFeed::ParadiseMain => "paradise_main",
            PolledFeed::ParadiseMellow => "paradise_mellow",
            PolledFeed::ParadiseRock => "paradise_rock",
            PolledFeed::ParadiseGlobe => "paradise_globe",
            PolledFeed::ParadiseBeyond => "paradise_beyond",
            PolledFeed::ParadiseKfat => "paradise_kfat",
            PolledFeed::FipJazz => "fip_jazz",
            PolledFeed::SwissJazz => "swiss_jazz",
            PolledFeed::SwissClassic => "swiss_classic",
        };
        let outcome = match outcome {
            PollOutcome::Updated => "updated",
            PollOutcome::NoTrack => "no_track",
            PollOutcome::Failed => "failed",
        };
        radio_meta_polls_total().add(
            1,
            &[
                KeyValue::new("feed", feed),
                KeyValue::new("outcome", outcome),
            ],
        );
    }

    pub fn record_booth_thumbnail(outcome: ThumbnailFetch) {
        booth_thumbnails_total().add(
            1,
            &[KeyValue::new("outcome", thumbnail_fetch_label(outcome))],
        );
    }

    fn booth_favorite_step_label(outcome: BoothFavoriteOutcome) -> &'static str {
        match outcome {
            BoothFavoriteOutcome::Loaded | BoothFavoriteOutcome::LoadFailed => "load",
            BoothFavoriteOutcome::Added
            | BoothFavoriteOutcome::AlreadyFavorite
            | BoothFavoriteOutcome::Full
            | BoothFavoriteOutcome::AddFailed => "add",
            BoothFavoriteOutcome::Removed
            | BoothFavoriteOutcome::AlreadyGone
            | BoothFavoriteOutcome::RemoveFailed => "remove",
        }
    }

    fn booth_favorite_outcome_label(outcome: BoothFavoriteOutcome) -> &'static str {
        match outcome {
            BoothFavoriteOutcome::Loaded => "loaded",
            BoothFavoriteOutcome::Added => "added",
            BoothFavoriteOutcome::AlreadyFavorite => "already_favorite",
            BoothFavoriteOutcome::Full => "full",
            BoothFavoriteOutcome::Removed => "removed",
            BoothFavoriteOutcome::AlreadyGone => "already_gone",
            BoothFavoriteOutcome::LoadFailed
            | BoothFavoriteOutcome::AddFailed
            | BoothFavoriteOutcome::RemoveFailed => "failed",
        }
    }

    /// Added against removed is how much favorites get used; a run of full
    /// is listeners wanting a bigger list; failed by step is the error rate.
    pub fn record_booth_favorite(outcome: BoothFavoriteOutcome) {
        booth_favorites_total().add(
            1,
            &[
                KeyValue::new("step", booth_favorite_step_label(outcome)),
                KeyValue::new("outcome", booth_favorite_outcome_label(outcome)),
            ],
        );
    }

    pub fn record_song_queued(reward: SongQueueReward) {
        songs_queued_total().add(
            1,
            &[KeyValue::new("reward", song_queue_reward_label(reward))],
        );
        song_queue_chips_paid_total().add(reward.chips() as u64, &[]);
    }

    pub fn record_gild_bought(tier: GildTier) {
        chat_gilds_total().add(1, &[KeyValue::new("tier", gild_tier_label(tier))]);
    }

    pub fn record_gild_refused(refusal: GildRefusal) {
        chat_gilds_refused_total().add(1, &[KeyValue::new("reason", gild_refusal_label(refusal))]);
    }

    pub(crate) fn record_chat_send_refused(refusal: &SendRefusal) {
        chat_sends_refused_total().add(1, &[KeyValue::new("reason", send_refusal_label(refusal))]);
    }

    pub fn record_bonsai_action(action: BonsaiAction, result: BonsaiActionResult) {
        bonsai_actions_total().add(
            1,
            &[
                KeyValue::new("action", bonsai_action_label(action)),
                KeyValue::new("result", bonsai_action_result_label(result)),
            ],
        );
    }

    pub fn record_pet_action(action: PetAction, result: PetActionResult) {
        pet_actions_total().add(
            1,
            &[
                KeyValue::new("action", pet_action_label(action)),
                KeyValue::new("result", pet_action_result_label(result)),
            ],
        );
    }

    pub fn record_pet_day() {
        pet_days_total().add(1, &[]);
    }

    pub fn record_pet_stage_up(stage: late_core::models::pet::Stage) {
        pet_stage_ups_total().add(1, &[KeyValue::new("stage", stage.as_str())]);
    }

    pub fn record_pet_treat(kind: late_core::models::pet::TreatKind, beat: TreatBeat) {
        pet_treats_total().add(
            1,
            &[
                KeyValue::new("kind", kind.as_str()),
                KeyValue::new("beat", pet_treat_beat_label(beat)),
            ],
        );
    }

    pub fn record_pet_visit(beat: VisitBeat) {
        pet_visits_total().add(1, &[KeyValue::new("beat", pet_visit_beat_label(beat))]);
    }

    pub fn record_pet_spar(outcome: SparStartLabel) {
        pet_spars_total().add(
            1,
            &[KeyValue::new("outcome", pet_spar_start_label(outcome))],
        );
    }

    pub fn record_pet_spar_corner(outcome: SparCornerLabel) {
        pet_spar_corners_total().add(
            1,
            &[KeyValue::new("outcome", pet_spar_corner_label(outcome))],
        );
    }

    pub fn record_pet_spar_payout(outcome: SparPayoutLabel) {
        pet_spar_payouts_total().add(
            1,
            &[KeyValue::new("outcome", pet_spar_payout_label(outcome))],
        );
    }

    pub fn record_pet_spar_bell(outcome: SparBellLabel) {
        pet_spar_bells_total().add(1, &[KeyValue::new("outcome", pet_spar_bell_label(outcome))]);
    }

    /// A settled round. The price is burned whole, and the
    /// drinks are counted separately from the rounds because the interesting
    /// number is how many of them ever get drunk.
    pub fn record_round_bought(patrons: i64, chips: i64) {
        rounds_total().add(1, &[]);
        round_drinks_granted_total().add(patrons.max(0) as u64, &[]);
        round_chips_burned_total().add(chips.max(0) as u64, &[]);
    }

    pub fn record_round_refused(refusal: RoundRefusal) {
        rounds_refused_total().add(1, &[KeyValue::new("reason", round_refusal_label(refusal))]);
    }

    /// A settled gift drink: one credit, its price burned whole. The pour
    /// itself counts under `record_round_drink_cashed` when the recipient
    /// orders, like any other credit.
    pub fn record_gift_drink_bought(chips: i64) {
        gift_drinks_total().add(1, &[]);
        gift_drink_chips_burned_total().add(chips.max(0) as u64, &[]);
    }

    /// Super Snake winnings a settlement dropped at the daily limit.
    pub fn record_ssnake_chips_withheld(chips: i64) {
        ssnake_chips_withheld_total().add(chips.max(0) as u64, &[]);
    }

    /// A poker seat refused at the daily loss limit.
    pub fn record_poker_loss_limit_refusal() {
        poker_loss_limit_refusals_total().add(1, &[]);
    }

    pub fn record_gift_drink_refused(refusal: GiftDrinkRefusal) {
        gift_drinks_refused_total().add(
            1,
            &[KeyValue::new("reason", gift_drink_refusal_label(refusal))],
        );
    }

    /// A pour ordered off the Nightcap menu (rounds count under
    /// `record_round_bought`, whichever bar they were bought at).
    pub fn record_nightcap_order(result: NightcapOrderResult) {
        nightcap_orders_total().add(1, &[KeyValue::new("result", nightcap_order_label(result))]);
    }

    /// A patron walked up and drank a credit somebody else paid for.
    pub fn record_round_drink_cashed() {
        round_drinks_cashed_total().add(1, &[]);
    }

    fn bartender_memory_write_label(write: BartenderMemoryWrite) -> &'static str {
        match write {
            BartenderMemoryWrite::ExchangeStored => "exchange_stored",
            BartenderMemoryWrite::RequestedStored => "requested_stored",
            BartenderMemoryWrite::TurnedAway => "turned_away",
            BartenderMemoryWrite::AlreadyStored => "already_stored",
            BartenderMemoryWrite::Wiped => "wiped",
            BartenderMemoryWrite::ExchangeFailed => "exchange_failed",
            BartenderMemoryWrite::RequestedFailed => "requested_failed",
            BartenderMemoryWrite::WipeFailed => "wipe_failed",
        }
    }

    fn bartender_memory_writes_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_bartender_memory_writes_total")
                .with_description(
                    "@bartender memory writes (kept exchanges, remember requests, forget-me wipes) by outcome",
                )
                .build()
        })
    }

    pub fn record_bartender_memory(write: BartenderMemoryWrite) {
        bartender_memory_writes_total().add(
            1,
            &[KeyValue::new(
                "outcome",
                bartender_memory_write_label(write),
            )],
        );
    }

    /// The house's off-thread work at the Nightcap failed. Orders are counted
    /// under `record_nightcap_order`; this is what a healthy order counter
    /// cannot see: a quiet bar or a stale menu.
    pub fn record_nightcap_house_failure(failure: NightcapHouseFailure) {
        nightcap_house_failures_total().add(
            1,
            &[KeyValue::new("work", nightcap_house_failure_label(failure))],
        );
    }

    /// A settled buy. Two counters, because the burn is only visible as the
    /// gap between what went in and what came out.
    pub fn record_pot_tickets_bought(tickets: i64, chips: i64) {
        pot_tickets_total().add(tickets.max(0) as u64, &[]);
        pot_chips_in_total().add(chips.max(0) as u64, &[]);
    }

    pub fn record_pot_buy_refused(refusal: PotRefusal) {
        pot_buys_refused_total().add(1, &[KeyValue::new("reason", pot_refusal_label(refusal))]);
    }

    /// A settled draw with a winner. A pot that rolled empty records nothing:
    /// no chips moved. The ticket count rides its own counter rather than a
    /// label, since a per-draw number would be unbounded cardinality.
    pub fn record_pot_drawn(payout: i64, tickets: i64) {
        pot_draws_total().add(1, &[]);
        pot_tickets_drawn_total().add(tickets.max(0) as u64, &[]);
        pot_chips_out_total().add(payout.max(0) as u64, &[]);
    }

    /// The sweep's reminder arm. Only the claims that happened or errored
    /// count; a sweep with no pot in its window is silence, not an outcome.
    pub fn record_pot_reminder(outcome: PotReminderOutcome) {
        pot_reminders_total().add(1, &[KeyValue::new("outcome", pot_reminder_label(outcome))]);
    }

    /// One open asked of the house field, however it ended.
    pub fn record_field_open(result: crate::app::field::svc::OpenResult) {
        use crate::app::field::svc::OpenResult;
        let (result, reason) = match result {
            OpenResult::Opened => ("opened", "none"),
            OpenResult::Crater => ("crater", "none"),
            OpenResult::Refused(refusal) => ("refused", field_refusal_label(refusal)),
            OpenResult::Failed => ("failed", "none"),
        };
        field_opens_total().add(
            1,
            &[
                KeyValue::new("result", result),
                KeyValue::new("reason", reason),
            ],
        );
    }

    /// The cells one open uncovered. Its own counter rather than a label:
    /// a flood's size is unbounded cardinality.
    pub fn record_field_cells_opened(cells: u32) {
        field_cells_opened_total().add(u64::from(cells), &[]);
    }

    pub fn record_field_board_cleared(game: late_core::models::field::FieldGame) {
        field_boards_cleared_total().add(1, &[KeyValue::new("game", game.as_str())]);
    }

    /// The board a vote raised.
    pub fn record_field_board_raised(game: late_core::models::field::FieldGame) {
        field_boards_raised_total().add(1, &[KeyValue::new("raised", game.as_str())]);
    }

    /// One vote on the next board, however it ended.
    pub fn record_field_vote(result: crate::app::field::svc::VoteResult) {
        use crate::app::field::svc::VoteResult;
        let (result, game) = match result {
            VoteResult::Cast(game) => ("cast", game.as_str()),
            VoteResult::Refused(_) => ("refused", "none"),
            VoteResult::Failed => ("failed", "none"),
        };
        field_votes_total().add(
            1,
            &[KeyValue::new("result", result), KeyValue::new("game", game)],
        );
    }

    /// The opening sweep's claim. Only the claims that happened or errored
    /// count; a sweep with no opening due is silence, not an outcome.
    pub fn record_field_opening(outcome: crate::app::field::svc::OpeningOutcome) {
        use crate::app::field::svc::OpeningOutcome;
        let outcome = match outcome {
            OpeningOutcome::Posted => "posted",
            OpeningOutcome::Failed => "failed",
        };
        field_openings_total().add(1, &[KeyValue::new("outcome", outcome)]);
    }

    pub fn record_field_rewards_paid(hands: u32) {
        field_rewards_paid_total().add(u64::from(hands), &[]);
    }

    /// One mark asked of the house field, however it ended.
    pub fn record_field_mark(result: crate::app::field::svc::MarkResult) {
        use crate::app::field::svc::MarkResult;
        use late_core::models::field::FieldMarkKind;
        let (result, reason) = match result {
            MarkResult::Set(FieldMarkKind::Flag) => ("flag", "none"),
            MarkResult::Set(FieldMarkKind::Question) => ("question", "none"),
            MarkResult::Cleared => ("cleared", "none"),
            MarkResult::Refused(refusal) => ("refused", field_refusal_label(refusal)),
            MarkResult::Failed => ("failed", "none"),
        };
        field_marks_total().add(
            1,
            &[
                KeyValue::new("result", result),
                KeyValue::new("reason", reason),
            ],
        );
    }

    pub fn record_calendar_write(write: CalendarWrite) {
        calendar_writes_total().add(1, &[KeyValue::new("write", calendar_write_label(write))]);
    }

    pub fn record_calendar_refusal(kind: CalendarRefusalKind) {
        calendar_refusals_total().add(
            1,
            &[KeyValue::new(
                "reason",
                crate::app::calendar::svc::refusal_label(kind),
            )],
        );
    }

    pub fn record_calendar_failure(op: CalendarOp) {
        calendar_failures_total().add(1, &[KeyValue::new("op", calendar_op_label(op))]);
    }

    pub fn record_calendar_announcement(announcement: CalendarAnnouncement) {
        calendar_announcements_total().add(
            1,
            &[KeyValue::new(
                "line",
                calendar_announcement_label(announcement),
            )],
        );
    }

    pub fn record_referral_attach(source: ReferralSource, outcome: ReferralAttachOutcome) {
        referral_attaches_total().add(
            1,
            &[
                KeyValue::new("source", referral_source_label(source)),
                KeyValue::new("outcome", referral_attach_label(outcome)),
            ],
        );
    }

    pub fn record_referral_settlement(settlement: ReferralSettlement) {
        referral_settlements_total().add(
            1,
            &[KeyValue::new(
                "outcome",
                referral_settlement_label(settlement),
            )],
        );
    }

    pub fn record_newcomer_minute(result: NewcomerMinuteResult) {
        newcomer_minutes_total().add(1, &[KeyValue::new("result", newcomer_minute_label(result))]);
    }

    /// The award loop's roll arm. Only claims that won or errored count; a
    /// claim that finds the month already claimed or empty, or a tick that
    /// makes no claim, is silence, not an outcome.
    pub fn record_award_announcement(outcome: AwardAnnouncementOutcome) {
        award_announcements_total().add(
            1,
            &[KeyValue::new("outcome", award_announcement_label(outcome))],
        );
    }

    fn translation_result_label(result: TranslationResult) -> &'static str {
        match result {
            TranslationResult::CacheHit => "cache_hit",
            TranslationResult::Translated => "translated",
            TranslationResult::SameLanguage => "same_language",
            TranslationResult::Failed => "failed",
            TranslationResult::CapExhausted => "cap_exhausted",
            TranslationResult::Stale => "stale",
        }
    }

    fn chat_translations_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_chat_translations_total")
                .with_description("Chat message translation requests by resolution")
                .build()
        })
    }

    pub fn record_chat_translation(result: TranslationResult) {
        chat_translations_total().add(
            1,
            &[KeyValue::new("result", translation_result_label(result))],
        );
    }

    fn video_blurb_result_label(result: VideoBlurbResult) -> &'static str {
        match result {
            VideoBlurbResult::CacheHit => "cache_hit",
            VideoBlurbResult::Written => "written",
            VideoBlurbResult::Nothing => "nothing",
            VideoBlurbResult::CapExhausted => "cap_exhausted",
            VideoBlurbResult::Unavailable => "unavailable",
            VideoBlurbResult::ClaimedElsewhere => "claimed_elsewhere",
            VideoBlurbResult::Failed => "failed",
        }
    }

    fn chat_video_blurbs_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_chat_video_blurbs_total")
                .with_description("Requests for a chat video's one-line description by resolution")
                .build()
        })
    }

    pub fn record_video_blurb(result: VideoBlurbResult) {
        chat_video_blurbs_total().add(
            1,
            &[KeyValue::new("result", video_blurb_result_label(result))],
        );
    }

    fn summary_result_label(result: SummaryResult) -> &'static str {
        match result {
            SummaryResult::Summarized => "summarized",
            SummaryResult::Empty => "empty",
            SummaryResult::InFlight => "in_flight",
            SummaryResult::Cooldown => "cooldown",
            SummaryResult::CapExhausted => "cap_exhausted",
            SummaryResult::Unavailable => "unavailable",
            SummaryResult::Failed => "failed",
        }
    }

    fn chat_summaries_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_chat_summaries_total")
                .with_description("Chat /summary catch-up requests by resolution")
                .build()
        })
    }

    pub fn record_chat_summary(result: SummaryResult) {
        chat_summaries_total().add(1, &[KeyValue::new("result", summary_result_label(result))]);
    }

    fn paper_print_result_label(result: PaperPrintResult) -> &'static str {
        match result {
            PaperPrintResult::Printed => "printed",
            PaperPrintResult::Quiet => "quiet",
            PaperPrintResult::Lost => "lost",
            PaperPrintResult::Failed => "failed",
        }
    }

    fn paper_prints_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_paper_prints_total")
                .with_description("Daily paper pages (rooms and sections) by print result")
                .build()
        })
    }

    pub fn record_paper_print(result: PaperPrintResult) {
        paper_prints_total().add(
            1,
            &[KeyValue::new("result", paper_print_result_label(result))],
        );
    }

    fn paper_open_result_label(result: PaperOpenResult) -> &'static str {
        match result {
            PaperOpenResult::Login => "login",
            PaperOpenResult::Command => "command",
            PaperOpenResult::Browse => "browse",
            PaperOpenResult::Empty => "empty",
            PaperOpenResult::NotPrinted => "not_printed",
            PaperOpenResult::AlreadyShown => "already_shown",
            PaperOpenResult::Failed => "failed",
        }
    }

    fn paper_opens_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_paper_opens_total")
                .with_description("Daily paper open requests (login pop and /paper) by resolution")
                .build()
        })
    }

    pub fn record_paper_open(result: PaperOpenResult) {
        paper_opens_total().add(
            1,
            &[KeyValue::new("result", paper_open_result_label(result))],
        );
    }

    fn herald_post_result_label(result: HeraldPostResult) -> &'static str {
        match result {
            HeraldPostResult::Posted => "posted",
            HeraldPostResult::Skipped => "skipped",
            HeraldPostResult::Lost => "lost",
            HeraldPostResult::Failed => "failed",
        }
    }

    fn herald_posts_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_herald_posts_total")
                .with_description("The herald's posts by result")
                .build()
        })
    }

    pub fn record_herald_post(
        slot: late_core::models::herald::HeraldSlot,
        result: HeraldPostResult,
    ) {
        herald_posts_total().add(
            1,
            &[
                KeyValue::new("slot", slot.as_str()),
                KeyValue::new("result", herald_post_result_label(result)),
            ],
        );
    }

    fn herald_delivery_result_label(result: HeraldDeliveryResult) -> &'static str {
        match result {
            HeraldDeliveryResult::Delivered => "delivered",
            HeraldDeliveryResult::Failed => "failed",
        }
    }

    fn herald_deliveries_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_herald_deliveries_total")
                .with_description("The herald's post landing on each network, by result")
                .build()
        })
    }

    pub fn record_herald_delivery(
        network: late_core::models::herald::HeraldNetwork,
        result: HeraldDeliveryResult,
    ) {
        herald_deliveries_total().add(
            1,
            &[
                KeyValue::new("network", network.as_str()),
                KeyValue::new("result", herald_delivery_result_label(result)),
            ],
        );
    }

    fn herald_look_result_label(result: HeraldLookResult) -> &'static str {
        match result {
            HeraldLookResult::Clean => "clean",
            HeraldLookResult::Warned => "warned",
            HeraldLookResult::Unseen => "unseen",
            HeraldLookResult::Drawn => "drawn",
            HeraldLookResult::Failed => "failed",
        }
    }

    fn herald_looks_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_herald_looks_total")
                .with_description("The herald's look at a picture, by result")
                .build()
        })
    }

    pub fn record_herald_look(result: HeraldLookResult) {
        herald_looks_total().add(
            1,
            &[KeyValue::new("result", herald_look_result_label(result))],
        );
    }

    fn herald_brief_result_label(result: HeraldBriefResult) -> &'static str {
        match result {
            HeraldBriefResult::Model => "model",
            HeraldBriefResult::AsWritten => "as_written",
            HeraldBriefResult::Failed => "failed",
        }
    }

    fn herald_briefs_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_herald_briefs_total")
                .with_description("The herald's brief of an announcement, by result")
                .build()
        })
    }

    pub fn record_herald_brief(result: HeraldBriefResult) {
        herald_briefs_total().add(
            1,
            &[KeyValue::new("result", herald_brief_result_label(result))],
        );
    }

    fn herald_project_result_label(result: HeraldProjectResult) -> &'static str {
        match result {
            HeraldProjectResult::Written => "written",
            HeraldProjectResult::Refused => "refused",
            HeraldProjectResult::AiOff => "ai_off",
            HeraldProjectResult::Failed => "failed",
        }
    }

    fn herald_projects_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_herald_projects_total")
                .with_description("The herald's write-up of a member's project, by result")
                .build()
        })
    }

    pub fn record_herald_project(result: HeraldProjectResult) {
        herald_projects_total().add(
            1,
            &[KeyValue::new("result", herald_project_result_label(result))],
        );
    }

    fn herald_lounge_result_label(result: HeraldLoungeResult) -> &'static str {
        match result {
            HeraldLoungeResult::Posted => "posted",
            HeraldLoungeResult::Failed => "failed",
        }
    }

    fn herald_lounge_lines_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_herald_lounge_lines_total")
                .with_description("The herald's #lounge line for a posted project, by result")
                .build()
        })
    }

    pub fn record_herald_lounge(result: HeraldLoungeResult) {
        herald_lounge_lines_total().add(
            1,
            &[KeyValue::new("result", herald_lounge_result_label(result))],
        );
    }

    fn jobs_fetch_result_label(result: JobsFetchResult) -> &'static str {
        match result {
            JobsFetchResult::Fetched => "fetched",
            JobsFetchResult::Failed => "failed",
            JobsFetchResult::ItemSkipped => "item_skipped",
        }
    }

    fn jobs_fetches_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_jobs_fetches_total")
                .with_description("Job feed source fetches by source and result")
                .build()
        })
    }

    pub fn record_jobs_fetch(
        source: late_core::models::job_posting::JobSource,
        result: JobsFetchResult,
    ) {
        jobs_fetches_total().add(
            1,
            &[
                KeyValue::new("source", source.as_str()),
                KeyValue::new("result", jobs_fetch_result_label(result)),
            ],
        );
    }

    fn jobs_read_result_label(result: JobsReadResult) -> &'static str {
        match result {
            JobsReadResult::Queued => "queued",
            JobsReadResult::Active => "active",
            JobsReadResult::Dropped => "dropped",
            JobsReadResult::Dead => "dead",
            JobsReadResult::Failed => "failed",
        }
    }

    fn jobs_reads_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_jobs_reads_total")
                .with_description("Job postings read by the model, by how the row settled")
                .build()
        })
    }

    pub fn record_jobs_read(result: JobsReadResult) {
        jobs_reads_total().add(
            1,
            &[KeyValue::new("result", jobs_read_result_label(result))],
        );
    }

    fn jobs_press_result_label(result: JobsPressResult) -> &'static str {
        match result {
            JobsPressResult::Ran => "ran",
            JobsPressResult::Lost => "lost",
            JobsPressResult::Failed => "failed",
        }
    }

    fn jobs_press_runs_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_jobs_press_runs_total")
                .with_description("Nightly job press runs by result")
                .build()
        })
    }

    pub fn record_jobs_press(result: JobsPressResult) {
        jobs_press_runs_total().add(
            1,
            &[KeyValue::new("result", jobs_press_result_label(result))],
        );
    }

    fn jobs_released_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_jobs_released_total")
                .with_description("HN job postings released onto the shelf by the drip")
                .build()
        })
    }

    pub fn record_jobs_released(count: usize) {
        jobs_released_total().add(count as u64, &[]);
    }

    fn jobs_post_result_label(result: JobsPostResult) -> &'static str {
        match result {
            JobsPostResult::Posted => "posted",
            JobsPostResult::Retracted => "retracted",
            JobsPostResult::AtCap => "at_cap",
            JobsPostResult::Failed => "failed",
        }
    }

    fn jobs_posts_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_jobs_posts_total")
                .with_description("Job postings written or taken down on the shelf by result")
                .build()
        })
    }

    pub fn record_jobs_post(result: JobsPostResult) {
        jobs_posts_total().add(
            1,
            &[KeyValue::new("result", jobs_post_result_label(result))],
        );
    }

    fn gallery_hang_result_label(result: GalleryHangResult) -> &'static str {
        match result {
            GalleryHangResult::Hung => "hung",
            GalleryHangResult::DailyCap => "daily_cap",
            GalleryHangResult::Duplicate => "duplicate",
            GalleryHangResult::Failed => "failed",
        }
    }

    fn gallery_hangs_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_artboard_gallery_hangs_total")
                .with_description("Artboard gallery hang attempts by result")
                .build()
        })
    }

    pub fn record_gallery_hang(result: GalleryHangResult) {
        gallery_hangs_total().add(
            1,
            &[KeyValue::new("result", gallery_hang_result_label(result))],
        );
    }

    fn gallery_applause_result_label(result: GalleryApplauseResult) -> &'static str {
        match result {
            GalleryApplauseResult::Applauded => "applauded",
            GalleryApplauseResult::Withdrawn => "withdrawn",
            GalleryApplauseResult::OwnPiece => "own_piece",
            GalleryApplauseResult::NotFound => "not_found",
            GalleryApplauseResult::Closed => "closed",
            GalleryApplauseResult::Failed => "failed",
        }
    }

    fn gallery_take_down_result_label(result: GalleryTakeDownResult) -> &'static str {
        match result {
            GalleryTakeDownResult::TakenDown => "taken_down",
            GalleryTakeDownResult::NotFound => "not_found",
            GalleryTakeDownResult::NotYours => "not_yours",
            GalleryTakeDownResult::Closed => "closed",
            GalleryTakeDownResult::Failed => "failed",
        }
    }

    fn gallery_take_downs_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_artboard_gallery_take_downs_total")
                .with_description("Artboard gallery take-downs by the hanger, by result")
                .build()
        })
    }

    pub fn record_gallery_take_down(result: GalleryTakeDownResult) {
        gallery_take_downs_total().add(
            1,
            &[KeyValue::new(
                "result",
                gallery_take_down_result_label(result),
            )],
        );
    }

    fn gallery_splash_queue_depth() -> &'static Gauge<u64> {
        static METRIC: OnceLock<Gauge<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_gauge("late_ssh_artboard_gallery_splash_queue_depth")
                .with_description(
                    "Artboard gallery pieces still waiting for a day on the splash wall",
                )
                .build()
        })
    }

    pub fn record_gallery_splash_queue_depth(depth: i64) {
        gallery_splash_queue_depth().record(depth as u64, &[]);
    }

    fn gallery_applause_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_artboard_gallery_applause_total")
                .with_description("Artboard gallery applause toggles by result")
                .build()
        })
    }

    pub fn record_gallery_applause(result: GalleryApplauseResult) {
        gallery_applause_total().add(
            1,
            &[KeyValue::new(
                "result",
                gallery_applause_result_label(result),
            )],
        );
    }

    fn door_ingest_lines_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_door_ingest_lines_total")
                .with_description(
                    "Door host log lines handled by the ingest pipe (cursor advanced) by game",
                )
                .build()
        })
    }

    fn door_ingest_session_failures_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_door_ingest_session_failures_total")
                .with_description(
                    "Door stats-session failures (connect or mid-stream) before a retry, by game",
                )
                .build()
        })
    }

    /// `DoorKind::key` is the ingest roster's own exhaustive label map.
    pub fn record_door_ingest_line(door: DoorKind) {
        door_ingest_lines_total().add(1, &[KeyValue::new("game", door.key())]);
    }

    fn door_opening_result_label(result: DoorOpeningResult) -> &'static str {
        match result {
            DoorOpeningResult::Recorded => "recorded",
            DoorOpeningResult::Failed => "failed",
        }
    }

    fn door_openings_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_door_openings_total")
                .with_description(
                    "Doors opened from the Games hub (an Enter on a card that launches) by card, and whether the door_openings row was written",
                )
                .build()
        })
    }

    pub fn record_door_opening(card: DoorCard, result: DoorOpeningResult) {
        // `DoorCard::key` is the closed roster's own exhaustive label map.
        door_openings_total().add(
            1,
            &[
                KeyValue::new("card", card.key()),
                KeyValue::new("result", door_opening_result_label(result)),
            ],
        );
    }

    fn payout_timer_reads_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_payout_timer_reads_total")
                .with_description(
                    "Reads of an account's payout timers when the Games hub opens, by result",
                )
                .build()
        })
    }

    pub fn record_payout_timers_read(result: PayoutTimersRead) {
        let label = match result {
            PayoutTimersRead::Loaded => "loaded",
            PayoutTimersRead::Failed => "failed",
        };
        payout_timer_reads_total().add(1, &[KeyValue::new("result", label)]);
    }

    pub fn record_door_ingest_session_failure(door: DoorKind) {
        door_ingest_session_failures_total().add(1, &[KeyValue::new("game", door.key())]);
    }

    fn door_watch_outcome_label(outcome: DoorWatchOutcome) -> &'static str {
        match outcome {
            DoorWatchOutcome::Closed => "closed",
            DoorWatchOutcome::Left => "left",
            DoorWatchOutcome::Failed => "failed",
        }
    }

    fn door_watch_streams_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_door_watch_streams_total")
                .with_description(
                    "Viewer watch streams of a live door game, by game and how they ended",
                )
                .build()
        })
    }

    fn door_watch_roster_failures_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_door_watch_roster_failures_total")
                .with_description(
                    "Door live-game roster stream failures (connect or mid-stream) before a retry, by game",
                )
                .build()
        })
    }

    pub fn record_door_watch_stream(game: WatchDoor, outcome: DoorWatchOutcome) {
        door_watch_streams_total().add(
            1,
            &[
                KeyValue::new("game", game.key()),
                KeyValue::new("outcome", door_watch_outcome_label(outcome)),
            ],
        );
    }

    pub fn record_door_watch_roster_failure(game: WatchDoor) {
        door_watch_roster_failures_total().add(1, &[KeyValue::new("game", game.key())]);
    }

    fn door_watch_chat_room_failures_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_door_watch_chat_room_failures_total")
                .with_description(
                    "Failures to resolve a player's watch-chat room (the lookup or its first create), by game",
                )
                .build()
        })
    }

    pub fn record_door_watch_chat_room_failure(game: WatchDoor) {
        door_watch_chat_room_failures_total().add(1, &[KeyValue::new("game", game.key())]);
    }

    fn door_watch_username_failures_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_door_watch_username_failures_total")
                .with_description(
                    "Failures to look up the usernames behind a live-game roster block's handles, by game",
                )
                .build()
        })
    }

    pub fn record_door_watch_username_failure(game: WatchDoor) {
        door_watch_username_failures_total().add(1, &[KeyValue::new("game", game.key())]);
    }

    fn zork_launches_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_zork_launches_total")
                .with_description(
                    "Zork play sessions started, by edition and what they loaded (auto, manual, new)",
                )
                .build()
        })
    }

    pub fn record_zork_launch(edition: ZorkEdition, action: ZorkAction) {
        // `Edition::key` and `Action::mode` are the wire protocol's own
        // exhaustive label maps.
        zork_launches_total().add(
            1,
            &[
                KeyValue::new("edition", edition.key()),
                KeyValue::new("action", action.mode()),
            ],
        );
    }

    fn zork_session_end_label(end: ZorkSessionEnd) -> &'static str {
        match end {
            ZorkSessionEnd::Quit => "quit",
            ZorkSessionEnd::Returned => "returned",
            ZorkSessionEnd::SaveRejected => "save_rejected",
            ZorkSessionEnd::Busy => "busy",
            ZorkSessionEnd::Crashed => "crashed",
            ZorkSessionEnd::ConnectFailed => "connect_failed",
            ZorkSessionEnd::Idle => "idle",
        }
    }

    fn zork_session_ends_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_zork_session_ends_total")
                .with_description("Zork play sessions ended, by edition and how they ended")
                .build()
        })
    }

    pub fn record_zork_session_end(edition: ZorkEdition, end: ZorkSessionEnd) {
        zork_session_ends_total().add(
            1,
            &[
                KeyValue::new("edition", edition.key()),
                KeyValue::new("end", zork_session_end_label(end)),
            ],
        );
    }

    fn zork_switch_result_label(result: ZorkSwitchResult) -> &'static str {
        match result {
            ZorkSwitchResult::Switched => "switched",
            ZorkSwitchResult::SaveFailed => "save_failed",
            ZorkSwitchResult::TimedOut => "timed_out",
        }
    }

    fn zork_switches_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_zork_switches_total")
                .with_description(
                    "Switches away from a live Zork game (edition, manual load, new game), by result",
                )
                .build()
        })
    }

    pub fn record_zork_switch(result: ZorkSwitchResult) {
        zork_switches_total().add(
            1,
            &[KeyValue::new("result", zork_switch_result_label(result))],
        );
    }

    fn zork_catalogue_read_label(result: ZorkCatalogueRead) -> &'static str {
        match result {
            ZorkCatalogueRead::Read => "read",
            ZorkCatalogueRead::Failed => "failed",
        }
    }

    fn zork_catalogue_reads_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_zork_catalogue_reads_total")
                .with_description("Zork save-slot catalogue reads for the menus, by result")
                .build()
        })
    }

    pub fn record_zork_catalogue_read(result: ZorkCatalogueRead) {
        zork_catalogue_reads_total().add(
            1,
            &[KeyValue::new("result", zork_catalogue_read_label(result))],
        );
    }

    fn zork_suggestion_label(result: ZorkSuggestion) -> &'static str {
        match result {
            ZorkSuggestion::Typed => "typed",
            ZorkSuggestion::NotAtPrompt => "not_at_prompt",
            ZorkSuggestion::NoneWaiting => "none_waiting",
        }
    }

    fn zork_suggestions_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_zork_suggestions_total")
                .with_description("F3 presses on a player's own Zork game, by what they typed")
                .build()
        })
    }

    pub fn record_zork_suggestion(result: ZorkSuggestion) {
        zork_suggestions_total().add(1, &[KeyValue::new("result", zork_suggestion_label(result))]);
    }

    fn online_time_flush_result_label(result: OnlineTimeFlushResult) -> &'static str {
        match result {
            OnlineTimeFlushResult::Flushed => "flushed",
            OnlineTimeFlushResult::Failed => "failed",
        }
    }

    fn online_time_flushes_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_online_time_flushes_total")
                .with_description(
                    "Online-time flush passes by result; a failed pass retains its batch in memory for retry",
                )
                .build()
        })
    }

    pub fn record_online_time_flush(result: OnlineTimeFlushResult) {
        online_time_flushes_total().add(
            1,
            &[KeyValue::new(
                "result",
                online_time_flush_result_label(result),
            )],
        );
    }

    fn handoff_stage_label(stage: HandoffStage) -> &'static str {
        match stage {
            HandoffStage::Sent => "sent",
            HandoffStage::Requested => "requested",
            HandoffStage::Resumed => "resumed",
            HandoffStage::Unparsed => "unparsed",
        }
    }

    fn drain_handoffs_total() -> &'static Counter<u64> {
        static METRIC: OnceLock<Counter<u64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            meter()
                .u64_counter("late_ssh_drain_handoffs_total")
                .with_description(
                    "Drain handoffs by stage: idle CLI sessions a draining pod moved, CLI sessions a person restarted from the quit modal, and the sessions resumed from either",
                )
                .build()
        })
    }

    pub fn record_drain_handoff(stage: HandoffStage) {
        drain_handoffs_total().add(1, &[KeyValue::new("stage", handoff_stage_label(stage))]);
    }
}

#[cfg(not(feature = "otel"))]
mod inner {
    use super::{AtlasBeat, AtlasGround};
    use late_core::models::user::{AsciiPiece, AsciiSelection};

    use super::BartenderMemoryWrite;
    use super::BoothFavoriteOutcome;
    use super::DoorKind;
    use super::GalleryCardOutcome;
    use super::Headline;
    use super::PosterBeat;
    use super::PulseSampleOutcome;
    use super::RadioNudgeSpot;
    use super::ScreensaverTrigger;
    use super::ShareCardKind;
    use super::SlidingPuzzleArtLoad;
    use super::StreakDay;
    use super::VoteCallOutcome;
    use super::WhatsNextAnswer;
    use super::{
        ActivityGame, ArcadeDailyLoad, ArcadeDifficulty, ArcadeFinish, ArcadeMode,
        AwardAnnouncementOutcome, BioScreenOutcome, DailyPuzzle, DailyWinPayout, DoorCard,
        DoorOpeningResult, DoorWatchOutcome, FightBeat, FirstContactBeat, GalleryApplauseResult,
        GalleryHangResult, GalleryTakeDownResult, GateVerdict, GiftDrinkRefusal, GildRefusal,
        GildTier, HeraldBriefResult, HeraldDeliveryResult, HeraldLookResult, HeraldLoungeResult,
        HeraldPostResult, HeraldProjectResult, JobsFetchResult, JobsPostResult, JobsPressResult,
        JobsReadResult, LoungeBeat, NewsShareReward, NightcapHouseFailure, NightcapOrderResult,
        OldSignalPayout, OnlineTimeFlushResult, OutputKind, PaperOpenResult, PaperPrintResult,
        PayoutTimersRead, Place, PoolShotOutcome, PotRefusal, PotReminderOutcome, Presence,
        PresenceScope, PresenceWire, RadioStation, RealmChatRoomAttach, RealmFightResult,
        RealmNightOutcome, RealmOrderOutcome, RealmPayout, RealmSeasonOpen, RealmSnapshotRowError,
        Refresh, RefreshOutcome, RenderReason, RingBeat, RollCallResult, RoundRefusal, RunnerDoor,
        Screen, SendRefusal, SessionStartStage, SessionUser, SnapshotRowError, SongQueueReward,
        SshRejectReason, SummaryResult, TailorBeat, ThumbnailFetch, TranslationResult,
        VideoBlurbResult, VizWireBands, WatchDoor,
    };
    use super::{
        BodyFetchOutcome, BodyStatus, StreamPicture, StreamPlace, StreamSound, WatchOutcome,
        WatchSource,
    };
    use super::{BonsaiAction, BonsaiActionResult};
    use super::{CalendarAnnouncement, CalendarOp, CalendarRefusalKind, CalendarWrite};
    use super::{
        CliLatencyKind, ClientPlatform, HandoffStage, ProbeBacklog, SessionClient,
        TerminalProbeOutcome,
    };
    use super::{ComebackBeat, ComebackMoment};
    use super::{IrcHistoryOutcome, IrcHistoryRequest};
    use super::{NewcomerMinuteResult, ReferralAttachOutcome, ReferralSettlement, ReferralSource};
    use super::{NewsCardOutcome, NewsSaveOutcome, NewsThumbnailFetch, XMediaLookup};
    use super::{PetAction, PetActionResult, TreatBeat, VisitBeat};
    use super::{PollOutcome, PolledFeed};
    use super::{SparBellLabel, SparCornerLabel, SparPayoutLabel, SparStartLabel};
    use super::{Tenure, Tutorial};
    use super::{
        ZorkAction, ZorkCatalogueRead, ZorkEdition, ZorkSessionEnd, ZorkSuggestion,
        ZorkSwitchResult,
    };

    pub fn record_ssh_connection() {}
    pub fn record_ssh_connection_rejected(_reason: SshRejectReason) {}
    pub fn record_first_contact_beat(_beat: FirstContactBeat) {}
    pub fn record_deadchannel_fight(_beat: FightBeat) {}
    pub fn record_deadchannel_old_signal_payout(_payout: OldSignalPayout) {}
    pub fn record_deadchannel_tailor(_beat: TailorBeat) {}
    pub fn record_deadchannel_poster(_beat: PosterBeat) {}
    pub fn record_deadchannel_lounge(_beat: LoungeBeat) {}
    pub fn record_deadchannel_ring(_beat: RingBeat) {}
    pub fn record_atlas(_beat: AtlasBeat) {}
    pub fn record_atlas_ground(_ground: AtlasGround, _sectors: usize) {}
    pub fn record_presence(_beat: PresenceWire) {}
    pub fn record_presence_records(_scope: PresenceScope, _count: usize) {}
    pub fn record_runner_door(_door: RunnerDoor) {}
    pub fn record_first_contact_bio_screen(_outcome: BioScreenOutcome) {}
    pub fn record_first_contact_gate(_verdict: GateVerdict) {}
    pub fn record_render(_reason: RenderReason) {}
    pub fn record_render_skipped_clean() {}
    pub fn add_ssh_session(_delta: i64) {}
    pub fn record_ws_pair_success() {}
    pub fn record_ws_pair_rejected_unknown_token() {}
    pub fn record_pair_viz_frame(_bands: VizWireBands) {}
    pub fn record_cli_pair_usage(_ssh_mode: &str, _platform: &str) {}
    pub fn add_cli_pair_active(_delta: i64, _ssh_mode: &str, _platform: &str) {}
    pub fn record_render_frame_drop() {}
    pub fn record_frame_bytes(_reason: RenderReason, _bytes: usize) {}
    pub fn record_session_output_rate(_client: SessionClient, _bytes_per_second: f64) {}
    pub fn record_output_bytes(
        _screen: Screen,
        _place: Place,
        _presence: Presence,
        _kind: OutputKind,
        _bytes: usize,
    ) {
    }
    pub fn record_terminal_probe(_client: SessionClient, _outcome: TerminalProbeOutcome) {}
    pub fn record_terminal_rtt(_client: SessionClient, _backlog: ProbeBacklog, _seconds: f64) {}
    pub fn record_cli_latency(_kind: CliLatencyKind, _platform: ClientPlatform, _seconds: f64) {}
    pub fn record_render_stall_skip() {}
    pub fn record_render_stall_disconnect() {}
    pub fn record_render_input_budget_hit() {}
    pub fn record_render_pass(_reason: RenderReason, _screen: Screen, _seconds: f64) {}
    pub fn record_chat_message_sent() {}
    pub fn record_chat_message_edited() {}
    pub fn record_chat_headline(_headline: Headline) {}
    pub fn record_game_win(_game: ActivityGame) {}
    pub fn record_session_start(
        _stage: SessionStartStage,
        _user: SessionUser,
        _tenure: Tenure,
        _seconds: f64,
    ) {
    }
    pub fn record_pg_refresh(_refresh: Refresh, _outcome: RefreshOutcome, _seconds: f64) {}
    pub fn observe_chat_read_permits(
        _permits: std::sync::Arc<tokio::sync::Semaphore>,
        _total: usize,
    ) {
    }
    pub fn record_arcade_finish(
        _puzzle: DailyPuzzle,
        _mode: ArcadeMode,
        _difficulty: ArcadeDifficulty,
        _finish: ArcadeFinish,
    ) {
    }
    pub fn record_arcade_daily_load(_puzzle: DailyPuzzle, _load: ArcadeDailyLoad) {}
    pub fn record_attention(
        _screen: Screen,
        _place: Place,
        _presence: Presence,
        _tenure: Tenure,
        _seconds: f64,
    ) {
    }
    pub fn record_place_visit(_screen: Screen, _place: Place, _tenure: Tenure) {}
    pub fn record_tour_stop(_stop: Tutorial) {}
    pub fn record_tour_board_skip() {}
    pub fn record_whats_next(_answer: WhatsNextAnswer) {}
    pub fn record_session_end(_tenure: Tenure, _screen: Screen) {}
    pub fn record_screensaver(
        _trigger: ScreensaverTrigger,
        _selection: AsciiSelection,
        _piece: AsciiPiece,
    ) {
    }
    pub fn record_share_card(_kind: ShareCardKind) {}
    pub fn record_daily_streak_day(_day: StreakDay) {}
    pub fn record_rung_star() {}
    pub fn record_radio_nudge(_spot: RadioNudgeSpot) {}
    pub fn record_comeback(_moment: ComebackMoment, _beat: ComebackBeat) {}
    pub fn record_sliding_puzzle_art(_load: SlidingPuzzleArtLoad) {}
    pub fn record_daily_win_payout(_payout: DailyWinPayout) {}
    pub fn record_pool_shot(_outcome: PoolShotOutcome) {}
    pub fn record_daily_snapshot_row_rejected(_error: &SnapshotRowError) {}
    pub fn record_realm_payout(_payout: RealmPayout) {}
    pub fn record_realm_season_open(_outcome: RealmSeasonOpen) {}
    pub fn record_realm_chat_room_attach(_outcome: RealmChatRoomAttach) {}
    pub fn record_realm_chat_rooms_reaped(_deleted: u64) {}
    pub fn record_realm_night(_outcome: RealmNightOutcome) {}
    pub fn record_realm_fights(_result: RealmFightResult, _count: u32) {}
    pub fn record_realm_order(_outcome: RealmOrderOutcome) {}
    pub fn record_realm_snapshot_row_rejected(_error: &RealmSnapshotRowError) {}
    pub fn record_irc_history(_request: IrcHistoryRequest, _outcome: IrcHistoryOutcome) {}
    pub fn record_news_shared(_reward: NewsShareReward) {}
    pub fn record_news_x_media_lookup(_lookup: XMediaLookup) {}
    pub fn record_news_body_fetch(_outcome: BodyFetchOutcome) {}
    pub fn record_news_reader_opened(_status: BodyStatus) {}
    pub(crate) fn record_video_watch(_source: &WatchSource, _outcome: WatchOutcome) {}
    pub(crate) fn record_stream_sound_switch(_sound: StreamSound) {}
    pub(crate) fn record_stream_picture_switch(_place: StreamPlace, _picture: StreamPicture) {}
    pub fn record_pulse_sample(_outcome: PulseSampleOutcome) {}
    pub fn record_news_save(_outcome: NewsSaveOutcome) {}
    pub fn record_news_card(_outcome: NewsCardOutcome) {}
    pub fn record_news_thumbnail(_outcome: NewsThumbnailFetch) {}
    pub fn record_gallery_card(_outcome: GalleryCardOutcome) {}
    pub fn record_gallery_vote_call(_outcome: VoteCallOutcome) {}
    pub fn record_song_queued(_reward: SongQueueReward) {}
    pub fn record_roll_call(
        _result: RollCallResult,
        _stations: &[(RadioStation, u64)],
        _youtube: u64,
    ) {
    }
    pub fn record_booth_thumbnail(_outcome: ThumbnailFetch) {}
    pub fn record_booth_favorite(_outcome: BoothFavoriteOutcome) {}
    pub fn record_radio_meta_poll(_feed: PolledFeed, _outcome: PollOutcome) {}
    pub fn record_gild_bought(_tier: GildTier) {}
    pub fn record_gild_refused(_refusal: GildRefusal) {}
    pub(crate) fn record_chat_send_refused(_refusal: &SendRefusal) {}
    pub fn record_bonsai_action(_action: BonsaiAction, _result: BonsaiActionResult) {}
    pub fn record_pet_action(_action: PetAction, _result: PetActionResult) {}
    pub fn record_pet_day() {}
    pub fn record_pet_stage_up(_stage: late_core::models::pet::Stage) {}
    pub fn record_pet_treat(_kind: late_core::models::pet::TreatKind, _beat: TreatBeat) {}
    pub fn record_pet_visit(_beat: VisitBeat) {}
    pub fn record_pet_spar(_outcome: SparStartLabel) {}
    pub fn record_pet_spar_corner(_outcome: SparCornerLabel) {}
    pub fn record_pet_spar_payout(_outcome: SparPayoutLabel) {}
    pub fn record_pet_spar_bell(_outcome: SparBellLabel) {}
    pub fn record_round_bought(_patrons: i64, _chips: i64) {}
    pub fn record_round_refused(_refusal: RoundRefusal) {}
    pub fn record_gift_drink_bought(_chips: i64) {}
    pub fn record_ssnake_chips_withheld(_chips: i64) {}
    pub fn record_poker_loss_limit_refusal() {}
    pub fn record_gift_drink_refused(_refusal: GiftDrinkRefusal) {}
    pub fn record_nightcap_order(_result: NightcapOrderResult) {}
    pub fn record_nightcap_house_failure(_failure: NightcapHouseFailure) {}
    pub fn record_round_drink_cashed() {}
    pub fn record_bartender_memory(_write: BartenderMemoryWrite) {}
    pub fn record_pot_tickets_bought(_tickets: i64, _chips: i64) {}
    pub fn record_pot_buy_refused(_refusal: PotRefusal) {}
    pub fn record_pot_drawn(_payout: i64, _tickets: i64) {}
    pub fn record_pot_reminder(_outcome: PotReminderOutcome) {}
    pub fn record_field_open(_result: crate::app::field::svc::OpenResult) {}
    pub fn record_field_cells_opened(_cells: u32) {}
    pub fn record_field_board_cleared(_game: late_core::models::field::FieldGame) {}
    pub fn record_field_board_raised(_game: late_core::models::field::FieldGame) {}
    pub fn record_field_vote(_result: crate::app::field::svc::VoteResult) {}
    pub fn record_field_opening(_outcome: crate::app::field::svc::OpeningOutcome) {}
    pub fn record_field_rewards_paid(_hands: u32) {}
    pub fn record_field_mark(_result: crate::app::field::svc::MarkResult) {}
    pub fn record_calendar_write(_write: CalendarWrite) {}
    pub fn record_calendar_refusal(_kind: CalendarRefusalKind) {}
    pub fn record_calendar_failure(_op: CalendarOp) {}
    pub fn record_calendar_announcement(_announcement: CalendarAnnouncement) {}
    pub fn record_referral_attach(_source: ReferralSource, _outcome: ReferralAttachOutcome) {}
    pub fn record_referral_settlement(_settlement: ReferralSettlement) {}
    pub fn record_newcomer_minute(_result: NewcomerMinuteResult) {}
    pub fn record_award_announcement(_outcome: AwardAnnouncementOutcome) {}
    pub fn record_chat_translation(_result: TranslationResult) {}
    pub fn record_video_blurb(_result: VideoBlurbResult) {}
    pub fn record_chat_summary(_result: SummaryResult) {}
    pub fn record_paper_print(_result: PaperPrintResult) {}
    pub fn record_paper_open(_result: PaperOpenResult) {}
    pub fn record_herald_post(
        _slot: late_core::models::herald::HeraldSlot,
        _result: HeraldPostResult,
    ) {
    }
    pub fn record_herald_delivery(
        _network: late_core::models::herald::HeraldNetwork,
        _result: HeraldDeliveryResult,
    ) {
    }
    pub fn record_herald_look(_result: HeraldLookResult) {}
    pub fn record_herald_brief(_result: HeraldBriefResult) {}
    pub fn record_herald_project(_result: HeraldProjectResult) {}
    pub fn record_herald_lounge(_result: HeraldLoungeResult) {}
    pub fn record_jobs_fetch(
        _source: late_core::models::job_posting::JobSource,
        _result: JobsFetchResult,
    ) {
    }
    pub fn record_jobs_read(_result: JobsReadResult) {}
    pub fn record_jobs_press(_result: JobsPressResult) {}
    pub fn record_jobs_released(_count: usize) {}
    pub fn record_jobs_post(_result: JobsPostResult) {}
    pub fn record_gallery_hang(_result: GalleryHangResult) {}
    pub fn record_gallery_applause(_result: GalleryApplauseResult) {}
    pub fn record_gallery_take_down(_result: GalleryTakeDownResult) {}
    pub fn record_gallery_splash_queue_depth(_depth: i64) {}
    pub fn record_door_ingest_line(_door: DoorKind) {}
    pub fn record_door_opening(_card: DoorCard, _result: DoorOpeningResult) {}
    pub fn record_payout_timers_read(_result: PayoutTimersRead) {}
    pub fn record_door_ingest_session_failure(_door: DoorKind) {}
    pub fn record_door_watch_stream(_game: WatchDoor, _outcome: DoorWatchOutcome) {}
    pub fn record_door_watch_roster_failure(_game: WatchDoor) {}
    pub fn record_door_watch_chat_room_failure(_game: WatchDoor) {}
    pub fn record_door_watch_username_failure(_game: WatchDoor) {}
    pub fn record_zork_launch(_edition: ZorkEdition, _action: ZorkAction) {}
    pub fn record_zork_session_end(_edition: ZorkEdition, _end: ZorkSessionEnd) {}
    pub fn record_zork_switch(_result: ZorkSwitchResult) {}
    pub fn record_zork_catalogue_read(_result: ZorkCatalogueRead) {}
    pub fn record_zork_suggestion(_result: ZorkSuggestion) {}
    pub fn record_online_time_flush(_result: OnlineTimeFlushResult) {}
    pub fn record_drain_handoff(_stage: HandoffStage) {}
}

pub use inner::*;
