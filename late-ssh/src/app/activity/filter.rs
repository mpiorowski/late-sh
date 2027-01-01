use super::event::{ActivityEvent, ActivityGame, ActivityKind, ClearedField};
use crate::app::chat::headline::Headline;
use late_core::models::field::FieldGame;

/// THE routing decision for #lounge system lines: invitations and stories in,
/// grind out. Every kind and every game is matched explicitly — when a new
/// event or game is added, the compiler drags you here to decide whether it
/// ships a story into the lounge.
pub fn lounge_includes(event: &ActivityEvent) -> bool {
    match &event.kind {
        // Presence story: someone showed up.
        ActivityKind::UserJoined => true,
        // One person's generosity, in front of the room. The whole point of
        // the mechanic is this line.
        ActivityKind::RoundBought { .. } => true,
        // Invitations: an open seat someone can still claim.
        ActivityKind::SatDown { .. } => true,
        // Door-game stories: entering a world, felling its bosses.
        ActivityKind::GameStarted { .. } | ActivityKind::BossSlain { .. } => true,
        ActivityKind::GameEvent { game, .. } | ActivityKind::GameLost { game, .. } => match game {
            // Door games: their moments are curated at the source
            // (start/descend/die/milestones), so they read as stories. DCSS,
            // NetHack, and Brogue events come from the log pipe (deaths,
            // artifact pickups), already freshness- and recency-gated at
            // ingestion.
            ActivityGame::Mud
            | ActivityGame::Nethack
            | ActivityGame::Dcss
            | ActivityGame::Brogue
            | ActivityGame::GreenDragon => true,
            // A Dark Room never posts in-game moments: the room's story is
            // its own log, and the only thing worth telling the lounge is the
            // ending, which arrives as a win.
            ActivityGame::Darkroom => false,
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
            | ActivityGame::Traffic => false,
        },
        ActivityKind::GameWon { game, .. } => match game {
            // Human-vs-human matches are rare enough to be stories.
            ActivityGame::Asterion
            | ActivityGame::Chess
            | ActivityGame::Sshattrick
            | ActivityGame::Ssnake
            | ActivityGame::TicTacToe
            | ActivityGame::Tron => true,
            // How a season ended is told in the Realm itself: its hub card,
            // the board's results card and timelapse.
            ActivityGame::Realm => false,
            // Door-game wins are milestone-gated at the source (dragon
            // kills, NetHack amulet/ascension, a DCSS Orb escape, a Brogue
            // escape/mastery, A Dark Room's one ending) — stories.
            ActivityGame::GreenDragon
            | ActivityGame::Nethack
            | ActivityGame::Dcss
            | ActivityGame::Brogue
            | ActivityGame::Darkroom => true,
            // Lateania fires a win per mob kill; boss kills arrive as
            // `BossSlain` instead.
            ActivityGame::Mud => false,
            // Per-hand gambling wins are pure noise; the sit is the story.
            ActivityGame::Blackjack | ActivityGame::Poker => false,
            // Daily-puzzle solves: `GameWon` fires only in daily mode (never
            // for personal/practice runs), so these are once-per-day-per-board
            // finishes, not high-volume grind — a small "someone beat today's
            // puzzle" story worth sharing.
            ActivityGame::ChessPuzzle
            | ActivityGame::WordWheel
            | ActivityGame::Quartets
            | ActivityGame::LeWord
            | ActivityGame::Minesweeper
            | ActivityGame::Netwalk
            | ActivityGame::Nonogram
            | ActivityGame::RubiksCube
            | ActivityGame::SlidingPuzzle
            | ActivityGame::Solitaire
            | ActivityGame::Sudoku => true,
            // Score-run games have no daily-win concept; their final scores
            // ride the hidden `GameScored` quest signal, not `GameWon`.
            ActivityGame::Lateris
            | ActivityGame::TwentyFortyEight
            | ActivityGame::Snake
            | ActivityGame::Traffic => false,
        },
        // Finished daily correspondence matches: one line per match (win/loss
        // or draw). Rare and human-vs-human, so a genuine story.
        ActivityKind::DailyResult { .. } => true,
        // A realm's day turning over: an open call to the people in it, and
        // a nudge to everyone else that a war is running. Once a day per
        // realm, and only for realms with somebody to call.
        ActivityKind::RealmCalls { .. } => true,
        // A world standing open for its first day: the one line in the feed
        // with a deadline, which is the whole reason it is posted.
        ActivityKind::RealmSeasonOpened { .. } => true,
        // A bought username effect: being seen is the whole product, so the
        // purchase is a story by design.
        ActivityKind::UsernameEffectApplied { .. } => true,
        // Same for the rest of the name-adjacent rentals: a badge and a title
        // are bought to be read next to the name in every message.
        ActivityKind::BadgeRented { .. } => true,
        ActivityKind::TitleApplied { .. } => true,
        // The dearest thing anyone buys, and it buys nothing but being seen
        // buying it. Once per rung per account forever, so it cannot repeat.
        ActivityKind::BurnMilestone { .. } => true,
        // A room paying for something someone said, three times over. Rare by
        // construction (once per message, at the threshold gild only) and the
        // line points at a room worth reading.
        ActivityKind::MessageGilded { .. } => true,
        // The pot's draw: once a week. The size itself rides the status HUD
        // all week; the only nudge before the draw is the one last call below.
        ActivityKind::PotDrawn { .. } => true,
        // The other pot line: an hour before the draw, once per pot,
        // so anyone who meant to buy in still can.
        ActivityKind::PotClosing { .. } => true,
        // A board the whole house cleared: once per board, days apart, and
        // with its opening below the only field lines the room gets. Opens
        // and craters stay on the board and its own log.
        ActivityKind::FieldCleared(_) => true,
        // A board opening: the invitation to the whole house, once per
        // board, at the house hour the day after the last one fell.
        ActivityKind::FieldOpened(_) => true,
        // A friend who stuck around: once per invitee forever, and the line
        // is the feature's whole advertisement.
        ActivityKind::ReferralRewarded { .. } => true,
        // Publishing on cyberspace: our user's own action, rare by their API
        // rate limits (15 entries/day), and the funnel that advertises the
        // integration ("wait, you can post to cyberspace from here?").
        ActivityKind::CyberspacePosted { .. } => true,
        // Going live is the archetypal invitation: the whole point of the
        // line is pulling people into the stream room.
        ActivityKind::WentLive { .. } => true,
        // The other half of the invitation: an audience gathering is the
        // signal that pulls the next person in. Once per viewer per stream,
        // and only in-app viewers exist here, so this cannot become a
        // per-heartbeat drip.
        ActivityKind::WatchingStream { .. } => true,
        // The board: a post is an invitation (capped at five a day per
        // account), and the start is the moment to walk in. Both are the
        // whole reason the board is in the house.
        ActivityKind::EventPosted { .. } => true,
        ActivityKind::EventStarting { .. } => true,
        // Quest-only grind signals, never surfaced anywhere public.
        ActivityKind::GameScored { .. } => false,
        // The bonsai is a private ritual: neither the daily watering nor the
        // death after N dry days belongs in the public feed.
        ActivityKind::BonsaiWatered => false,
        ActivityKind::BonsaiLost { .. } => false,
        // Same for the tank: the daily feed is the owner's ritual.
        ActivityKind::AquariumFed
        | ActivityKind::AquariumFryHatched { .. }
        | ActivityKind::AquariumFryNoRoom
        | ActivityKind::AquariumFishLost { .. }
        | ActivityKind::AquariumSprouted { .. }
        | ActivityKind::AquariumSproutRooted { .. }
        | ActivityKind::AquariumSproutCut
        | ActivityKind::AquariumSproutWithered => false,
        // And for the pet: a click is the owner's gesture, not news.
        ActivityKind::PetPetted => false,
    }
}

