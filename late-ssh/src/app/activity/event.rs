use std::time::Instant;

use chrono::{DateTime, NaiveDate, Utc};
use late_core::models::field::FieldGame;
use late_core::models::leaderboard::DailyPuzzle;
use uuid::Uuid;

use crate::metrics;

/// Who took a realm, and how the headline says they took it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RealmWinner {
    pub username: String,
    /// The realm's own words for how it was won ("conquered the realm"), so
    /// this domain never has to know its rules.
    pub took_it: &'static str,
}

/// What a cleared shared board was.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ClearedField {
    Minefield,
    /// What the picture turned out to be: told now, and never before.
    Mural {
        title: String,
    },
    Quilt,
}

/// A cleared shared board as #lounge is told it: the
/// numbers the headline lists, read by the open that cleared it in that
/// open's transaction (`app/field/svc.rs`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FieldClearedStory {
    /// Keys the #lounge repeat throttle.
    pub board_id: Uuid,
    pub number: i64,
    pub field: ClearedField,
    /// How long it stood, `6d 4h`.
    pub took: String,
    pub hands: u32,
    /// Cells opened or filled: all there were.
    pub cells: u32,
    /// Mines hit, or wrong cells and digits, on the way.
    pub craters: u32,
    /// The named hands with the most good moves, most first, three at
    /// most, each with its count: a minefield's flood is one open, so the
    /// first click's luck does not top the list.
    pub top: Vec<(String, u32)>,
    /// The hands paid, the opens that took, and what each got.
    pub paid: u32,
    pub reward_opens: u32,
    pub reward_chips: i64,
    /// The games the house can now vote for, and when that closes and the
    /// winner opens.
    pub next: Vec<FieldGame>,
    pub vote_closes_at: DateTime<Utc>,
}