/// The few events that are a story worth a real chat message, on top of the
/// one-row ticker line every `lounge_includes` survivor gets. The ticker is
/// glanceable and gone; a headline is a message from `system` that sits in
/// #lounge history like anything a person said, so it is reserved for the
/// rare, public, everyone-cares moments. It is posted unmarked
/// (`Wording::Headline`, never `Wording::Activity`), which is exactly what
/// keeps it out of the ticker diversion and in the message list, history and
/// search, and the bulletin lists it when it is news that keeps
/// (`chat/headline.rs`, where every headline the house posts is one
/// variant). Every name in a headline is written as
/// an `@mention` so the people it is about get a notification: the winner is
/// exactly the one most likely to have been offline for it. The ticker line
/// keeps its bare names. Same shape as `lounge_includes`: every kind is
/// matched, so a new event has to decide here whether it headlines. The
/// body's first line says what happened on its own: it is what a glance
/// at the room or the bulletin catches.
pub fn lounge_headline(event: &ActivityEvent) -> Option<(Headline, String)> {
    use crate::app::common::primitives::thousands;
    match &event.kind {
        // Once a day, and the one person it matters most to is the one most
        // likely to have been offline for it. A ticker line is gone by the
        // time they reconnect; a headline is a row in #lounge history they
        // can still read.
        ActivityKind::PotDrawn {
            payout,
            winner_tickets,
            total_tickets,
            ..
        } => {
            let winner = &event.username;
            Some((
                Headline::PotDrawn,
                format!(
                    "\u{1F3B0} @{winner} won the pot: {} chips on {} of {} tickets.",
                    thousands(*payout),
                    thousands(*winner_tickets),
                    thousands(*total_tickets)
                ),
            ))
        }
        // Both people are named so both get a notification: the inviter for
        // the payout, the friend for the welcome bonus and the welcome.
        ActivityKind::ReferralRewarded {
            invitee,
            inviter_chips,
            invitee_chips,
        } => Some((
            Headline::ReferralRewarded,
            format!(
                "\u{1F91D} @{} earned {} chips for inviting @{invitee}, who is a regular now. @{invitee} gets a {} chip welcome bonus.",
                event.username,
                thousands(*inviter_chips),
                thousands(*invitee_chips)
            ),
        )),
        // The last call, worded like `/pot` itself so the command to buy in
        // is right there. No `@`: nobody is being told anything personally.
        ActivityKind::PotClosing {
            size,
            total_tickets,
            ticket_price,
            draws_in_secs,
            ..
        } => Some((
            Headline::PotClosing,
            format!(
                "\u{1F3B0} Pot {} on {} tickets, draws in {}. /pot buy N at {} each.",
                thousands(*size),
                thousands(*total_tickets),
                crate::app::pot::state::lead_time(*draws_in_secs),
                thousands(*ticket_price)
            ),
        )),
        // A stream on air is an invitation that outlives the ticker: who,
        // what they called it (`action` already carries the mention-safe
        // title), and where to watch, on its own row so the URL is easy to
        // pick out and copy. The streamer is the one @mention.
        ActivityKind::WentLive { watch_url, .. } => Some((
            Headline::WentLive,
            format!(
                "\u{1F4FA} @{} {}.\n{watch_url}",
                event.username, event.action
            ),
        )),
        // The start is the one board line that outlives the ticker: whoever
        // meant to come and was away reads it in #lounge history. The
        // ticker already said who posted it; the headline is about now. No
        // `@`: nobody is being told anything personally.
        ActivityKind::EventStarting { title, going, .. } => Some((
            Headline::EventStarting,
            match going {
                0 => format!("\u{1F4C5} {title} is on now. Press 7 for the board."),
                1 => format!("\u{1F4C5} {title} is on now, 1 in. Press 7 for the board."),
                n => format!("\u{1F4C5} {title} is on now, {n} in. Press 7 for the board."),
            },
        )),
        ActivityKind::GameWon { game, .. } => match game {
            // The rarest thing anyone does in the house: weeks of tries for
            // one win, and the ticker line is gone in minutes. The row names
            // the winner, so they are told, and the bulletin lists it.
            // `action` is the win as the event words it ("conquered
            // NetHack", "conquered Brogue (mastery)").
            ActivityGame::Dcss | ActivityGame::Nethack | ActivityGame::Brogue => Some((
                Headline::RoguelikeWin,
                format!("\u{1F3C6} @{} {}.", event.username, event.action),
            )),
            // Every other win is the ticker's: the other doors' endings, a
            // match, a daily puzzle, a hand.
            ActivityGame::Asterion
            | ActivityGame::Blackjack
            | ActivityGame::Chess
            | ActivityGame::ChessPuzzle
            | ActivityGame::Darkroom
            | ActivityGame::GreenDragon
            | ActivityGame::LeWord
            | ActivityGame::Minesweeper
            | ActivityGame::Mud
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
            | ActivityGame::Traffic
            | ActivityGame::WordWheel
            | ActivityGame::Quartets => None,
        },
        // A post is the ticker's: a headline for every post would be five
        // a day from one account, and the start will headline anyway.
        ActivityKind::EventPosted { .. } => None,
        // A new world is a day-long invitation, and the people it is for
        // are exactly the ones not looking at the ticker when it rises: the
        // row waits for them in #lounge. No `@`: nobody is being told
        // anything personally.
        ActivityKind::RealmSeasonOpened {
            season, opens_in, ..
        } => Some((
            Headline::RealmSeasonOpened,
            format!(
                "\u{2694}  A new realm rises: season {season}. The gates are open and the \
                 first point is spent in {opens_in}. Press 3, then Realm, to take your spot."
            ),
        )),
        // A cleared board took a week and dozens of hands, most of them
        // offline when it fell: the row is where they read how it went and
        // that they were paid. The hands with the most good moves and the
        // last one are named, so they get the notification.
        ActivityKind::FieldCleared(story) => {
            let count = |n: u32, one: &str, many: &str| match n {
                1 => format!("1 {one}"),
                n => format!("{} {many}", thousands(i64::from(n))),
            };
            let top: Vec<String> = story
                .top
                .iter()
                .map(|(name, good)| format!("@{name} {}", thousands(i64::from(*good))))
                .collect();
            let chips = thousands(story.reward_chips);
            let moves = story.reward_opens;
            let paid = match story.paid {
                0 => format!("Nobody made {moves} moves on it, so no chips this time."),
                1 => format!("1 player made {moves} or more moves and gets {chips} chips."),
                paid => {
                    format!("{paid} players made {moves} or more moves and get {chips} chips each.")
                }
            };
            let players = count(story.hands, "player", "players");
            let cells = count(story.cells, "cell", "cells");
            // The third is the word the top hands are counted in: a good
            // move is one cell on a mural or a quilt, and on a minefield an
            // open, however many cells it uncovered.
            let (how, last, unit) = match &story.field {
                ClearedField::Minefield => (
                    format!(
                        "\u{1F6A9} Minefield cleared in {}! {players} opened {cells} and hit {}.",
                        story.took,
                        count(story.craters, "mine", "mines"),
                    ),
                    "opened the last cell",
                    "opens",
                ),
                // The first line is the one a glance catches, so it is the
                // one that says what the picture was.
                ClearedField::Mural { title } => (
                    format!(
                        "\u{1F9E9} The mural is done, and it's: {title}! {players} filled \
                         {cells} in {} with {}.",
                        story.took,
                        count(story.craters, "mistake", "mistakes"),
                    ),
                    "filled the last cell",
                    "cells",
                ),
                ClearedField::Quilt => (
                    format!(
                        "\u{1F9F5} The quilt is done in {}! {players} placed {} with {}.",
                        story.took,
                        count(story.cells, "digit", "digits"),
                        count(story.craters, "mistake", "mistakes"),
                    ),
                    "placed the last digit",
                    "digits",
                ),
            };
            let most = match top.is_empty() {
                true => String::new(),
                false => format!("Most {unit}: {}. ", top.join(", ")),
            };
            let day = story.vote_closes_at.format("%A");
            let hour = story.vote_closes_at.format("%H:%M");
            let next = match story.next.as_slice() {
                // One game is no vote.
                [only] => format!(
                    "Next up is the {}, it opens {day} at {hour} UTC.",
                    only.title()
                ),
                games => {
                    let games: Vec<String> = games
                        .iter()
                        .map(|game| format!("the {}", game.title()))
                        .collect();
                    format!(
                        "What's next: {}? Press 2 for the Arcade and vote, it closes {day} at \
                         {hour} UTC.",
                        games.join(" or ")
                    )
                }
            };
            Some((
                Headline::FieldCleared,
                format!(
                    "{how}\n{most}@{} {last}.\n{paid} {next}",
                    event.username,
                ),
            ))
        }
        // A board opening is a week-long invitation, and the people it is
        // for are the ones not on the board yet: the row says it is open,
        // what it takes to join and what it pays, and where it is. No `@`:
        // nobody is being told anything personally.
        ActivityKind::FieldOpened(story) => {
            let what = match story.game {
                FieldGame::Minefield => {
                    "\u{1F6A9} A new minefield is open.\n\
                     Minesweeper on a huge board, and we all clear it together."
                }
                FieldGame::Mural => {
                    "\u{1F9E9} A new mural is open, and nobody knows what it is.\n\
                     It's a hidden picture in nonograms, and we all fill it in together."
                }
                FieldGame::Quilt => {
                    "\u{1F9F5} A new quilt is open.\n\
                     It's a pile of sudokus sewn together at the corners, and we all solve it \
                     together."
                }
            };
            Some((
                Headline::FieldOpened,
                format!(
                    "{what} You get {} moves a day. Make {} or more before it's done and you get \
                     {} chips. Press 2 for the Arcade to play.",
                    story.daily_opens,
                    story.reward_opens,
                    thousands(story.reward_chips),
                ),
            ))
        }
        // No headline: @bartender already says it out loud in the room where
        // it was bought, and everyone it reached is online by definition, so a
        // #lounge row would be the third telling of one drink.
        ActivityKind::RoundBought { .. }
        | ActivityKind::UserJoined
        | ActivityKind::GameStarted { .. }
        | ActivityKind::GameScored { .. }
        | ActivityKind::GameEvent { .. }
        | ActivityKind::GameLost { .. }
        | ActivityKind::BossSlain { .. }
        | ActivityKind::SatDown { .. }
        | ActivityKind::DailyResult { .. }
        | ActivityKind::BonsaiWatered
        | ActivityKind::BonsaiLost { .. }
        | ActivityKind::AquariumFed
        | ActivityKind::AquariumFryHatched { .. }
        | ActivityKind::AquariumFryNoRoom
        | ActivityKind::AquariumFishLost { .. }
        | ActivityKind::AquariumSprouted { .. }
        | ActivityKind::AquariumSproutRooted { .. }
        | ActivityKind::AquariumSproutCut
        | ActivityKind::AquariumSproutWithered
        | ActivityKind::PetPetted
        // The ticker line is the whole story, and a daily @mention of
        // everyone in a realm would be a chore rather than news.
        | ActivityKind::RealmCalls { .. }
        | ActivityKind::UsernameEffectApplied { .. }
        | ActivityKind::BadgeRented { .. }
        | ActivityKind::TitleApplied { .. }
        | ActivityKind::BurnMilestone { .. }
        | ActivityKind::MessageGilded { .. }
        | ActivityKind::CyberspacePosted { .. }
        | ActivityKind::WatchingStream { .. } => None,
    }
}