/// A shared board opening, as #lounge is told it: the board is in play,
/// and these are the rules a newcomer needs to join it. Claimed once the
/// house hour comes (`app/field/svc.rs::claim_opening`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FieldOpenedStory {
    /// Keys the #lounge repeat throttle.
    pub board_id: Uuid,
    pub number: i64,
    pub game: FieldGame,
    /// Moves each person gets a UTC day.
    pub daily_opens: u32,
    /// The opens on a board that take a share when it falls, and the share.
    pub reward_opens: u32,
    pub reward_chips: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ActivityKind {
    UserJoined,
    GameWon {
        game: ActivityGame,
        detail: Option<String>,
        score: Option<i32>,
    },
    GameScored {
        game: ActivityGame,
        score: i32,
        level: Option<i32>,
    },
    /// A notable in-game moment that is neither a win nor a loss: started a
    /// session, descended a level, found the orb. `detail` is the full
    /// action phrase. Shown in the dashboard feed (category `Game`).
    GameEvent {
        game: ActivityGame,
        detail: String,
    },
    /// A death in a door game, told the same way as a `GameEvent` (the
    /// `detail` is the full death phrase) but its own kind, so the owner's
    /// session can read it as a loss without parsing the sentence.
    GameLost {
        game: ActivityGame,
        detail: String,
    },
    /// A player entered a game world (door games): the "come join me"
    /// invitation shown in #lounge.
    GameStarted {
        game: ActivityGame,
    },
    /// A boss or sub-boss died to this player. `boss` is the full mob name
    /// as the game renders it (e.g. "the Archdemon Mal'gareth").
    BossSlain {
        game: ActivityGame,
        boss: String,
    },
    /// A player took a seat at a multiplayer table. Fired on sitting, not on
    /// playing, so open seats become visible in #lounge.
    SatDown {
        game: ActivityGame,
    },
    /// A finished daily correspondence match. `action` carries the full
    /// match-level phrase ("won a game of Chess" / "drew with bob at Connect
    /// Four"); `game` and `match_id` exist only for #lounge repeat-throttling:
    /// keying on the match lets one player finish two same-game matches back
    /// to back (one line per match) while a re-emit of the same match dedupes.
    /// Fired only on a finish (win/loss or draw), never on posting or claiming.
    DailyResult {
        game: String,
        match_id: Uuid,
    },
    /// A bought username effect went live ("mat is glowing (24h)"). Shown in
    /// #lounge: the whole point of the purchase is being seen.
    UsernameEffectApplied {
        effect: late_core::models::username_effect::UsernameEffect,
    },
    /// A rented chat badge or flag went live ("mat rented 🐱 (24h)"). Same
    /// reasoning as the username effect: it is bought to be seen next to the
    /// name in every message.
    BadgeRented {
        emoji: String,
    },
    /// A rented title went live ("mat is now the insufferable (30d)"). The
    /// most be-seen thing the Shop sells, so it announces.
    TitleApplied {
        title: String,
    },
    /// Someone burned a six-figure sum for a permanent glyph ("mira burned
    /// 150,000 chips for the Fuse"). The badge is the receipt, so the line
    /// names the price: everyone watching is the product.
    BurnMilestone {
        name: String,
        price: i64,
    },
    /// A chat message reached the gild threshold. Names the author only: the
    /// buyers stay out of it, because the story is that a room paid for
    /// something someone said, not who has chips. `message_id` keys the
    /// #lounge repeat throttle, the way `DailyResult` keys on its match, so
    /// two of one author's messages crossing the line in the same half hour
    /// both post.
    MessageGilded {
        message_id: Uuid,
        count: i64,
        room_slug: Option<String>,
    },
    /// Someone bought the house a round. The buyer is the whole story, so the
    /// line names them and the size of their gesture, never the patrons who
    /// got a drink out of it. `round_id` keys the #lounge repeat throttle;
    /// a second round minutes later reaches almost nobody and refuses, so
    /// there is nothing to collapse.
    RoundBought {
        round_id: Uuid,
        patrons: i64,
        total_chips: i64,
    },
    /// The weekly pot drew. Names the winner and the odds they beat, because
    /// the odds are the story: a three-ticket win off three hundred reads
    /// very differently from a fifty-ticket one. `pot_id` keys the #lounge
    /// repeat throttle; there is one of these a week anyway.
    PotDrawn {
        pot_id: Uuid,
        payout: i64,
        winner_tickets: i64,
        total_tickets: i64,
    },
    /// The open pot draws soon: one reminder per pot, claimed in the table
    /// so one replica posts it. Nobody did anything, so there is no user;
    /// the ticker line reads "pot draws in 1h ...". `pot_id` keys the
    /// #lounge repeat throttle.
    PotClosing {
        pot_id: Uuid,
        size: i64,
        total_tickets: i64,
        ticket_price: i64,
        draws_in_secs: i64,
    },
    /// The house field was cleared (`app/field`): whoever opened the last
    /// cell is the line's author, with how many hands the board took and
    /// how many mines were hit on the way. Once per board, by the write
    /// that cleared it. `board_id` keys the #lounge repeat throttle.
    /// Boxed: it is the longest story, and every event is as big as the
    /// biggest.
    FieldCleared(Box<FieldClearedStory>),
    /// A house field board opened (`app/field`): the invitation to the
    /// whole house. Nobody did anything, so there is no user. Once per
    /// board, by the replica that claimed it. `board_id` keys the #lounge
    /// repeat throttle.
    FieldOpened(FieldOpenedStory),
    /// Someone this user invited became a regular, and both of them were
    /// paid for it. The event belongs to the inviter; `invitee` is the
    /// friend they brought. Once per invitee forever (the referral row is
    /// the claim), so it cannot repeat.
    ReferralRewarded {
        invitee: String,
        inviter_chips: i64,
        invitee_chips: i64,
    },
    /// A linked user published an entry on cyberspace.online from late.sh.
    /// Announces our user's own action, never cyberspace content.
    CyberspacePosted {
        title: Option<String>,
    },
    /// A streamer's go-live page reported media flowing: their "watch me"
    /// stream room is on. Fired on the pending -> live transition only,
    /// never at `/golive` command time, so no line ever points at a black
    /// screen. There is no matching "stream ended" event (noise).
    /// `watch_url` is the stream's watch page, for the #lounge headline.
    WentLive {
        title: Option<String>,
        watch_url: String,
    },
    /// A named late.sh user arrived at someone's live stream, through
    /// `/watch @user` or by opening the stream room. `streamer` is the
    /// broadcaster's username (the event itself is attributed to the
    /// viewer). Fires once per viewer per stream; the anonymous watch-page
    /// audience behind the "N watching" count has no identity and is never
    /// named.
    WatchingStream {
        streamer: String,
    },
    /// Somebody posted an event to the board ("mat posted Movie night, in
    /// 2d 3h"). Shown in #lounge: the board exists to be seen from the room.
    /// `event_id` keys the repeat throttle, so two posts in one sitting
    /// both announce while a re-emit of one collapses. The title is
    /// mention-safe (`feed_safe_title`).
    EventPosted {
        event_id: Uuid,
        title: String,
        starts_in_secs: i64,
    },
    /// A board event started: the one line per event the sweeper posts
    /// once it claimed the row. Nobody did anything, so there is no user;
    /// the ticker reads "board: Movie night is on, 6 in". `event_id` keys
    /// the repeat throttle.
    EventStarting {
        event_id: Uuid,
        title: String,
        going: i64,
    },
    BonsaiWatered,
    BonsaiLost {
        survived_days: i32,
    },
    /// The first aquarium feeding of the UTC day cleared the DB chip gate.
    AquariumFed,
    /// Fourteen straight fed days hatched a fry of `creature`, swimming
    /// from the start.
    AquariumFryHatched {
        creature: String,
    },
    /// Fourteen straight fed days hatched nothing: the owner already owns
    /// the cap of fish, in the water and parked together.
    AquariumFryNoRoom,
    /// Fourteen unfed days starved one `creature`, settled at login.
    AquariumFishLost {
        creature: String,
    },
    /// A sprout came up on the tank floor on `born`, settled at login.
    AquariumSprouted {
        born: chrono::NaiveDate,
    },
    /// A sprout left a week rooted as the plant `creature`, in the water,
    /// settled at login or on the day edge.
    AquariumSproutRooted {
        creature: String,
    },
    /// The owner cut the sprout.
    AquariumSproutCut,
    /// A sprout left a week withered: the tank had no room for another
    /// plant, so nothing grew. Settled at login or on the day edge.
    AquariumSproutWithered,
    /// The first pet of the UTC day cleared the DB chip gate.
    PetPetted,
    /// The house opened the next world and it stands frozen while people
    /// arrive. The invitation, and the only one with a deadline on it:
    /// `opens_in` is the muster as Realm writes it for a sentence ("a day"),
    /// so the headline cannot drift from the rule.
    RealmSeasonOpened {
        game_id: Uuid,
        season: i32,
        opens_in: String,
    },
    /// The world ended: taken by `winner`, or dissolved when nobody held
    /// it. `pot` is what the conquest paid in all, 0 when it paid nothing.
    RealmSeasonEnded {
        game_id: Uuid,
        season: i32,
        winner: Option<RealmWinner>,
        pot: i64,
        players: u8,
    },
    /// A realm's day turned over and everyone in it has points again. The
    /// one activity line that belongs to a game rather than a person: it is
    /// an open call, and naming a player would be naming the wrong thing.
    RealmCalls {
        game_id: Uuid,
        /// The realm day that just opened — keys the repeat gate, so a
        /// rollover announced twice is announced once.
        day: i32,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActivityGame {
    Asterion,
    Blackjack,
    Brogue,
    Chess,
    ChessPuzzle,
    Darkroom,
    Dcss,
    GreenDragon,
    LeWord,
    Minesweeper,
    Mud,
    Nethack,
    Netwalk,
    Nonogram,
    Poker,
    Realm,
    RubiksCube,
    SlidingPuzzle,
    Sshattrick,
    Ssnake,
    Solitaire,
    Sudoku,
    TicTacToe,
    Lateris,
    TwentyFortyEight,
    Tron,
    Snake,
    Traffic,
    WordWheel,
    Quartets,
}

/// Which shelf a game sits on, for splitting its wins on the dashboard.
/// Lateania is its own family because its `GameWon` is a mob kill, not a
/// finish: summed with the rest it would drown every other game.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GameFamily {
    /// The Arcade's daily puzzles (daily and personal boards).
    ArcadeDaily,
    /// The Arcade's score runs.
    ArcadeScore,
    /// Door games whose win is an ending (NetHack, DCSS, Brogue, Green
    /// Dragon, A Dark Room).
    Door,
    /// Lateania: one "win" per mob kill.
    Lateania,
    /// House tables in the Lobby.
    Table,
    /// Human-vs-human matches.
    Match,
}

impl ActivityGame {
    pub fn family(self) -> GameFamily {
        match self {
            Self::ChessPuzzle
            | Self::WordWheel
            | Self::Quartets
            | Self::LeWord
            | Self::Minesweeper
            | Self::Netwalk
            | Self::Nonogram
            | Self::RubiksCube
            | Self::SlidingPuzzle
            | Self::Solitaire
            | Self::Sudoku => GameFamily::ArcadeDaily,
            Self::Lateris | Self::TwentyFortyEight | Self::Snake | Self::Traffic => {
                GameFamily::ArcadeScore
            }
            Self::Nethack | Self::Dcss | Self::Brogue | Self::GreenDragon | Self::Darkroom => {
                GameFamily::Door
            }
            Self::Mud => GameFamily::Lateania,
            Self::Blackjack | Self::Poker | Self::Asterion | Self::Tron | Self::Ssnake => {
                GameFamily::Table
            }
            // A realm is players against each other, not a house table: the
            // Lobby is only where it is started from.
            Self::Chess | Self::TicTacToe | Self::Sshattrick | Self::Realm => GameFamily::Match,
        }
    }

    /// The Arcade daily this game is, `None` off that shelf. The inverse of
    /// `arcade::daily::activity_game`; the chip payout reads it to find the
    /// reward template of a `GameWon`.
    pub const fn daily_puzzle(self) -> Option<DailyPuzzle> {
        match self {
            Self::LeWord => Some(DailyPuzzle::LeWord),
            Self::RubiksCube => Some(DailyPuzzle::RubiksCube),
            Self::SlidingPuzzle => Some(DailyPuzzle::SlidingPuzzle),
            Self::Sudoku => Some(DailyPuzzle::Sudoku),
            Self::Nonogram => Some(DailyPuzzle::Nonogram),
            Self::Minesweeper => Some(DailyPuzzle::Minesweeper),
            Self::Solitaire => Some(DailyPuzzle::Solitaire),
            Self::Netwalk => Some(DailyPuzzle::Netwalk),
            Self::ChessPuzzle => Some(DailyPuzzle::ChessPuzzle),
            Self::WordWheel => Some(DailyPuzzle::WordWheel),
            Self::Quartets => Some(DailyPuzzle::Quartets),
            Self::Asterion
            | Self::Blackjack
            | Self::Brogue
            | Self::Chess
            | Self::Darkroom
            | Self::Dcss
            | Self::GreenDragon
            | Self::Mud
            | Self::Nethack
            | Self::Poker
            | Self::Realm
            | Self::Sshattrick
            | Self::Ssnake
            | Self::TicTacToe
            | Self::Lateris
            | Self::TwentyFortyEight
            | Self::Tron
            | Self::Snake
            | Self::Traffic => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Asterion => "asterion",
            Self::Blackjack => "blackjack",
            Self::Brogue => "brogue",
            Self::Chess => "chess",
            Self::ChessPuzzle => "chess_puzzle",
            Self::WordWheel => "word_wheel",
            Self::Quartets => "quartets",
            Self::Darkroom => "darkroom",
            Self::Dcss => "dcss",
            Self::GreenDragon => "greendragon",
            Self::LeWord => "le_word",
            Self::Minesweeper => "minesweeper",
            Self::Mud => "mud",
            Self::Nethack => "nethack",
            Self::Netwalk => "netwalk",
            Self::Nonogram => "nonogram",
            Self::Poker => "poker",
            Self::Realm => "realm",
            Self::RubiksCube => "rubiks_cube",
            Self::SlidingPuzzle => "sliding_puzzle",
            Self::Sshattrick => "sshattrick",
            Self::Ssnake => "ssnake",
            Self::Solitaire => "solitaire",
            Self::Sudoku => "sudoku",
            Self::TicTacToe => "tictactoe",
            Self::Lateris => "tetris",
            Self::TwentyFortyEight => "2048",
            Self::Tron => "tron",
            Self::Snake => "snake",
            Self::Traffic => "traffic",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Asterion => "Asterion",
            Self::Blackjack => "Blackjack",
            Self::Brogue => "Brogue",
            Self::Chess => "Chess",
            Self::ChessPuzzle => "Chess Puzzle",
            Self::WordWheel => "Word Wheel",
            Self::Quartets => "Quartets",
            Self::Darkroom => "A Dark Room",
            Self::Dcss => "DCSS",
            Self::GreenDragon => "Green Dragon",
            Self::LeWord => "Le Word",
            Self::Minesweeper => "Minesweeper",
            Self::Mud => "Lateania",
            Self::Nethack => "NetHack",
            Self::Netwalk => "Netwalk",
            Self::Nonogram => "Nonogram",
            Self::Poker => "Poker",
            Self::Realm => "Realm",
            Self::RubiksCube => "Rubik's Cube",
            Self::SlidingPuzzle => "Sliding Puzzle",
            Self::Sshattrick => "ssHattrick",
            Self::Ssnake => "Super Snake",
            Self::Solitaire => "Solitaire",
            Self::Sudoku => "Sudoku",
            Self::TicTacToe => "Tic-Tac-Toe",
            Self::Lateris => "Lateris",
            Self::TwentyFortyEight => "2048",
            Self::Tron => "Tron",
            Self::Snake => "Snake",
            Self::Traffic => "Traffic",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ActivityEvent {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub username: String,
    pub action: String,
    pub kind: ActivityKind,
    pub at: Instant,
    pub occurred_at: DateTime<Utc>,
}

impl ActivityEvent {
    pub fn occurred_on_utc_date(date: NaiveDate) -> DateTime<Utc> {
        date.and_hms_opt(12, 0, 0)
            .expect("noon is a valid time")
            .and_utc()
    }

    pub fn joined(user_id: Uuid, username: impl Into<String>) -> Self {
        Self::new(
            Some(user_id),
            username,
            ActivityKind::UserJoined,
            "joined".to_string(),
        )
    }

    pub fn game_won(
        user_id: Uuid,
        username: impl Into<String>,
        game: ActivityGame,
        detail: Option<String>,
        score: Option<i32>,
    ) -> Self {
        Self::game_won_at(user_id, username, game, detail, score, Utc::now())
    }

    pub fn game_won_at(
        user_id: Uuid,
        username: impl Into<String>,
        game: ActivityGame,
        detail: Option<String>,
        score: Option<i32>,
        occurred_at: DateTime<Utc>,
    ) -> Self {
        metrics::record_game_win(game);
        let base_action = match game {
            ActivityGame::Asterion => "escaped the Asterion maze",
            ActivityGame::Blackjack => "won Blackjack hand",
            ActivityGame::Brogue => "conquered Brogue",
            ActivityGame::Chess => "won Chess game",
            ActivityGame::ChessPuzzle => "solved Chess Puzzle",
            ActivityGame::WordWheel => "ranked on Word Wheel",
            ActivityGame::Quartets => "solved Quartets",
            ActivityGame::Darkroom => "flew out of A Dark Room",
            ActivityGame::Dcss => "escaped DCSS with the Orb of Zot",
            ActivityGame::GreenDragon => "prevailed in the Green Dragon",
            ActivityGame::LeWord => "solved Le Word",
            ActivityGame::Minesweeper => "cleared Minesweeper",
            ActivityGame::Mud => "triumphed in Lateania",
            ActivityGame::Nethack => "conquered NetHack",
            ActivityGame::Netwalk => "solved Netwalk",
            ActivityGame::Nonogram => "solved Nonogram",
            ActivityGame::Poker => "won Poker hand",
            ActivityGame::Realm => "conquered the Realm",
            ActivityGame::RubiksCube => "solved Rubik's Cube",
            ActivityGame::SlidingPuzzle => "solved Sliding Puzzle",
            ActivityGame::Sshattrick => "won ssHattrick match",
            ActivityGame::Ssnake => "won Super Snake match",
            ActivityGame::Solitaire => "won Solitaire",
            ActivityGame::Sudoku => "solved Sudoku",
            ActivityGame::TicTacToe => "won Tic-Tac-Toe",
            ActivityGame::Lateris => "won Lateris",
            ActivityGame::TwentyFortyEight => "won 2048",
            ActivityGame::Tron => "won Tron round",
            ActivityGame::Snake => "won Snake",
            ActivityGame::Traffic => "finished a Traffic track",
        };
        let action = match detail.as_deref() {
            Some(detail) if !detail.is_empty() => format!("{base_action} ({detail})"),
            _ => base_action.to_string(),
        };
        Self::new_at(
            Some(user_id),
            username,
            ActivityKind::GameWon {
                game,
                detail,
                score,
            },
            action,
            occurred_at,
        )
    }

    /// A notable in-game moment (start/descend/death). `action` is the full verb
    /// phrase shown in the feed, e.g. "descended to NetHack dungeon level 5".
    pub fn game_event(
        user_id: Uuid,
        username: impl Into<String>,
        game: ActivityGame,
        action: String,
    ) -> Self {
        Self::new(
            Some(user_id),
            username,
            ActivityKind::GameEvent {
                game,
                detail: action.clone(),
            },
            action,
        )
    }

    /// A death in a door game; `action` is the full death phrase.
    pub fn game_lost(
        user_id: Uuid,
        username: impl Into<String>,
        game: ActivityGame,
        action: String,
    ) -> Self {
        Self::new(
            Some(user_id),
            username,
            ActivityKind::GameLost {
                game,
                detail: action.clone(),
            },
            action,
        )
    }

    /// A player entered a game world. Copy lives here, not at call sites.
    pub fn game_started(user_id: Uuid, username: impl Into<String>, game: ActivityGame) -> Self {
        let action = match game {
            ActivityGame::Mud => "set out into Lateania".to_string(),
            ActivityGame::Nethack => "descended into NetHack".to_string(),
            ActivityGame::Dcss => "delved into the Dungeon Crawl".to_string(),
            ActivityGame::Brogue => "descended into Brogue".to_string(),
            ActivityGame::GreenDragon => "walked into the Green Dragon".to_string(),
            ActivityGame::Darkroom => "woke up in A Dark Room".to_string(),
            ActivityGame::Asterion
            | ActivityGame::Blackjack
            | ActivityGame::Chess
            | ActivityGame::ChessPuzzle
            | ActivityGame::WordWheel
            | ActivityGame::Quartets
            | ActivityGame::LeWord
            | ActivityGame::Minesweeper
            | ActivityGame::Netwalk
            | ActivityGame::Nonogram
            | ActivityGame::Poker
            | ActivityGame::Realm
            | ActivityGame::RubiksCube
            | ActivityGame::SlidingPuzzle
            | ActivityGame::Sshattrick
            | ActivityGame::Ssnake
            | ActivityGame::Solitaire
            | ActivityGame::Sudoku
            | ActivityGame::TicTacToe
            | ActivityGame::Lateris
            | ActivityGame::TwentyFortyEight
            | ActivityGame::Tron
            | ActivityGame::Snake
            | ActivityGame::Traffic => format!("started {}", game.label()),
        };
        Self::new(
            Some(user_id),
            username,
            ActivityKind::GameStarted { game },
            action,
        )
    }

    /// A boss or sub-boss fell. `boss` is the mob name as the game renders it.
    pub fn boss_slain(
        user_id: Uuid,
        username: impl Into<String>,
        game: ActivityGame,
        boss: impl Into<String>,
    ) -> Self {
        let boss = boss.into();
        let action = format!("slew {} in {}", boss, game.label());
        Self::new(
            Some(user_id),
            username,
            ActivityKind::BossSlain { game, boss },
            action,
        )
    }

    /// The house opened a world and it is mustering. Attributed to nobody,
    /// like the daily call: the invitation is the house's.
    pub fn realm_season_opened(game_id: Uuid, season: i32, world: &str, opens_in: &str) -> Self {
        Self::new(
            None,
            "realm",
            ActivityKind::RealmSeasonOpened {
                game_id,
                season,
                opens_in: opens_in.to_string(),
            },
            format!("rises: season {season} on {world}, the gates open in {opens_in}"),
        )
    }

    /// A world ended. Attributed to nobody: the conqueror has their own
    /// `GameWon` line, and this one is about the world.
    pub fn realm_season_ended(
        game_id: Uuid,
        season: i32,
        winner: Option<RealmWinner>,
        pot: i64,
        players: u8,
    ) -> Self {
        let action = match winner.as_ref() {
            Some(winner) => format!("has fallen: season {season} is {}'s", winner.username),
            None => format!("fell silent: season {season} ended with nobody holding it"),
        };
        Self::new(
            None,
            "realm",
            ActivityKind::RealmSeasonEnded {
                game_id,
                season,
                winner,
                pot,
                players,
            },
            action,
        )
    }

    /// A realm refilled everyone's points. Attributed to nobody: the feed
    /// line reads "realm <name> calls its players", because the summons is
    /// the game's, not any player's.
    pub fn realm_calls(game_id: Uuid, name: &str, day: i32) -> Self {
        Self::new(
            None,
            "realm",
            ActivityKind::RealmCalls { game_id, day },
            format!("{name} calls its players"),
        )
    }

    /// A player took a seat at a multiplayer table.
    pub fn sat_down(user_id: Uuid, username: impl Into<String>, game: ActivityGame) -> Self {
        let action = format!("sat down at {}", game.label());
        Self::new(
            Some(user_id),
            username,
            ActivityKind::SatDown { game },
            action,
        )
    }

    /// A bought username effect went live. The action names the style, not
    /// the color: "is glowing (24h)" reads as a story, and the name itself
    /// shows the color everywhere it renders. The tag carries the bought
    /// tier's window, so a month purchase reads "(30d)".
    pub fn username_effect_applied(
        user_id: Uuid,
        username: impl Into<String>,
        effect: late_core::models::username_effect::UsernameEffect,
        duration_secs: i64,
    ) -> Self {
        use late_core::models::rental::duration_tag;
        use late_core::models::username_effect::UsernameEffect;
        let style = match effect {
            UsernameEffect::Glow(_) => "is glowing",
            UsernameEffect::Gradient(_) => "went gradient",
            UsernameEffect::Shimmer => "is shimmering",
        };
        Self::new(
            Some(user_id),
            username,
            ActivityKind::UsernameEffectApplied { effect },
            format!("{style} ({})", duration_tag(duration_secs)),
        )
    }

    /// A rented chat badge went live. The line names the emoji, since that is
    /// exactly what everyone is about to see next to the name, and carries the
    /// rented window as a tag.
    pub fn badge_rented(
        user_id: Uuid,
        username: impl Into<String>,
        emoji: impl Into<String>,
        duration_secs: i64,
    ) -> Self {
        use late_core::models::rental::duration_tag;
        let emoji = emoji.into();
        let action = format!(
            "rented {} ({})",
            crate::app::common::emoji::badge_presentation(&emoji),
            duration_tag(duration_secs)
        );
        Self::new(
            Some(user_id),
            username,
            ActivityKind::BadgeRented { emoji },
            action,
        )
    }

    /// A rented title went live. The line reads as the title does in chat:
    /// "mira is now the insufferable (30d)".
    pub fn title_applied(
        user_id: Uuid,
        username: impl Into<String>,
        title: impl Into<String>,
        duration_secs: i64,
    ) -> Self {
        use late_core::models::rental::duration_tag;
        let title = title.into();
        let action = format!("is now {title} ({})", duration_tag(duration_secs));
        Self::new(
            Some(user_id),
            username,
            ActivityKind::TitleApplied { title },
            action,
        )
    }

    /// A burn milestone was unlocked. The emoji rides the action so the line
    /// shows exactly what is about to appear next to the name, and the price
    /// is spelled out with separators because six digits run together
    /// otherwise.
    pub fn burn_milestone(
        user_id: Uuid,
        username: impl Into<String>,
        name: impl Into<String>,
        emoji: impl Into<String>,
        price: i64,
    ) -> Self {
        let name = name.into();
        let emoji = emoji.into();
        let action = format!(
            "burned {} chips for the {name} {emoji}",
            crate::app::common::primitives::thousands(price)
        );
        Self::new(
            Some(user_id),
            username,
            ActivityKind::BurnMilestone { name, price },
            action,
        )
    }

    /// A message crossed the gild threshold. Written from the author's side
    /// ("mira got a message gilded 3 times in #lounge") because the feed line
    /// is a compliment, not a receipt: nobody who paid is named, and the room
    /// is, so people can go and read it.
    pub fn message_gilded(
        author_id: Uuid,
        author: impl Into<String>,
        message_id: Uuid,
        count: i64,
        room_slug: Option<String>,
    ) -> Self {
        let room = room_slug
            .as_deref()
            .map(|slug| format!(" in #{slug}"))
            .unwrap_or_default();
        let action = format!("got a message gilded {count} times{room}");
        Self::new(
            Some(author_id),
            author,
            ActivityKind::MessageGilded {
                message_id,
                count,
                room_slug,
            },
            action,
        )
    }

    /// Someone bought the house a round. The line quotes both numbers because
    /// each says something different: how many people it reached, and what it
    /// cost the one who bought it.
    pub fn round_bought(
        buyer_id: Uuid,
        buyer: impl Into<String>,
        round_id: Uuid,
        patrons: i64,
        total_chips: i64,
    ) -> Self {
        let action = format!(
            "bought the house a round, {patrons} drinks for {} chips",
            crate::app::common::primitives::thousands(total_chips)
        );
        Self::new(
            Some(buyer_id),
            buyer,
            ActivityKind::RoundBought {
                round_id,
                patrons,
                total_chips,
            },
            action,
        )
    }

    /// The pot drew. The line quotes what the winner actually received (the
    /// fifth that was burned is not theirs to be congratulated for) and the
    /// odds behind it.
    pub fn pot_drawn(
        winner_id: Uuid,
        winner: impl Into<String>,
        pot_id: Uuid,
        payout: i64,
        winner_tickets: i64,
        total_tickets: i64,
    ) -> Self {
        use crate::app::common::primitives::thousands;
        let action = format!(
            "won {} chips from the pot on {} of {} tickets",
            thousands(payout),
            thousands(winner_tickets),
            thousands(total_tickets)
        );
        Self::new(
            Some(winner_id),
            winner,
            ActivityKind::PotDrawn {
                pot_id,
                payout,
                winner_tickets,
                total_tickets,
            },
            action,
        )
    }

    /// An invite paid out. Told from the inviter's side, with the friend's
    /// name and what the inviter got; the welcome bonus rides the headline.
    pub fn referral_rewarded(
        inviter_id: Uuid,
        inviter: impl Into<String>,
        invitee: String,
        inviter_chips: i64,
        invitee_chips: i64,
    ) -> Self {
        let action = format!(
            "earned {} chips for inviting {invitee}, now a regular",
            crate::app::common::primitives::thousands(inviter_chips)
        );
        Self::new(
            Some(inviter_id),
            inviter,
            ActivityKind::ReferralRewarded {
                invitee,
                inviter_chips,
                invitee_chips,
            },
            action,
        )
    }

    /// The open pot is about to draw. Authored by nobody: the ticker line
    /// names the pot itself, so it reads "pot draws in 1h: ...".
    pub fn pot_closing(
        pot_id: Uuid,
        size: i64,
        total_tickets: i64,
        ticket_price: i64,
        draws_in_secs: i64,
    ) -> Self {
        use crate::app::common::primitives::thousands;
        use crate::app::pot::state::lead_time;
        let action = format!(
            "draws in {}: {} chips on {} tickets",
            lead_time(draws_in_secs),
            thousands(size),
            thousands(total_tickets)
        );
        Self::new(
            None,
            "pot",
            ActivityKind::PotClosing {
                pot_id,
                size,
                total_tickets,
                ticket_price,
                draws_in_secs,
            },
            action,
        )
    }

    /// The house field was cleared, told from the side of whoever opened
    /// the last cell.
    pub fn field_cleared(
        last_hand_id: Uuid,
        last_hand: impl Into<String>,
        story: FieldClearedStory,
    ) -> Self {
        let action = match &story.field {
            ClearedField::Minefield => format!(
                "opened the last cell of minefield board {}, cleared by {} hands",
                story.number, story.hands
            ),
            ClearedField::Mural { title } => format!(
                "filled the last cell of the mural, {} hands' work: {title}",
                story.hands
            ),
            ClearedField::Quilt => format!(
                "placed the last digit of the quilt, {} hands' work",
                story.hands
            ),
        };
        Self::new(
            Some(last_hand_id),
            last_hand,
            ActivityKind::FieldCleared(Box::new(story)),
            action,
        )
    }

    /// A house field board opened. Attributed to nobody, like a realm
    /// rising: the invitation is the house's, and the ticker line names
    /// the board itself, "minefield board 8 is open in the Arcade".
    pub fn field_opened(story: FieldOpenedStory) -> Self {
        let action = format!("board {} is open in the Arcade", story.number);
        Self::new(
            None,
            story.game.as_str(),
            ActivityKind::FieldOpened(story),
            action,
        )
    }

    /// A finished daily match with a winner. The line names only the winner and
    /// the game — "{winner} won a game of {game}" — never the loser: a friendly
    /// clubhouse feed, not a scoreboard that shames whoever lost. `match_id`
    /// keys the #lounge repeat throttle.
    pub fn daily_win(
        winner_id: Uuid,
        winner: impl Into<String>,
        game_label: &str,
        match_id: Uuid,
    ) -> Self {
        Self::new(
            Some(winner_id),
            winner,
            ActivityKind::DailyResult {
                game: game_label.to_string(),
                match_id,
            },
            format!("won a game of {game_label}"),
        )
    }

    /// A finished daily match that ended in a draw. Attributed to `player_a`
    /// (arbitrary — the line names both): "{player_a} drew with {player_b} at
    /// {game}". Unlike [`Self::daily_win`], a draw shames no one, so naming both
    /// players is fair game.
    pub fn daily_draw(
        player_a_id: Uuid,
        player_a: impl Into<String>,
        player_b: impl AsRef<str>,
        game_label: &str,
        match_id: Uuid,
    ) -> Self {
        Self::new(
            Some(player_a_id),
            player_a,
            ActivityKind::DailyResult {
                game: game_label.to_string(),
                match_id,
            },
            format!("drew with {} at {game_label}", player_b.as_ref()),
        )
    }

    /// A linked user published an entry on cyberspace.online. Names the title
    /// when the entry has one; the story is the action, not the content.
    pub fn cyberspace_posted(
        user_id: Uuid,
        username: impl Into<String>,
        title: Option<String>,
    ) -> Self {
        let action = match feed_safe_title(title.as_deref()) {
            Some(title) => format!("published \"{title}\" on cyberspace"),
            None => "published an entry on cyberspace".to_string(),
        };
        Self::new(
            Some(user_id),
            username,
            ActivityKind::CyberspacePosted { title },
            action,
        )
    }

    /// A stream went on air: "mat is live: refactoring the render loop".
    /// The line is the invitation; the room row is where the party moves.
    /// `watch_url` rides along for the headline (`lounge_headline`).
    pub fn went_live(
        user_id: Uuid,
        username: impl Into<String>,
        title: Option<String>,
        watch_url: String,
    ) -> Self {
        let action = match feed_safe_title(title.as_deref()) {
            Some(title) => format!("is live: {title}"),
            None => "is live".to_string(),
        };
        Self::new(
            Some(user_id),
            username,
            ActivityKind::WentLive { title, watch_url },
            action,
        )
    }

    /// Someone showed up to watch: "bob is watching mat's stream". The
    /// event is attributed to the viewer, and `streamer` needs no
    /// `feed_safe_title` pass: usernames cannot contain `@` (DB constraint),
    /// so the #lounge body stays mention-free.
    pub fn watching_stream(viewer_id: Uuid, viewer: impl Into<String>, streamer: String) -> Self {
        let action = format!("is watching {streamer}'s stream");
        Self::new(
            Some(viewer_id),
            viewer,
            ActivityKind::WatchingStream { streamer },
            action,
        )
    }

    /// Somebody posted to the board: "mat posted Movie night, in 2d 3h".
    /// The title goes through `feed_safe_title` so a title containing an
    /// `@name` cannot mint a notification from a system line.
    pub fn event_posted(
        user_id: Uuid,
        username: impl Into<String>,
        event_id: Uuid,
        title: String,
        starts_in_secs: i64,
    ) -> Self {
        use crate::app::pot::state::lead_time;
        let title = feed_safe_title(Some(&title)).unwrap_or_else(|| "an event".to_string());
        let action = if starts_in_secs > 0 {
            format!(
                "posted {title} to the board, in {}",
                lead_time(starts_in_secs)
            )
        } else {
            format!("posted {title} to the board, on now")
        };
        Self::new(
            Some(user_id),
            username,
            ActivityKind::EventPosted {
                event_id,
                title,
                starts_in_secs,
            },
            action,
        )
    }

    /// A board event is on. Authored by nobody: the ticker line names the
    /// board itself, so it reads "board: Movie night is on, 6 in".
    pub fn event_starting(event_id: Uuid, title: String, going: i64) -> Self {
        let title = feed_safe_title(Some(&title)).unwrap_or_else(|| "an event".to_string());
        let action = match going {
            0 => format!("{title} is on"),
            1 => format!("{title} is on, 1 in"),
            n => format!("{title} is on, {n} in"),
        };
        Self::new(
            None,
            "board",
            ActivityKind::EventStarting {
                event_id,
                title,
                going,
            },
            action,
        )
    }

    pub fn game_scored(
        user_id: Uuid,
        username: impl Into<String>,
        game: ActivityGame,
        score: i32,
        level: Option<i32>,
    ) -> Self {
        let action = match level {
            Some(level) => format!("scored {score} in {} (level {level})", game.label()),
            None => format!("scored {score} in {}", game.label()),
        };
        Self::new(
            Some(user_id),
            username,
            ActivityKind::GameScored { game, score, level },
            action,
        )
    }

    pub fn bonsai_watered(user_id: Uuid, username: impl Into<String>) -> Self {
        Self::new(
            Some(user_id),
            username,
            ActivityKind::BonsaiWatered,
            "watered their bonsai".to_string(),
        )
    }

    pub fn aquarium_fed(user_id: Uuid, username: impl Into<String>) -> Self {
        Self::new(
            Some(user_id),
            username,
            ActivityKind::AquariumFed,
            "fed their aquarium".to_string(),
        )
    }

    pub fn pet_petted(user_id: Uuid, username: impl Into<String>) -> Self {
        Self::new(
            Some(user_id),
            username,
            ActivityKind::PetPetted,
            "petted their pet".to_string(),
        )
    }

    pub fn aquarium_fry_hatched(
        user_id: Uuid,
        username: impl Into<String>,
        creature: String,
    ) -> Self {
        let text = format!("hatched a {creature} fry in their tank");
        Self::new(
            Some(user_id),
            username,
            ActivityKind::AquariumFryHatched { creature },
            text,
        )
    }

    pub fn aquarium_fry_no_room(user_id: Uuid, username: impl Into<String>) -> Self {
        Self::new(
            Some(user_id),
            username,
            ActivityKind::AquariumFryNoRoom,
            "kept a streak going with no room for a fry".to_string(),
        )
    }

    pub fn aquarium_fish_lost(
        user_id: Uuid,
        username: impl Into<String>,
        creature: String,
    ) -> Self {
        let text = format!("lost a {creature} to a hungry tank");
        Self::new(
            Some(user_id),
            username,
            ActivityKind::AquariumFishLost { creature },
            text,
        )
    }

    pub fn aquarium_sprouted(
        user_id: Uuid,
        username: impl Into<String>,
        born: chrono::NaiveDate,
    ) -> Self {
        Self::new(
            Some(user_id),
            username,
            ActivityKind::AquariumSprouted { born },
            "has a sprout in their tank".to_string(),
        )
    }

    pub fn aquarium_sprout_rooted(
        user_id: Uuid,
        username: impl Into<String>,
        creature: String,
    ) -> Self {
        Self::new(
            Some(user_id),
            username,
            ActivityKind::AquariumSproutRooted { creature },
            "let a sprout root in their tank".to_string(),
        )
    }

    pub fn aquarium_sprout_cut(user_id: Uuid, username: impl Into<String>) -> Self {
        Self::new(
            Some(user_id),
            username,
            ActivityKind::AquariumSproutCut,
            "cut a sprout in their tank".to_string(),
        )
    }

    pub fn aquarium_sprout_withered(user_id: Uuid, username: impl Into<String>) -> Self {
        Self::new(
            Some(user_id),
            username,
            ActivityKind::AquariumSproutWithered,
            "let a sprout wither in their full tank".to_string(),
        )
    }

    pub fn bonsai_lost(user_id: Uuid, username: impl Into<String>, survived_days: i32) -> Self {
        Self::new(
            Some(user_id),
            username,
            ActivityKind::BonsaiLost { survived_days },
            format!("lost their bonsai ({survived_days}d)"),
        )
    }

    fn new(
        user_id: Option<Uuid>,
        username: impl Into<String>,
        kind: ActivityKind,
        action: String,
    ) -> Self {
        Self::new_at(user_id, username, kind, action, Utc::now())
    }

    fn new_at(
        user_id: Option<Uuid>,
        username: impl Into<String>,
        kind: ActivityKind,
        action: String,
        occurred_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            user_id,
            username: username.into(),
            action,
            kind,
            at: Instant::now(),
            occurred_at,
        }
    }
}

/// Free-text titles (a `/golive` title, a cyberspace entry title) that end up
/// in an action string, made safe for the #lounge feed. Lounge lines become
/// persisted chat messages and the send path runs the mention pipeline on
/// every body (`chat/svc.rs`), so a title containing `@alice` would mint a
/// real mention notification from a system-authored line; `@` is stripped
/// here. `None` when nothing printable is left.
fn feed_safe_title(title: Option<&str>) -> Option<String> {
    let cleaned = title?.replace('@', "");
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_string())
    }
}
