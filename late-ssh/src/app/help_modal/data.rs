use crate::app::ai::ghost::GRAYBEARD_MENTION_COOLDOWN;
use crate::app::chat::news::state::CARD_FRESH_FOR;
use crate::app::common::primitives::thousands;
use crate::app::common::qr::{Barcode, HalfBlock};
use late_core::models::{
    article::{NEWS_SHARE_MAX_PAID_PER_DAY, NEWS_SHARE_REWARD_CHIPS},
    article_save::NEWS_SAVED_LIMIT,
    asterion::ASTERION_DAILY_ESCAPE_PAYOUT,
    chat_message_gild::GildTier,
    chips::{CHIP_FLOOR, Difficulty, INITIAL_CHIP_BALANCE},
    leaderboard::DailyPuzzle,
    media_queue_item::{SONG_QUEUE_MAX_PAID_PER_DAY, SONG_QUEUE_REWARD_CHIPS},
    pot::{POT_MAX_TICKETS_PER_DAY, POT_TICKET_PRICE},
};
use qrcodegen::{QrCode, QrCodeEcc};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HelpTopic {
    Pair,
    Overview,
    Architecture,
    Chat,
    Irc,
    Social,
    Profiles,
    News,
    Arcade,
    Lobby,
    Lateania,
    Minecraft,
    VintageStory,
    TerminalCopy,
    TerminalLinks,
    TerminalImages,
    TerminalSelection,
    TerminalNotifications,
    TerminalCliYoutube,
    Chips,
    Economy,
    Bonsai,
    Layouts,
    Settings,
    Voice,
    Streaming,
}

impl HelpTopic {
    pub const ALL: [HelpTopic; 26] = [
        HelpTopic::Pair,
        HelpTopic::Overview,
        HelpTopic::Chat,
        HelpTopic::Irc,
        HelpTopic::Social,
        HelpTopic::Profiles,
        HelpTopic::News,
        HelpTopic::Arcade,
        HelpTopic::Lobby,
        HelpTopic::Lateania,
        HelpTopic::Minecraft,
        HelpTopic::VintageStory,
        HelpTopic::TerminalCopy,
        HelpTopic::TerminalLinks,
        HelpTopic::TerminalImages,
        HelpTopic::TerminalSelection,
        HelpTopic::TerminalNotifications,
        HelpTopic::TerminalCliYoutube,
        HelpTopic::Chips,
        HelpTopic::Economy,
        HelpTopic::Bonsai,
        HelpTopic::Layouts,
        HelpTopic::Settings,
        HelpTopic::Voice,
        HelpTopic::Streaming,
        HelpTopic::Architecture,
    ];

    pub fn title(self) -> &'static str {
        match self {
            HelpTopic::Pair => "Pair",
            HelpTopic::Overview => "Overview",
            HelpTopic::Architecture => "Architecture",
            HelpTopic::Chat => "Chat",
            HelpTopic::Irc => "IRC",
            HelpTopic::Social => "Social",
            HelpTopic::Profiles => "People",
            HelpTopic::News => "News",
            HelpTopic::Arcade => "Arcade",
            HelpTopic::Lobby => "Lobby",
            HelpTopic::Lateania => "Lateania",
            HelpTopic::Minecraft => "Minecraft",
            HelpTopic::VintageStory => "Vintage Story",
            HelpTopic::TerminalCopy => "Copy",
            HelpTopic::TerminalLinks => "Links",
            HelpTopic::TerminalImages => "Images",
            HelpTopic::TerminalSelection => "Selection",
            HelpTopic::TerminalNotifications => "Notifications",
            HelpTopic::TerminalCliYoutube => "CLI YouTube",
            HelpTopic::Chips => "Chips",
            HelpTopic::Economy => "Economy",
            HelpTopic::Bonsai => "Bonsai",
            HelpTopic::Layouts => "Layouts",
            HelpTopic::Settings => "Settings",
            HelpTopic::Voice => "Voice",
            HelpTopic::Streaming => "Streaming",
        }
    }

    pub fn index(self) -> usize {
        match self {
            HelpTopic::Pair => 0,
            HelpTopic::Overview => 1,
            HelpTopic::Chat => 2,
            HelpTopic::Irc => 3,
            HelpTopic::Social => 4,
            HelpTopic::Profiles => 5,
            HelpTopic::News => 6,
            HelpTopic::Arcade => 7,
            HelpTopic::Lobby => 8,
            HelpTopic::Lateania => 9,
            HelpTopic::Minecraft => 10,
            HelpTopic::VintageStory => 11,
            HelpTopic::TerminalCopy => 12,
            HelpTopic::TerminalLinks => 13,
            HelpTopic::TerminalImages => 14,
            HelpTopic::TerminalSelection => 15,
            HelpTopic::TerminalNotifications => 16,
            HelpTopic::TerminalCliYoutube => 17,
            HelpTopic::Chips => 18,
            HelpTopic::Economy => 19,
            HelpTopic::Bonsai => 20,
            HelpTopic::Layouts => 21,
            HelpTopic::Settings => 22,
            HelpTopic::Voice => 23,
            HelpTopic::Streaming => 24,
            HelpTopic::Architecture => 25,
        }
    }
}

pub(crate) fn lines_for(
    topic: HelpTopic,
    keep_composer_focused: bool,
    listen_url: &str,
) -> Vec<String> {
    match topic {
        HelpTopic::Pair => pair_help_lines(listen_url),
        HelpTopic::Overview => overview_lines(),
        HelpTopic::Architecture => architecture_lines(),
        HelpTopic::Chat => chat_help_lines(keep_composer_focused),
        HelpTopic::Irc => irc_help_lines(),
        HelpTopic::Social => social_help_lines(),
        HelpTopic::Profiles => directory_help_lines(),
        HelpTopic::News => news_help_lines(),
        HelpTopic::Arcade => arcade_help_lines(),
        HelpTopic::Lobby => lobby_help_lines(),
        HelpTopic::Lateania => lateania_help_lines(),
        HelpTopic::Minecraft => minecraft_help_lines(),
        HelpTopic::VintageStory => vintagestory_help_lines(),
        HelpTopic::TerminalCopy => {
            terminal_faq_topic_lines(crate::app::help_modal::terminal_faq::TerminalHelpTopic::Copy)
        }
        HelpTopic::TerminalLinks => {
            terminal_faq_topic_lines(crate::app::help_modal::terminal_faq::TerminalHelpTopic::Links)
        }
        HelpTopic::TerminalImages => terminal_faq_topic_lines(
            crate::app::help_modal::terminal_faq::TerminalHelpTopic::Images,
        ),
        HelpTopic::TerminalSelection => terminal_faq_topic_lines(
            crate::app::help_modal::terminal_faq::TerminalHelpTopic::Selection,
        ),
        HelpTopic::TerminalNotifications => terminal_faq_topic_lines(
            crate::app::help_modal::terminal_faq::TerminalHelpTopic::Notifications,
        ),
        HelpTopic::TerminalCliYoutube => terminal_faq_topic_lines(
            crate::app::help_modal::terminal_faq::TerminalHelpTopic::CliYoutube,
        ),
        HelpTopic::Chips => chips_help_lines(),
        HelpTopic::Economy => economy_lines(),
        HelpTopic::Bonsai => bonsai_help_lines(),
        HelpTopic::Layouts => layouts_help_lines(),
        HelpTopic::Settings => settings_help_lines(),
        HelpTopic::Voice => voice_help_lines(),
        HelpTopic::Streaming => streaming_help_lines(),
    }
}

pub(crate) fn bot_app_context() -> String {
    let mut out = String::from(
        "APP CONTEXT:\n\
        CRITICAL FACTS:\n\
        - Chat username badges render in this order: bracketed last-month leaderboard awards, special role badges, bonsai stage, chat badge, chat flag, burn milestone, then the LIVE tag and the away glyph (\u{1F4A4}), which shows on its own after 30 quiet minutes across every session, or at once with /brb. A rented title prints immediately after the name, ahead of the whole stack, as \"name, the night clerk\".\n\
        - The Clubhouse (page 0, the Late Lounge tavern) is the landing screen: a walkable ASCII room where everyone online is present. Arrows/hjkl walk, i says something (it floats over your head and lands in #lounge), w waves, x dances, Enter interacts with a landmark. This is where you (@bartender) keep the bar. Out back, through the back door past the end of the counter (or n from anywhere in the Clubhouse), is Nightcap: an ai-free six-stool bar with its own chat that only the seated may speak in (1-6 sit or stand, i talks once seated), a fixed drink menu on d (house beer 100, whiskey neat 250, old fashioned 500, top shelf 1,000 chips, r buys the other stools a round; a banked round credit only covers the house beer), c to carve one line into your stool for the next sitter to find, and Esc back inside. No bot, including you, ever answers out there, and what is said at the bar stays there: it is not on Home, not in search, and not in mentions.\n\
        - @bartender pours drinks for Late Chips: mention him (or press t at the bar) to order. There is no fixed menu; he invents each drink's name and prices it 100-1000 chips, never more than the patron can spend while keeping a 100-chip floor untouched. A brand-new patron's first-ever drink is free. He pours only for the person ordering; \"@bartender buy @user a drink\" (or \"I'll get @user a beer\", \"pour @user one\", \"one for @user\", \"@user's next one is on me\") costs 200 chips and puts one drink credit on someone else's tab to redeem when they order, even if they are offline. It expires after 24 hours; a patron can hold at most three. The bar rings it up only as a plain order naming exactly one person: the words have to start the sentence, it is never a question, and never in the same message as a round. /buy round and /buy @user post those orders for a patron who does not remember the wording.\n\
        - @bartender remembers up to sixteen things about each patron from public rooms, copied so they outlast the chat log: recent exchanges (the order, his answer, and what the patron said right after), and anything the patron asked him to remember. Starting a message with \"@bartender remember\" and then the thing (\"@bartender remember I don't drink\") only writes it down: it never orders, pours or charges, and the newest eight of those stick ahead of everything else. \"@bartender forget me\", exactly that and nothing else, wipes everything he remembers about you.\n\
        - Drinking builds a buzz that levels up: 0 sober, 1 tipsy, 2 buzzed, 3 sloshed, 4 wasted. Every non-sober level prints its word beside the name. Once wasted, the bartender cuts a patron off to water or coffee instead of more drinks.\n\
        - The buzz sobers up on its own over time, no action needed, whether the patron is online or not: it decays 667 points an hour, so reaching wasted wears off in about three hours and even a maxed-out binge is fully sober again six hours later.\n\
        - A buzz also comes out in your typing, in public rooms only (never DMs or private rooms). Letters inside a word get shuffled, more of them the drunker you are, but the first and last letter of every word stay put so it always stays readable. Tipsy is the odd stumbled word; wasted is most of the sentence, plus a *hic* dropped mid-sentence in about a third of messages (and once in a while at sloshed). Handles, room slugs, links, and code in backticks are never touched. The slurring is saved with the message, so it does not clear up when you sober up later.\n\
        - There is no separate top-level Chat screen. Home/Dashboard owns the chat room rail and chat center; top-level screens are Clubhouse (0), Home (1), The Arcade (2), Games (3), Artboard (4), People (5), Leaderboards (6), and Calendars (7).\n\
        - Users constantly ask how to see their mentions. The answer: Mentions is an entry in the Home (page 1) room rail, so press 1 then @ (or pick Mentions there); or click the \"unread N\" counter in the bottom-left border of the frame, right of the key hints; or press Ctrl+/ and type mentions. The unread count lives in the bottom border, selecting Mentions marks it read, and Enter previews a mention with its surrounding messages (Enter again jumps to it).\n\
        - The house's own announcements in #lounge are headlines: the pot's draw and its last call, an invite paying out, a stream going live, a calendar event starting, a Realm world rising, a DCSS, NetHack or Brogue win, a shared board opening (the call to join it) and one done (the call to vote on the next), the week's featured project, the monthly award roll, and the Artboard wall's closing-week vote calls. Each is an ordinary message from the system user, washed green in the room. The ones that are still news a day later (the award roll, a DCSS, NetHack or Brogue win, a shared board opening or done, the week's featured project, an invite paying out, a vote call) are also listed on the bulletin for a week, under the operator's #announcements posts. The bulletin opens by itself once a day, at 18:15 UTC or the first quiet moment after it on the Clubhouse or Home, and only when it holds something the user has not read; closing it marks it read on every device, and Ctrl+O Tweaks → Daily bulletin pop turns the pop off. /bulletin opens it any time from Home (commands are off in the Clubhouse), and while something is unread Home's now tile carries a \"bulletin · N new\" row that opens it too. The pot's draw and last call, a stream going live, an event starting and a Realm world rising are not listed: they are calls to act right then. Users who say they missed the awards or an announcement: point them at /bulletin, or at Ctrl+/ then ?awards to search.\n\
        - Users miss their DMs the same way. A DM carrying unread messages is lifted out of the DM list at the bottom of the Home (page 1) room rail into an \"unread dms\" group directly under core, with its unread count beside it; once read it drops back into \"dms\" as soon as the user moves to another room. Favorited DMs stay in favorites instead, and a DM whose peer is ignored appears nowhere. Ctrl+/ also lists DMs unread-first, and /dm @user opens one.\n\
        - Game chats (a NetHack/DCSS/Brogue/Zork watch chat, a house table like poker, a Realm world, a daily match, a stream room) are ordinary chat rooms kept off the Home rail. Typing /fav in that chat puts it in the rail's favorites, where it stays (a stream's room after the stream ends too) until the user unfavorites it with f on the rail or /fav again; after that it is reachable from the game again, not the rail.\n\
        - The Games hub (page 3) is the dedicated landing for the door games Lateania, the Realm, NetHack, DCSS, Brogue, Usurper, Green Dragon, A Dark Room, dopewars, CodeKeep, BashQuest, Rebels, and Zork Trilogy; each is launched from there, not from its own top-level page. The Realm is the house's one standing world-conquest game: one season at a time, everyone in the house on the same map, the next world rising within a day of the last one falling (a #lounge headline announces the rise; how a season ended is told in the Realm itself: on its card, and with r on the board, which opens the last season with its final standings, winner and pot, where t plays the whole season as a day by day timelapse). Enter on its card opens the board to play or to watch; j on the map takes a spot while the gates are open (the roster has room and most of the world is still unclaimed). It is a campaign of orders: a few points a day, given in secret as takes or walls, all resolved at once when night falls at the house hour (the board's header counts down to it); o lists tonight's orders and the last night's dispatch, and the history view replays a night fight by fight (p). No leaving once in. Three ways to win, each after half the season played: hold the share of the world the overview names for three nights running, be the last one standing, or hold the biggest share when the season's clock runs out; the conqueror takes a chip pot shared with second and third in bigger wars. A world opened before the campaign still resolves each action the moment it is spent. Every world has its own public chat room, open to players and watchers alike: hidden by default so the board opens on the whole map, F4 on the board shows it as a right column (and hides it again; the title bar counts new messages while it is hidden), i types into it while it is shown. The hub also has info cards for our Minecraft and Vintage Story servers; see the Minecraft and Vintage Story topics. A Dark Room is the odd one out: it is an incremental, so it grows on its own while you are connected to late.sh (about three hours of village time a day, wherever you are in the app) instead of being played in one sitting. It has two endings that pay chips: flying the starship out pays 15,000 chips and the [ADE] badge, and doing it while carrying the fleet beacon taken off the immortal wanderer on the ravaged battleship pays 20,000 and the [ADB] badge. They are claimed separately, so one account can earn both. Each ending's chips land once per run and at most once every 30 days (each ending has its own 30 days, and its hub card counts them down); the badge lands once per account. The battleship itself only appears on the map once the account has finished the game at least once, so a first run never meets it.\n\
        - The three roguelikes (NetHack, DCSS, Brogue) support stepping out mid-game: pressing ` inside a running game detaches it (the game keeps running, saved-state intact) and hops along the backtick cycle to the next live dungeon or back to Home chat. Resume from the hub card (a green dot marks a game in progress, Enter resumes) or by pressing ` again from Home. A detached game idle for 20 minutes is closed with a clean save, and it also saves if the session drops. Inside DCSS this costs crawl's own ` repeat-command key.\n\
        - Anyone's running NetHack, DCSS, Brogue or Zork game can be watched, read-only: the Games hub rail lists who is playing under `live` (where they are, how long, who else watches), and sitting on a row previews their screen; Enter opens it across the page with that player's watch chat in a column on the right (F4 hides it and brings it back), ` hops away with the watch kept open (3 then shows the hub's cards; ` brings the watch back), Esc steps back. Open more and each one is kept, ` cycling through them; Esc, the game ending, or thirty minutes away drops one. A game that just started also heads Home's now tile, and every running one is a row on it (s and the row's number, or a click, opens the watch). While the player plays with that chat shut, the title bar of their own running game says how many are watching (nothing when nobody is) and counts new messages. They open their watchers' chat over the game with F4: a column on the right with the watcher count on top, and while it is open every key is the chat's (i writes, j/k pick a message, reactions and gilding as in any room); F4 or Esc hands the keys back to the game. The same F4 shows or hides the Realm board's chat. On Zork, a watcher suggests a command by starting a chat line with > (>open mailbox); the player's F3 types the newest one at an empty prompt without sending it, and Enter sends it as if they had typed it.\n\
        - Lateania rides the backtick cycle too, with a twist: pressing ` inside the world hops out like a single-press leave (the character autosaves out of the world, same as a confirmed Esc), and for the next 5 minutes Lateania stays a stop on the cycle, so ` from Home hops straight back into the same character, skipping the character-select gate. While that window is live the Games hub sidebar marks Lateania with the same green dot the roguelikes get. An explicit Esc-Esc leave drops it off the cycle immediately.\n\
        - A Dark Room and Green Dragon ride the backtick cycle too, as its last stops after Lateania and the roguelikes: pressing ` inside either hops onward with the door still loaded (the village keeps growing, the character stays listed as online), and ` from Home hops back in. While loaded they wear the same green in-progress dot on the Games hub sidebar. A loaded door left alone for 30 minutes (no key in it and its screen not open) ends its visit with the same save an explicit leave does and drops off the cycle; in Green Dragon that also drops the online flag, so an absent character becomes an ordinary sleeping PvP target. Two keys the hop never takes: a ` typed into a Green Dragon talk line stays a character, and there is no hopping out of a Green Dragon fight or mid-ascent in A Dark Room.\n\
        - NetHack and DCSS take a per-account config file (.nethackrc / init.txt): press c on their Games hub card (or their landing page) to open a paste box, paste the whole file to save it, x clears back to defaults. It is stored on the account and applied at every launch, including resumes after a hangup-save. Brogue keeps its config per-player upstream already, so it has no paste box.\n\
        - People page 5 has three sections, stepped with [ and ]: the Map (the Earth shaded by who is where, online now, this month or everyone; /map lands on it; a user with no country set is not on it, Ctrl+O sets one), Profiles (one row per user who shared a project or posted a work card; s searches names, cards and projects), and Jobs (the remote job feed; /jobs lands on it, s searches postings, / keeps the ones that carry the user's tags, n posts one). Artboard has detailed page-local editing keybinds.\n\
        - Calendars page 7 is the events board. Anyone can post an event to the board (five a day), everyone sees it, and i says I'm in or I'm out; the count of who is in shows on the event. Your own events live on the same grid, drawn green against the board's amber, and nobody else ever sees them; b hides the board to see only yours. n creates a private event (type a title like movie night tomorrow at 9pm and the time fills in; flip the where-it-goes control to put it on the board), e edits your own (including changing between private and board), c duplicates any visible event into a new personal draft, d deletes your own; moderators can delete any post. v switches Month and List, [ and ] move a month, t is today; landing on a day marks its first event, j/k move along the day's events, click or Enter opens the marked event (an empty day starts a new one), right-click offers the actions you are allowed. A post shows up as a line in #lounge; every board event on today sits in one row across the top of Home for the whole day, a timed one with its start time and dimmed once it is over, and when a timed event starts #lounge gets a headline. Your own events show on page 7 only. Times use the account timezone or UTC; start and end accept hour-only 24-hour values. Making a board event private clears its RSVPs.\n\
        - Leaderboards page 6 holds every board. The Boards section leads: Top Chips, Arcade Wins, Top Chat (public messages, messages outside the lounge, longest chat streak in days, and News posts, all monthly in UTC), and Late Time (monthly + all-time; active time only, it stops a few minutes after the last key or IRC message, so a terminal left open earns nothing). Top Chat excludes bots, system lines, bartender mentions and generated News cards from chat totals and streaks; one News item adds exactly one to news posts only. Then the Games section: Lateania Adventurers (living characters by level, class shown on the row) and Lateania PvP (rivals slain in the Wildbound Waste), then a board triple for each roguelike door in DCSS, NetHack, Brogue order: Wins (all-time), Deepest Dive, and Top Score (monthly + all-time), fed spoof-proof from the games' own log files, seconds after a game ends. The Games section closes with dopewars Top Score: each player's best final cash on the street (monthly + all-time), fed the same way from the dopewars host's run log. Then per-game daily win counts and per-game high scores, each with monthly and all-time standings. A trailing Badge Guide entry explains what every award code means, how it is earned, and whether it pays chips. Daily quests render at the top of The Arcade (page 2). The Shop opens with Ctrl+S or the /shop composer command; active games, profile/job editors, and Artboard input keep their local Ctrl+S bindings.\n",
    );
    for topic in HelpTopic::ALL {
        out.push_str(&format!("## {}\n", topic.title()));
        // Bot context is per-app, not per-user, so describe the default
        // Enter/Alt+S binding rather than any one user's
        // `keep_composer_focused` tweak state.
        for line in lines_for(topic, false, "") {
            let line = line.trim();
            if line.is_empty() || is_restricted_bot_context_line(line) {
                continue;
            }
            out.push_str("- ");
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Trimmed app context for @bartender: navigation only, not the full guide.
/// He is house furniture, not the help desk. @bot owns explaining features
/// in depth, so anything past "which screen / which key" should route there.
pub(crate) fn bartender_app_context() -> String {
    "APP CONTEXT (basic navigation):\n\
    - Screens: 0 Clubhouse (this room, the Late Lounge tavern), 1 Home (chat + music), 2 The Arcade (single-player games, daily quests at the top), 3 Games hub (Lateania, the Realm, NetHack, DCSS, Brogue, Usurper, Green Dragon, A Dark Room, dopewars, CodeKeep, BashQuest, Rebels, Zork Trilogy, Minecraft, Vintage Story), 4 Artboard (shared ASCII canvas), 5 People (three sections: the map of who is where, the people's projects and open-to-work cards, and the job feed), 6 Leaderboards (every board, monthly and all-time), 7 Calendars (the events board: anyone posts, i says I'm in; your own private events beside it).\n\
    - Tab / Shift+Tab cycles screens; number keys 0-7 jump straight to one.\n\
    - Home is tiles you arrange yourself: Ctrl+E or /edit enters arrange mode (Esc when done), where Tab and the arrows focus any tile, space opens the tile picker for it, S splits, X closes, < > change width and { } height, F flips, R resets home, t walks a tile's title through named, a bare rule and hidden, and b gives the page a border (boxed tiles). O keeps the focused tile to the room the rail is on: in any other room it goes down and the tiles beside it take its space, and O again brings it back everywhere (the rail and chat tiles always stay). Tiles: the room rail, chat (up to ten, each bound to a room; the focused one is the page's chat and the rail follows it, the others watch; Alt+arrows, Alt+J/K or a click move the focus between them, and Space or Ctrl+/ on a room another tile shows goes to that tile), your bonsai, the reef (everyone has one, a fry and a sprout to start, more fish and plants in the Shop), the pet, music, the visualizer, a clock, the now tile, an ascii piece, the pulse and more; each names its own keys on the right of its title while you arrange. Home keeps up to nine named layouts per device, saved on the SSH key: 1 is home, 2 is street (an ascii piece and the tank over two chats, news and #announcements, with the clock, pulse, friends and activity, boxed), yours to arrange or delete. Ctrl+E then a digit loads one (Alt and the digit too, in one chord, on Home), Ctrl+E L lists them (Enter loads, n saves the page as a new layout, d deletes, R resets home), and /layout, /layout <name>, /layout save <name> do the same from any composer. Nothing switches a layout for you. On Home, w opens the bonsai, p the pet's care box (growing up, toys, its spar style) and a the reef full screen; inside each, w does the day's care (water, pet, feed), with or without their tiles on the page. Click the bonsai to open its care and water it. Click a name in the friends tile to open their profile. Click the pet to pet it (the first pet of the day pays 100 chips), to hatch its egg, or to give it a treat a win earned, and it reads the rest of your session itself.\n\
    - The first card of The Arcade (2), under Shared Games, is one board everybody plays together: Enter opens it. There are three games, and the card and the page wear the name of the one that is up. Everyone gets 10 moves per UTC day. A slip costs no chips, but that person is out until 00:00 UTC. The Minefield is Minesweeper, 96 by 26 with 520 mines: an open that floods a patch counts as one, the first open of a board is safe, and a mine leaves a crater with the name of whoever hit it. The Mural is a hidden picture, 75 by 60, and nobody is told what it is until it is done. It is cut into 20 panels lettered A to T, each a nonogram: the numbers on a row or column are its runs of filled cells in order, at least one blank between them. Filling a cell that should be blank is the slip. Once a row or column of a panel has all its cells, the rest of it is blank and a fill there is refused for free. The Quilt is 23 sudokus lettered A to W, joined at the corners: a box two of them share has to fit both. 1 to 9 places a digit on the cursor, and a wrong one is the slip. A wrong digit leaves the cell open with a red cross, and the line under the board says which digits were tried there. A digit that is already in the same row, column or box, or was already tried there, is refused for free. The Mural and the Quilt never need a guess; the Minefield sometimes does. hjkl or arrows move, HJKL jumps a panel on the Mural and half a sudoku on the Quilt, Space or Enter opens or fills, f or x marks a cell (a flag or a cross, then a question mark; on the Quilt only the question mark), g jumps to the latest move, [ and ] page through past boards, ! shows the rules. Marks are free, 10 a day, 60 on the Mural, and anyone can clear one; a flagged or crossed cell will not open until it is cleared. Cells have names so chat can point at one: C7 on the Minefield (row C, column 7), F 3,7 on the Mural and the Quilt (panel or sudoku F, row 3, column 7). When a board is done, everyone with 6 or more moves on it (slips count) gets 1,000 chips, #lounge hears how it went and what the picture was, and it counts on the profile of everyone who helped. Then the house votes on the next board: open the card, j and k move, Space votes, and a vote can be changed until it closes at 20:00 UTC the next day. The winner opens right then. The game just played is not on the list, and the Mural is only there when it has a new picture. A tie goes to the game that has been away the longest. After somebody has made a move, Home's now tile shows the board each day with the moves they have left and the backtick goes there, until they have been away 3 days.\n\
    - Ctrl+O opens Settings from anywhere. Ctrl+G opens the Lobby (daily correspondence games plus the fixed house tables: Poker, Blackjack, Asterion, Tron, Super Snake). Ctrl+S opens the Shop (active games, profile/job editors, and Artboard input keep their local binding); /shop is its typed fallback.\n\
    - The now tile on Home's right column (its `── now ──` rule) is one list of what waits on you and what is happening in the house, top to bottom: the backtick stops (a daily match on your move, the shared board, while you have moves left on it today, drawn as a small picture of the board with the cells left and your moves, a house table you sit at, an unfinished Arcade daily, a door game left running, a watch kept open; each row wears ` and a click goes straight there), what waits on you (the bulletin while it holds something you have not read, a daily result, unread DMs and mentions, and one care row naming the companions still due today with their keys, tank a, tree w and pet p, each opening that companion's box), the headline (one thing that just happened, drawn with its picture while it is new, then as one row), the live things to join (streams on air, door games running, links shared to News in the last hour; never your own stream or game, which the house sees instead), the house's tables, and the counts with ^G for the Lobby. Every row from what waits on you down to the live things wears s1, s2 and on, counted from the top, and s then the number or a click opens it. Headlines take turns in the order they happened, but a track queued in the YouTube booth goes up next, ahead of whatever else is waiting: a track stays exactly five minutes, a daily move or result at least one, and with nothing waiting the last one stays up to five. On a match the headline's row opens it; on a track it tunes you in to YouTube, or opens the booth if you are already there; a result opens nothing.\n\
    - When a terminal swallows a chord, the composer has a typed fallback that does the same thing: /settings (Ctrl+O), /lobby (Ctrl+G), /edit (Ctrl+E), /layout (Ctrl+E L), /redraw (Ctrl+R), /guide (?).\n\
    - Ctrl+/ opens jump search across rooms and DMs (/picker types it); typing ?query searches messages.\n\
    - Home's room rail also holds RSS, News, Cyberspace, Voice, Mentions, and Discover. When a patron asks where their mentions are: press 1 then @ (or pick Mentions in the rail), or click the \"unread N\" counter in the bottom-left border, right of the key hints.\n\
    - A DM with unread messages jumps to an \"unread dms\" group directly under core in that rail, so nobody has to scroll to the bottom to find it; it drops back down to \"dms\" once it has been read and you move on.\n\
    - A channel with unread messages shows a bright name and a count. If nobody has written there for a week the count stays but the row goes dim: old backlog, nothing new. DMs never dim.\n\
    - In the Clubhouse: arrows/hjkl walk, i talks (it floats over your head and lands in #lounge), w waves, x dances, Enter interacts with a landmark.\n\
    - Nightcap, the ai-free bar out back: n from anywhere in the Clubhouse, or Enter at the back door past the end of the counter. Six stools, 1-6 sit or stand, only the seated may speak (i), d opens a fixed drink menu paid in chips, c carves a line into your stool, Esc comes back inside. No bartender and no bot answers out there.\n\
    - Pressing ? anywhere opens the full in-app guide, with a tab per topic; / inside it searches every tab (n/N for the next or previous match), g/G jump to the top or end, Ctrl+D/U move half a page.\n\
    - You remember a patron's recent exchanges with you in public rooms, and anything they asked you to remember by starting a message with \"@bartender remember\" (that only writes it down, never orders); \"@bartender forget me\", exactly that, wipes them all.\n\
    - For anything past basic directions (commands, game rules, settings, IRC, account stuff) don't guess: tell the patron to go ask @bot, that's what he's for.\n"
        .to_string()
}

fn is_restricted_bot_context_line(line: &str) -> bool {
    let line = line.to_lowercase();
    [
        "/audio",
        "/create-room",
        "/delete-room",
        "/fill-room",
        "/mod",
        "staff",
        "admin",
        "moderation",
        "unskippable",
    ]
    .iter()
    .any(|forbidden| line.contains(forbidden))
}

/// `pub(crate)` for the comeback moment's box (`app/comeback`), which
/// names the same one-liner the Pair topic does.
pub(crate) const SHELL_INSTALL_COMMAND: &str = "curl -fsSL https://cli.late.sh/install.sh | bash";
const WINDOWS_INSTALL_COMMAND: &str = "irm https://cli.late.sh/install.ps1 | iex";
const NIX_COMMAND: &str = "nix run github:mpiorowski/late-sh#late";
const SOURCE_URL: &str = "https://github.com/mpiorowski/late-sh";
const QR_QUIET_ZONE: i32 = 4;

fn pair_help_lines(listen_url: &str) -> Vec<String> {
    let listen_url = listen_url.trim();
    let listen_url = if listen_url.is_empty() {
        "late.sh/listen"
    } else {
        listen_url
    };
    let mut lines = vec![
        "Install `late` / Listen Anywhere".to_string(),
        "".to_string(),
        "Recommended: install the native CLI and run `late` instead of `ssh late.sh`.".to_string(),
        "That gives one process for SSH, local Icecast audio, the YouTube queue, voice rooms, and OS clipboard image reads.".to_string(),
        "".to_string(),
        "Install".to_string(),
        format!("  linux / macos / termux   {SHELL_INSTALL_COMMAND}"),
        format!("  windows powershell       {WINDOWS_INSTALL_COMMAND}"),
        format!("  nixos                    {NIX_COMMAND}"),
        format!("  source                   git clone {SOURCE_URL}"),
        "                           cargo build --release --bin late".to_string(),
        "".to_string(),
        "What `late` unlocks".to_string(),
        "  audio       radio playback and visualizer on your machine".to_string(),
        "  youtube     the shared queue plays through your mpv + yt-dlp, or an embedded webview".to_string(),
        "  clipboard   /paste-image reads your OS clipboard image into chat".to_string(),
        "  voice       talk in voice rooms with your mic (linux + windows; plain SSH only shows status)".to_string(),
        "  desktop     now playing shows in your desktop media widget (linux)".to_string(),
        "  controls    m mute, +/- volume, v+x source, v+r stations, v+v Music Booth".to_string(),
        "".to_string(),
        "Listen without the CLI".to_string(),
        "  Open the link below on any device, or scan the QR.".to_string(),
        "  It plays every radio station and the community YouTube".to_string(),
        "  queue in a plain browser tab. No pairing, no session, nothing to".to_string(),
        "  install, so it works from a phone or a locked-down laptop.".to_string(),
        "  Listening only: chat, games and the rest stay in the terminal.".to_string(),
        "".to_string(),
    ];

    lines.extend(qr_lines(listen_url));
    lines.extend([
        "".to_string(),
        listen_url.to_string(),
        "scan with your phone, open the link on any device, or press c to copy it".to_string(),
        "".to_string(),
        "Trouble?".to_string(),
        "  The terminal-specific tabs below cover copy, links, images, selection, notifications, and CLI YouTube.".to_string(),
    ]);
    lines.push("".to_string());
    lines.extend(music_pair_lines());
    lines
}

fn qr_lines(listen_url: &str) -> Vec<String> {
    if !(listen_url.starts_with("https://") || listen_url.starts_with("http://")) {
        return Vec::new();
    }
    let Ok(qr) = QrCode::encode_text(listen_url, QrCodeEcc::Low) else {
        return Vec::new();
    };
    let size = qr.size();
    let total = size + QR_QUIET_ZONE * 2;
    let module = |x: i32, y: i32| -> bool {
        let mx = x - QR_QUIET_ZONE;
        let my = y - QR_QUIET_ZONE;
        if mx < 0 || my < 0 || mx >= size || my >= size {
            return false;
        }
        qr.get_module(mx, my)
    };

    let mut out = Vec::with_capacity(((total + 1) / 2) as usize);
    let mut y = 0i32;
    while y < total {
        let mut row = String::with_capacity(total as usize);
        for x in 0..total {
            let top = module(x, y);
            let bot = module(x, y + 1);
            let bits = (top as u32) | ((bot as u32) << 1);
            row.push(HalfBlock::glyph(bits));
        }
        out.push(format!("  {row}"));
        y += 2;
    }
    out
}

fn terminal_faq_topic_lines(
    topic: crate::app::help_modal::terminal_faq::TerminalHelpTopic,
) -> Vec<String> {
    crate::app::help_modal::terminal_faq::lines_for(topic)
}

fn economy_lines() -> Vec<String> {
    crate::app::help_modal::hub_guide::bot_context_lines()
}

/// Every way Late Chips enter or leave an account, in one place. "How do I
/// earn chips" is the single most asked question, so this tab is the one
/// source of truth: the Economy tab keeps ranking and per-game rules, and the
/// payout numbers live here. Amounts pull from constants where one exists
/// (the Arcade dailies from the roster's `DailyPuzzle::tiers`, which a
/// late-core test holds to the reward templates); the rest come from the
/// seeded reward templates in `late-core/migrations`, so update both
/// together when a payout changes.
fn chips_help_lines() -> Vec<String> {
    let start = INITIAL_CHIP_BALANCE;
    let floor = CHIP_FLOOR;
    let water = crate::app::bonsai::svc::WATER_CHIP_BONUS;
    let asterion = ASTERION_DAILY_ESCAPE_PAYOUT;
    let field = crate::app::field::board::FieldRules::HOUSE;

    let mut lines = vec![
        "Late Chips".to_string(),
        "".to_string(),
        "Late Chips are the single currency: one balance per account, spent in the Shop and at the bar, and ranked monthly on the Top Chips board.".to_string(),
        format!("You start with {start} chips."),
        format!("You can never end up below {floor} chips: after a losing settlement at a betting table the floor is restored for you, so going broke is not a thing."),
        "This tab lists every way to earn chips. If something is not on this list, it does not pay chips.".to_string(),
        "".to_string(),
        "1. Arcade dailies (page 2)".to_string(),
        "  Every daily puzzle pays once per board per UTC day, for everyone who solves it.".to_string(),
    ];
    lines.extend(DailyPuzzle::ALL.iter().map(|puzzle| {
        format!(
            "  {:<16} {} chips",
            puzzle.title(),
            crate::app::help_modal::hub_guide::daily_tiers_text(*puzzle, Difficulty::chips)
        )
    }));
    lines.extend([
        "  Personal (non-daily) boards pay nothing; only the daily board pays.".to_string(),
        "  The high-score games (2048, Lateris, Snake, Traffic) pay no chips for a run on their own. They pay through Quests, and they rank you on the monthly leaderboards.".to_string(),
        "".to_string(),
        "2. Quests (top of The Arcade, page 2)".to_string(),
        "  Two daily quests and one weekly quest are drawn for you on UTC boundaries.".to_string(),
        "  Every quest currently drawn is an Arcade quest: daily slot 1 easy, daily slot 2 medium, the weekly slot hard, all from the Arcade pool (daily puzzles plus score runs).".to_string(),
        "  easy daily         150 chips".to_string(),
        "  medium daily       375 chips".to_string(),
        "  hard weekly        750 chips".to_string(),
        "  Rewards pay automatically the moment the target completes; there is nothing to claim.".to_string(),
        "  A quest reward stacks with the daily-puzzle payout above, so one solve can pay twice.".to_string(),
        "  The daily streak above the quests pays no chips: any daily board won that day keeps it, and the count is the reward.".to_string(),
        "".to_string(),
        "3. Bonsai (w)".to_string(),
        format!("  Watering pays {water} chips once per UTC day."),
        "".to_string(),
        "4. The Lobby (Ctrl+G)".to_string(),
        "  Poker and Blackjack are the only real betting in the Lobby. Super Snake nicks a few chips per crash but pays far more per food; everywhere else the winner is paid out of the house and the losers lose nothing.".to_string(),
        "".to_string(),
        "  Daily correspondence matches, paid per match won:".to_string(),
        "    Snooker          700 chips".to_string(),
        "    Chess            500 chips".to_string(),
        "    Chess960         500 chips".to_string(),
        "    Cribbage         500 chips".to_string(),
        "    Gin Rummy        500 chips".to_string(),
        "    Connect Four     400 chips".to_string(),
        "    Reversi          400 chips".to_string(),
        "    Checkers         400 chips".to_string(),
        "    Backgammon       400 chips".to_string(),
        "    Briscola         400 chips".to_string(),
        "    Eight-Ball       400 chips".to_string(),
        "    Nine-Ball        400 chips".to_string(),
        "    Battleship       300 chips".to_string(),
        "    A draw pays nobody. Only the winner is paid, and each match pays once.".to_string(),
        format!("    A win pays only if at least {} moves were played (both players' moves count),", crate::app::lobby::daily::svc::DAILY_WIN_MIN_MOVES),
        "    and at most one win per opponent per game per day the challenge was posted is paid.".to_string(),
        "    Two long games against the same person can end the same day and both pay:".to_string(),
        "    they were posted on different days.".to_string(),
        "".to_string(),
        "  House tables:".to_string(),
        format!("    Asterion         {asterion} chips for escaping the last maze, once per UTC day"),
        format!("    Super Snake      {} chips per food eaten (+{} per arena wall the food touches),", crate::app::lobby::house::ssnake::settings::SSNAKE_FOOD_CHIPS, crate::app::lobby::house::ssnake::settings::SSNAKE_EDGE_BONUS_CHIPS),
        "                     times the number of snakes moving,".to_string(),
        format!("                     with no cooldown. Clearing an arena pays {} on"
            , crate::app::lobby::house::ssnake::settings::SSNAKE_CLEAR_CHIPS),
        format!("                     the same multiplier; every crash costs {}. The arena runs forever,", crate::app::lobby::house::ssnake::settings::SSNAKE_CRASH_CHIPS),
        "                     so one player alone can farm it and a crowd earns more each.".to_string(),
        "                     The seat's take is pending while you play and lands in your balance".to_string(),
        "                     when you stand up (or when the idle kick reclaims the seat).".to_string(),
        format!("    Tron             {} chips per win, one payout per 5 minutes", crate::app::lobby::house::tron::svc::TRON_WIN_CHIPS),
        "    Poker, Blackjack these are real betting: you put chips in and can lose them.".to_string(),
        "                     Winnings come from the pot or the dealer, not from a fixed payout,".to_string(),
        format!("                     and the {floor}-chip floor is restored if you bust."),
        format!("                     Poker has a daily loss limit: once another stack could put you more than {} down", thousands(crate::app::lobby::house::poker::settings::POKER_DAILY_LOSS_LIMIT)),
        "                     on the day, you cannot sit until 00:00 UTC. Winnings are not limited.".to_string(),
        "".to_string(),
        "5. Games hub (page 3)".to_string(),
        "  Door games pay for big feats, and they are the biggest payouts in the app. Every one of them repeats:".to_string(),
        "    NetHack: claim the Amulet of Yendor           20,000 chips   per run, 30-day gap".to_string(),
        "    NetHack: ascend                               40,000 chips   per run, 30-day gap".to_string(),
        "    DCSS: pick up the Orb of Zot                  20,000 chips   per run, 30-day gap".to_string(),
        "    DCSS: escape the dungeon with the Orb         40,000 chips   per run, 30-day gap".to_string(),
        "    Brogue: escape the Dungeons of Doom           20,000 chips   per run, 30-day gap".to_string(),
        "    Brogue: the super-victory (mastery)           40,000 chips   per run, 30-day gap".to_string(),
        "    Lateania: the Archdemon Mal'gareth            10,000 chips   per character, 30-day gap".to_string(),
        "    Lateania: the King Who Was Promised Nothing   10,000 chips   per character, 30-day gap".to_string(),
        "    Lateania: Yssgar, the Sundering Deep          10,000 chips   per character, 30-day gap".to_string(),
        "    Lateania: Kaethyr Ascendant                   10,000 chips   per character, 30-day gap".to_string(),
        "    Green Dragon: slay the Green Dragon           10,000 chips   per kill, 30-day gap".to_string(),
        "    A Dark Room: fly the starship off the rock    15,000 chips   per run, 30-day gap".to_string(),
        "    A Dark Room: fly out with the fleet beacon    20,000 chips   per run, 30-day gap".to_string(),
        "  \"per run\" means one payout per finished game, so re-reading an old log pays nothing;".to_string(),
        "  the 30-day gap is per milestone per account, so a lucky month still pays once.".to_string(),
        "  A Dark Room's two endings are two milestones, so a plain escape and a beacon escape each have their own gap.".to_string(),
        "  Each game's card on the hub says when each of its milestones pays you again: \"pays now\", or how long is left.".to_string(),
        "  Lateania's gate is the character: each crown pays once per character you have, and the 30-day gap".to_string(),
        "  stops a reroll from farming the easy two.".to_string(),
        "  Each of those also grants a permanent profile badge, once per account, on the first grant;".to_string(),
        "  the full code guide is on the Leaderboards page (6).".to_string(),
        "  Lateania gold is its own in-world currency and never converts to chips.".to_string(),
        "  Usurper, dopewars, CodeKeep, BashQuest, Rebels, and Zork pay no chips yet. More door games will get payouts as they land.".to_string(),
        "".to_string(),
        "6. Gilds".to_string(),
        format!("  Press g on someone else's message in a public room and pick a tier: Bronze {}, Silver {}, Gold {}.",
            thousands(GildTier::Bronze.price()),
            thousands(GildTier::Silver.price()),
            thousands(GildTier::Gold.price())),
        "  Two thirds of what the buyer pays lands in the author's balance; the last third is destroyed.".to_string(),
        format!("  So an author receives {} / {} / {} chips per gild.",
            thousands(GildTier::Bronze.author_share()),
            thousands(GildTier::Silver.author_share()),
            thousands(GildTier::Gold.author_share())),
        "  The marker stays on the message forever. There is no un-gild, and you cannot gild yourself or a bot.".to_string(),
        "  One gild per message per buyer. Buying a higher tier later raises it at that tier's full price; it never goes down.".to_string(),
        "  A gild you receive counts toward Top Chips: a third burns on the way, so it cannot funnel chips for free. The chips you spend gilding do not count, like any other spend.".to_string(),
        "".to_string(),
        "7. Sharing news".to_string(),
        format!("  Publishing a link to News pays {NEWS_SHARE_REWARD_CHIPS} chips."),
        "  It pays the same either way: pasting a URL with i in News, or pressing s on an entry in your RSS inbox.".to_string(),
        "  A link that is already in News cannot be shared again, so a story only ever pays its first sharer.".to_string(),
        "  You are paid once per link. Deleting your own story and re-sharing it pays nothing the second time.".to_string(),
        format!("  At most {NEWS_SHARE_MAX_PAID_PER_DAY} shares a day (UTC) are paid. Shares past that still publish, for nothing."),
        "".to_string(),
        "8. Bringing music".to_string(),
        format!("  Queueing a YouTube track in the Music Booth (v then v) pays {SONG_QUEUE_REWARD_CHIPS} chips."),
        "  It pays the same either way: a URL you submit, or Enter on a track in History.".to_string(),
        "  Every track pays, repeats included: putting a song on again is worth the same as putting on one nobody has heard.".to_string(),
        format!("  At most {SONG_QUEUE_MAX_PAID_PER_DAY} tracks a day (UTC) are paid, and that is the only limit there is. Tracks past that still queue, for nothing."),
        "".to_string(),
        "9. Burn milestones".to_string(),
        format!("  Three permanent badges in the Shop's Ultimates tab: Wick {} \u{1F56F}\u{FE0F}, Fuse {} \u{1F9E8}, Furnace {} \u{1F30B}.",
            thousands(50_000),
            thousands(150_000),
            thousands(500_000)),
        "  They buy nothing but the glyph, and every chip is destroyed.".to_string(),
        "  A milestone never expires and is never equipped: it shows on top of whatever badge and flag you are renting,".to_string(),
        "  so nothing you rent can hide one. Own two and the dearer one shows.".to_string(),
        "  Each unlock posts to #lounge, naming the price.".to_string(),
        "  Like Shop spending, they do not count against Top Chips.".to_string(),
        "".to_string(),
        "10. The pot".to_string(),
        format!("  A raffle, drawn once a week, Monday 21:00 UTC. Tickets cost {} chips each.", thousands(POT_TICKET_PRICE)),
        "  /pot shows the pot, the tickets in it, what you hold and paid, how many more you can buy today, and how long is left.".to_string(),
        "  /pot buy N buys N tickets.".to_string(),
        format!("  One player may buy at most {POT_MAX_TICKETS_PER_DAY} tickets a day (UTC), so a full week is {}: the draw is about showing up, not about bank.", 7 * POT_MAX_TICKETS_PER_DAY),
        "  At the draw one ticket is pulled, weighted by how many each player holds.".to_string(),
        "  The holder takes 80% of everything the tickets paid in; the other fifth is destroyed.".to_string(),
        "  Nobody in the pot means nobody is paid: it rolls, and a fresh pot opens either way.".to_string(),
        "  The winner is announced in #lounge, so you can read it when you get back.".to_string(),
        "  The pot you win counts toward Top Chips; the tickets you buy, like any other spend, do not.".to_string(),
        "".to_string(),
        "11. Gifts".to_string(),
        "  /gift @user <n>    send chips to someone, with an optional note after the amount".to_string(),
        format!("  A gift only goes through while it leaves you at or above {floor} chips."),
        "  Gifts move chips between players; they do not create new ones.".to_string(),
        "".to_string(),
        "12. Inviting friends".to_string(),
        "  Settings (Ctrl+O) > Account > Invites shows your own command: ssh invite-<code>@late.sh".to_string(),
        "  A friend who joins with it is yours. Joined without it? Type the code there in your first week.".to_string(),
        format!(
            "  Once your friend becomes an active regular here, you get {} chips and they get a {} chip welcome bonus.",
            thousands(crate::app::referral::state::INVITER_REWARD_CHIPS),
            thousands(crate::app::referral::state::INVITEE_BONUS_CHIPS)
        ),
        "  The payout is announced in #lounge, naming you both.".to_string(),
        "  Invite rewards do not count toward Top Chips.".to_string(),
        "".to_string(),
        "13. The shared board: Minefield, Mural, Quilt (top of The Arcade, page 2)".to_string(),
        format!(
            "  When the shared board is done, everyone who made {} or more moves on it gets {} chips.",
            field.reward_opens,
            thousands(field.reward_chips)
        ),
        "  Everybody gets the same. A slip counts as a move too, and costs no chips.".to_string(),
        "".to_string(),
        "What does not pay chips".to_string(),
        "  Chatting, showcases, profiles, voice, and the Artboard pay nothing. Sharing a link to News does pay, and so does queueing music; see 7 and 8 above.".to_string(),
        "  Monthly leaderboard awards are prestige only; the door feats above are the exception,".to_string(),
        "  and those pay again every time their gate reopens.".to_string(),
        "  There is no login bonus, idle income, or daily stipend: chips come from playing, watering, quests, sharing news, bringing music, and inviting friends who stay.".to_string(),
        "".to_string(),
        "Where chips go".to_string(),
        "  The Shop (/shop) for badge, flag, title and name-effect rentals, the Bonsai Decay Shield, fish and plants for your tank, and the Aquarium Shield that minds it while you are away.".to_string(),
        "  Badges, flags, titles, and name effects are rented for 24 hours or 30 days, one live at a time per slot.".to_string(),
        "  The one title on sale is Your Own Title (1,000 / 24h, 40,000 / 30d): you write it, up to 20 characters.".to_string(),
        "  It is screened before the chips move, so a refused title costs you nothing.".to_string(),
        "  Renting the same look again adds its time to the one running; a different one replaces it and starts fresh. When a rental lapses the slot simply empties.".to_string(),
        "  @bartender drinks in the Clubhouse, and the fixed menu at Nightcap, the bar out back (n from the Clubhouse; a round there is for the stools).".to_string(),
        "  Poker and Blackjack bets.".to_string(),
        "  Gifts you send.".to_string(),
        "  Gilds you buy on other people's messages.".to_string(),
        format!("  Pot tickets (/pot buy N) at {} chips each, of which a fifth is burned at the draw.", thousands(POT_TICKET_PRICE)),
        "  Burn milestones and the two ultimate spells (1,000,000 each), the top of the Shop.".to_string(),
        "  Monthly Top Chips counts what you earned: dailies, quests, doors, the arena, prizes, the pot, gilds received. Table bets and wins, gifts, invite rewards, the starting chips, and every kind of spending stay off it.".to_string(),
    ]);
    lines
}

pub(crate) fn chat_help_lines(keep_composer_focused: bool) -> Vec<String> {
    let compose_send_lines: &[&str] = if keep_composer_focused {
        &["  Enter              send and keep open"]
    } else {
        &[
            "  Enter              send and exit",
            "  Alt+S              send and keep open",
        ]
    };
    let mut lines: Vec<String> = [
        "Commands",
        "  /binds             open this guide",
        "  /guide             open the guide (same as ?)",
        "  /settings          open your settings modal (same as Ctrl+O)",
        "  /lobby             open / close the Lobby (same as Ctrl+G)",
        "  /edit              arrange Home's tiles (same as Ctrl+E)",
        "  /layout            Home's layouts list; /layout <name or 1-9> loads one, /layout save <name> saves the page as a new one",
        "  /redraw            repaint the screen (same as Ctrl+R)",
        "  /icons             open emoji / nerd font picker",
        "  /picker            open the room picker (same as Ctrl+/)",
        "  /fav               favorite / unfavorite the room you are typing in, game and stream chats included",
        "  /petname [name]    show or set your pet's name",
        "  /pet <order>       /pet @user pats their pet, /pet visit @user sends yours, /pet spar @user starts a rug bout; cat|dog|bird, away, out, reset",
        "  /visit @user       send your hatched pet to visit another member's pet for an hour",
        "  /spar              a shot at the rug's holder for 1,000 chips (/spar @user spars anyone); the bout plays in #lounge, then your pet rests 3h",
        "  /brb [reason]      away until your next key, a reason is posted here (the screensaver covers the screen; Settings, Tweaks, Screensaver)",
        "  /coffee            post a coffee cup",
        "  /tea               post a tea cup",
        "  /shrug             post ¯\\_(ツ)_/¯",
        "  /slap @name        slap someone around a bit (add `with <thing>` to pick what)",
        "  /ultimate          open owned Ultimate Spells",
        "  /profile [@user]   open your profile, or another user's profile",
        "  /chips [@user]     the same profile, scrolled to the chip ledger",
        "  /exit              open quit confirm",
        "  /public #room      open/create opt-in public room",
        "  /join #room        same as /public",
        "  /private #room     create a private room",
        "  /roominfo          set this room's topic & rules (owner, or a mod)",
        "  /rules             show this room's rules",
        "  /topic             show this room's whole topic (the header cuts a long one)",
        "  /invite @user      add a user to the current room",
        "  /kick @user        remove a user from your private room (or a mod)",
        "  /ban @user         ban from your stream room; add 7d and a reason",
        "  /unban @user       lift a ban you set on your stream room",
        "  /leave             leave the current room",
        "  /dm @user          open a direct message",
        "  /active            list active users",
        "  /map               where people are, on a world map: the Map section of People",
        "  /gift @user <n>    send chips, with an optional note after the amount",
        "  /buy round         buy the house a round from @bartender (where he sits)",
        "  /buy @user         put one drink on someone's tab",
        "  /pot               the weekly pot; /pot buy N buys N tickets",
        "  /friends           list friends",
        "  /friend [@user]    list friends, or mark a user as a friend",
        "  /unfriend [@user]  list friends, or remove a friend mark",
        "  /members           list users in this room",
        "  /list              list public rooms",
        "  /poll              start a Home room poll with 2-4 options",
        "  /pair @user        shared live coding scratchpad (both of you must run it)",
        "  /golive [title]    stream your screen via a browser publisher page",
        "  /golive obs [..]   stream from OBS over WHIP; /golive stop ends either",
        "  /watch @user       open someone's live stream (browser via paired CLI, else QR)",
        "  /watch             stop the stream playing in your terminal (late CLI), or play this live room's; F4 and F5 do the same and more",
        "                     F4 sizes its picture (small, mid, full, off), F5 swaps its sound for the house music, and back",
        "                     setup and OBS details live in the Streaming tab",
        "  /roll [NdM ...]    roll dice (default d20), e.g. /roll 3d6 2d20",
        "  /sheet [@user]     your character sheet, or another user's (#dnd)",
        "  /paste-image       upload image from paired CLI clipboard (see Images)",
        "  /upload <url>      download and upload an image URL (see Images)",
        "  /ignore [@user]    ignore a user, or list ignored users",
        "  /unignore [@user]  unignore a user, or list ignored users",
        "  /search [query]    search messages (opens the Ctrl+/ modal in ? mode)",
        "  /history           browse this room's full history in a scrollable modal",
        "                     with unread waiting it opens on your first unread message",
        "  /summary           AI catch-up of this public room, the last day or since your last read",
        "  /summary 6h        catch up on exactly that window instead (also /summary 90m)",
        "                     (up to 2 days back; one per room every 10 minutes)",
        "  /bulletin          the house's news this week: the operator's announcements,",
        "                     then what the house announced (awards, seasons, the field);",
        "                     opens by itself once a day when something is new, 18:15 UTC",
        "                     or your next quiet moment on the Clubhouse or Home after it;",
        "                     (Ctrl+O Tweaks → Daily bulletin pop turns the pop off)",
        "                     announcements are on the web too: late.sh/bulletin",
        "  /paper             The Late Edition: yesterday in numbers, graybeard's column",
        "                     per public room that talked (5+ messages), rooms you are",
        "                     not in, what we were reading; pops",
        "                     once a day at login (not on the visit that walks the tour)",
        "                     (Ctrl+O Tweaks → Daily paper at login turns the pop off)",
        "                     on the web too: late.sh/paper (the numbers, what we were",
        "                     reading, outside; never the room columns), RSS at late.sh/paper/feed.xml",
        "  /paper 2026-09-14  an older edition, if graybeard printed one that day",
        "                     ←/→ (h/l) in the paper leaf to the previous/next edition",
        "                     j/k, ↑/↓ or wheel scroll; drag the scrollbar or click",
        "                     its track to page. Esc/q/Enter or [x] closes the paper.",
        "                     admins: /paper print, preview, reset",
        "  /herald            admins: the social accounts' switch and press. on / off flip the",
        "                     two daily posts; status; preview words|art; post words|art sends now",
        "",
        "Global chat keys",
        "  Ctrl+O             open your settings modal anywhere",
        "  Ctrl+G             open / close the Lobby (daily games + house tables)",
        "  Ctrl+E             Home's layouts: arrange mode on Home from any page (its rail, chat and panels are tiles, the Layouts guide; t walks a tile's title through named, a bare rule and hidden; Esc when done), then 1-9 loads that layout (2 is street) and L lists them",
        "  Alt+1-9            on Home, load that layout in one chord (the same as Ctrl+E then the digit; macOS terminals need Option as Meta)",
        "  Alt+arrows/J/K     on Home, focus the next or previous chat tile (macOS: Option as Meta)",
        "  Ctrl+R             redraw the screen if something outside late.sh scribbled on it",
        "  Ctrl+S / /shop     open the Shop (games keep controls; editors save/post; Artboard keeps slot 2)",
        "  /aquarium feed     feed your Aquarium (free, once a day, +100 chips); 14 days running hatch a fry, 14 days unfed starve a fish; the reef is a tile of Home",
        "  Sprout             comes up on the tank floor every 14 days, fed or not; cut it on its Shop row (Companions, -) within 7 days, or it roots as a plant; plants never die",
        "  Ctrl+/             jump to a room or DM; type ?query to search messages (/picker types it)",
        "  ?                  open this guide; Pair and terminal-specific tabs live here; / searches every tab, n/N repeat",
        "",
        "Messages",
        "  j / k              select older / newer message",
        "                     inside a message taller than the pane they scroll it by rows first",
        "  ↑ / ↓              same as j / k",
        "  Ctrl+U / Ctrl+D    half page up / down",
        "  PageUp / PageDown  half page up / down",
        "  g / G              clear selection (back to live view)",
        "  p                  open selected user's profile",
        "  f then 1-9        quick-react to selected message",
        "  f then w          wave hi (👋) on selected message",
        "  f then 0          choose any icon-picker reaction",
        "  f then f          list reaction owners",
        "  Enter              reveal ||spoilers|| in the selected message",
        "  Enter              jump to loaded original for selected reply",
        "  Enter              open selected image when present",
        "  Enter              watch selected YouTube link when present",
        "  G                  jump to a reply's original even if it has an image or video",
        "  r                  reply to selected message",
        "  e                  edit selected message",
        "  dd                 delete selected message (press d twice)",
        "  c                  copy selected message to clipboard",
        "  new messages       a rule marks where you left off, in the room and in /history",
        "  t                  translate selected message (press again to hide)",
        "  g                  gild selected message (three tiers, chips to the author)",
        "",
        "Translation",
        "  t                  translate the selected message into your language",
        "  ↳ line             the translation renders dim under the original",
        "  target language    Ctrl+O → Settings → Translation → Target language",
        "  auto mode          same menu: auto-translate new messages in the open room",
        "  share yours        same menu: translate my messages to English, so English",
        "                     readers see your messages without asking",
        "  history            older messages stay on demand; press t on any of them",
        "  shared             a translation is cached, so everyone after you reads it free",
        "",
        "Rooms",
        "  h / l  or  ← / →   previous / next room",
        "  Ctrl+H / Ctrl+L    scroll the room rail without changing room (so does the wheel)",
        "  Space              room jump hints",
        "  Enter / i          start composing",
        "  Ctrl+N / Ctrl+P    next / previous room while preserving draft",
        "",
        "Polls",
        "  /poll              create a 30-minute or 1-hour poll in the selected Home room",
        "  va / vb / vc / vd  vote while a poll is visible",
        "  v1 .. v5           tune to a pinned radio station",
        "  limit              one active poll per room",
        "  author             the strip names who started the poll, when it fits",
        "",
        "Compose",
        // `<<COMPOSE_SEND_LINES>>` marker is replaced after collection so the
        // Enter/Alt+S section can collapse to a single line when the
        // `keep_composer_focused` tweak is on. Keep this token unique.
        "<<COMPOSE_SEND_LINES>>",
        "  Alt+Enter / Ctrl+J newline",
        "  Esc                exit compose",
        "  Backspace          delete char",
        "  Ctrl+W / Ctrl+Backspace",
        "                     delete word left",
        "  Ctrl+Delete        delete word right",
        "  Ctrl+U             delete to start of line",
        "  Ctrl+R             redo (the open composer keeps it; /redraw repaints)",
        "  Ctrl+← / Ctrl+→    move cursor by word",
        "  @user              mention (Tab/Enter to confirm)",
        "  Ctrl+]             open emoji / nerd font picker",
        "  paste image bytes  upload PNG/JPEG/GIF/WebP when file storage is configured",
        "",
        "Markdown",
        "  # / ## / ###       headings",
        "  **bold**           bold",
        "  *italic*           italic",
        "  ***both***         bold + italic",
        "  ~~strike~~         strikethrough",
        "  ||spoiler||        hidden until Enter on the message",
        "  `code`             inline code",
        "  [text](url)        link",
        "  > quote            blockquote",
        "  - item             unordered list",
        "  1. item            ordered list",
        "  ```                fenced code block (close with ```)",
        "  :shortcode:        GitHub/Discord emoji names expand on screen (:tada: -> 🎉);",
        "                     unknown codes and anything inside code stay exactly as typed",
        "",
        "Icon picker",
        "  ↑/↓ or Ctrl+K/J    move selection",
        "  Ctrl+U / Ctrl+D    half page up / down",
        "  PageUp / PageDown  jump a page",
        "  type to filter     search by name",
        "  Tab / Shift+Tab    switch icon tabs",
        "  Enter              insert and close",
        "  Alt+Enter          insert and keep open",
        "  click / wheel      select / scroll",
        "  double-click       insert and keep open",
        "  Esc                close",
        "",
        "Overlay windows",
        "  Esc / q            close overlay",
        "  j / k              scroll overlay",
        "  image modal        Enter/c copy image URL; Esc/q close; see Images",
        "",
        "Synthetic entries",
        "  Home room rail also contains RSS, News, Cyberspace, Voice, Mentions, and Discover.",
        "  A DM with unread messages sits under core in an unread dms group,",
        "  and drops back to dms once you open another room.",
        "  People page 5 is the merged feed of projects and work cards.",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    let marker_idx = lines
        .iter()
        .position(|l| l == "<<COMPOSE_SEND_LINES>>")
        .expect("compose-send marker present");
    lines.splice(
        marker_idx..=marker_idx,
        compose_send_lines.iter().map(|s| s.to_string()),
    );
    lines
}

fn irc_help_lines() -> Vec<String> {
    [
        "IRC access",
        "",
        "late.sh includes an optional IRC surface for the same chat account.",
        "It is not a separate account or a separate chat system: IRC reads and writes the same rooms, DMs, usernames, and bans.",
        "",
        "How to connect",
        "  Create token      Settings > Account > IRC access token",
        "  Server password   paste that token into your IRC client's server password / PASS field",
        "  Nick              any configured nick is accepted, then locked to your late.sh username",
        "  Dev server        localhost:6667 with TLS off when running make start",
        "  Production        irc.late.sh port 6697 with TLS/SSL enabled",
        "  Verify TLS        keep certificate verification on when using irc.late.sh",
        "",
        "WeeChat quick setup",
        "  /server add late irc.late.sh/6697",
        "  /set irc.server.late.tls on",
        "  /set irc.server.late.tls_verify on",
        "  /set irc.server.late.password \"late-irc-...\"",
        "  /connect late",
        "",
        "Connection troubleshooting",
        "  IRC is raw TCP, so irc.late.sh must be DNS-only, not proxied.",
        "  If hostname connects hang, check that DNS resolves to late.sh node IPs.",
        "  Avoid pasting tokens in public logs or chat; reset the token if it leaks.",
        "",
        "Good Arch clients",
        "  WeeChat           terminal-native; pacman -S weechat",
        "  Halloy            GUI client; pacman -S halloy",
        "",
        "Useful IRC commands",
        "  /list             list public channels and private channels you can access",
        "  /join #lounge     join a channel; #lounge is joined automatically",
        "  /join ##room      open a private room you already belong to",
        "  /msg #room text   send to a late.sh room",
        "  /msg nick text    send a late.sh DM",
        "  /names #room      show online channel users",
        "  /whois nick       show basic user info",
        "  /part #room       detach the IRC view; late.sh membership stays unchanged",
        "",
        "Room mapping",
        "  #lounge, language rooms, and topic rooms with slugs are IRC channels.",
        "  Public rooms use #name; private rooms use ##name and only appear to members.",
        "  DMs stay direct messages, not channels.",
        "  Game-room chat is not exposed as IRC channels.",
        "",
        "Token behavior",
        "  New users start with no IRC token and cannot connect over IRC.",
        "  Resetting a token shows the new value once and disconnects old IRC clients.",
        "  Revoking the token disables IRC access for the account.",
        "  Deleting or linking accounts disconnects live IRC clients for the affected account.",
        "",
        "Client expectations",
        "  Most clients call the token a server password.",
        "  Nick changes from IRC are refused; change your username in late.sh settings.",
        "  Long late.sh messages may appear as multiple IRC PRIVMSG lines.",
        "  Edited messages arrive with an [edit] prefix.",
        "  Clients with draft/chathistory can fetch joined-channel and existing DM history, up to 300 messages per request.",
        "  CHATHISTORY TARGETS discovers missed DMs and history in channels joined on this connection.",
        "  Clients with batch + server-time but without draft/chathistory receive 25 recent messages on channel join.",
        "  History follows private membership and bans; replay shows the latest stored version of edited messages.",
        "  Presence is bridged: TUI and IRC users both count as online.",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn music_pair_lines() -> Vec<String> {
    MUSIC_PAIR_TEXT.lines().map(str::to_string).collect()
}

fn social_help_lines() -> Vec<String> {
    [
        "Social surfaces",
        "",
        "These are Home-adjacent feeds and notification surfaces. People page 5 has its own guide tab.",
        "",
        "RSS",
        "  Private per-user RSS/Atom inbox.",
        "  Manage subscriptions in Settings > RSS.",
        "  Entries stay private until shared.",
        "  j / k or ↑ / ↓   navigate entries",
        "  Enter             copy selected entry URL",
        "  s                 share selected entry through News processing",
        "  d                 dismiss selected entry",
        "  r                 refresh RSS now",
        "  After sharing, the URL becomes a public News article and its card goes up in #lounge.",
        "",
        "Cyberspace",
        "  cyberspace.online is a small, human social network like ours; late.sh",
        "  acts as your personal client for it. Everything happens as you, under",
        "  your own linked account; what you read there stays on your screen only.",
        "  Open it with /cs (alias /cyberspace). Once you link an account it gets",
        "  its own Home rail section, and /cs unlink takes it back off the rail.",
        "  The rail count is unread notifications plus entries published since your",
        "  last visit; the pane header splits it, and new entries carry a dot.",
        "  /cs link          link your cyberspace account (stores a token, never the password)",
        "  /cs post          publish an entry (also announced in #lounge)",
        "  /cs chat          their chat rooms (cIRC), to read and to pin into your rail",
        "  /cs mail          your c-mail conversations, pinned into the rail the same way",
        "  /cs mail @user    write to someone new: starts (or finds) the conversation,",
        "                    pins it, and walks you straight into it",
        "  /cs unlink        forget the link and token",
        "  j / k or ↑ / ↓   navigate the feed, or scroll an open entry",
        "  g                 back to the top of the feed, entry, or notifications",
        "  Enter             open the selected entry with its replies",
        "  r                 refresh (feed) / reply (open entry)",
        "  c                 copy a link to the selected entry",
        "  n then Enter      open the entry a notification is about",
        "  p                 new entry, n notifications, b back",
        "  /cs chat opens their chat room picker: Enter adds a room to your",
        "  cyberspace rail section as its own entry, Enter again removes it.",
        "  Inside a room: j/k scroll, g newest, i write, Enter send, b or Esc leave.",
        "  /cs chat and /cs mail also work from a room composer: they open the",
        "  picker over the room instead of sending the text to cyberspace.",
        "  A room is live only while you are inside it: nothing is fetched in the",
        "  background, and leaving takes you out of its user list on their side.",
        "",
        "Mentions",
        "  User-targeted notification feed for @user mentions.",
        "  Four ways in: @ on Home outside a composer, pick Mentions in the",
        "  Home (1) room rail, click the \"unread N\" counter in the",
        "  bottom-left frame border, or Ctrl+/ and type mentions.",
        "  Selecting Mentions marks it read.",
        "  j / k or ↑ / ↓   navigate notifications",
        "  Enter             preview the mention with surrounding messages; Enter again jumps",
        "  Rules             actor excluded; DMs notify participants; private rooms notify members",
        "  Game-room chat does not create Mentions feed notifications.",
        "",
        "Discover",
        "  Lists public topic rooms you have not joined.",
        "  Loads only when selected.",
        "  j / k or ↑ / ↓   navigate rooms",
        "  Enter             join selected public room",
        "  /                 filter the list by room name",
        "  s                 sort by recent activity or by member count",
        "",
        "Read-only profile modal",
        "  p                 open selected chat author's profile card",
        "  /profile [@user]  open your own profile card, or another user's",
        "  /chips [@user]    the same card, scrolled to the chip ledger",
        "  j / k, arrows     scroll",
        "  PageUp/PageDown   page",
        "  g / G             top / bottom",
        "  Esc / q           close",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn directory_help_lines() -> Vec<String> {
    [
        "People",
        "",
        "People page 5 has three sections, Map, Profiles and Jobs, and it opens on the Map: the Earth shaded by how many people are in each country, online now, this month, or everyone (m walks the slices; arrows pan, +/- zoom, j/k walk the country list, r recounts; only people who set a country are on it, and the title tells you when you are not: Ctrl+O sets yours). Profiles is one row per person who posted a work card or shared a project, the connected first, then newest activity first; the detail pane beside the list (stacked under 100 columns) shows the whole person in sections: card, about, projects, late.fetch.",
        "  Mouse             click a person or posting to show its details; wheel scrolls the pane under the pointer without changing selection",
        "  Links             click a URL or Copy button to copy the full link; Profile opens the separate profile popup",
        "  Controls          click a section name, a filter on its right (online, month, all; everyone, mine, search; all, for me, search), or your profile / add project in the footer; Back returns to the list on narrow terminals",
        "  5                 open People",
        "  [ / ]             previous / next section: Map, Profiles, Jobs",
        "  j / k or ↑ / ↓   move between people",
        "  h / l or ← / →   move the detail focus across the person's card and projects (stacked: open and close the detail)",
        "  PageUp/PageDown   jump rows",
        "  Enter / c         copy the focused item's link (public profile page, or project URL)",
        "  w                 edit your profile (card, about, projects)",
        "  i                 add a project",
        "  e                 edit the focused item (yours; any for a moderator)",
        "  d                 delete the focused item (yours; any for a moderator)",
        "  o                 open the selected person's profile card",
        "  s                 search people (matches usernames, cards, and projects)",
        "  /                 toggle filter to only your row",
        "  Esc               leave search, or close the stacked detail",
        "",
        "Profile editor",
        "  One modal for everything on your row, three pages: card, about, projects.",
        "  Mouse             click a tab or field to edit, click choice arrows to cycle, click skills/langs to pick tags; wheel scrolls fields or the hovered multiline text",
        "  Save / Close      explicit buttons; clicking outside keeps your draft; Close asks before discarding unsaved profile changes",
        "  Tab / Shift+Tab   switch page",
        "  j / k             move between rows",
        "  Enter             type into the row; Enter or Tab commits and steps to the next row",
        "  ← / →             cycle status (open, casual, not looking) and type (full-time, contract, freelance, part-time, open to any)",
        "  Alt+Enter         new line in summary, bio, or description",
        "  Ctrl+S            save every page you touched and close; on a project form, save that project and return to the list",
        "  Esc               stop typing; then close, asking first when something is unsaved",
        "  card              headline (required), status, type, location (required), contact, links (one http(s) link required, max 6), skills, summary (required)",
        "  skills / langs    Enter opens the tag picker: type to filter by name or alias (k8s finds kubernetes), Space or Enter picks, Backspace drops the last pick, Esc is done; twelve at most",
        "  langs in Settings open the same picker, languages only",
        "  about             bio, ide, terminal, os, langs: the same rows Settings edits, saved to the same profile",
        "  projects          a adds, Enter edits, d deletes; each project is title, URL, tags, description",
        "  Limits            headline 120, location 120, contact 200, summary 1000, bio 1000, title 120, description 800",
        "  One card per user; saving again updates it and keeps its public w_ slug.",
        "",
        "Jobs section",
        "  Remote postings, pressed every night at 23:30 UTC from feeds built to be read: Ask HN Who is hiring (released over 14 days), We Work Remotely, and Jobicy. One card a posting, a link out; nothing beyond the excerpt is kept.",
        "  j / k or ↑ / ↓   move between postings (stacked: l opens the card, h returns)",
        "  Enter / c         copy the posting's link",
        "  s                 search postings: every word has to land somewhere on the card (company, role, stack, region, pay, excerpt); Enter keeps the highlighted one, Esc closes the box",
        "  /                 keep only postings that carry your tags (card skills and late.fetch langs); a shelf with no tags to match says so on its first row",
        "  Mouse form        click fields or stack tags; Post submits, Close cancels; while saving, the form waits for the answer",
        "  n                 post a job of your own: company, role, link, where, regions, stack, pay, excerpt; live at once, three a person",
        "  d                 take down a posting made here: your own, or any when you moderate",
        "  for you           your own open or casual card shows its best matches on the Profiles section; The Late Edition prints NEW WORK from yesterday's releases the same way",
        "  /jobs             open the section from anywhere; /jobs post opens the form; admins: /jobs pull, /jobs release",
        "",
        "Public web profile",
        "  /profiles         public index of work profiles; most recent login first",
        "  /profiles/{slug}  detail page created from your work card's slug",
        "  Profile fields    headline, @username, status, work type, location, summary, skills, contact, links",
        "  Verified on Mastodon  contact and links carry rel=\"me\": put your Mastodon profile URL",
        "                    (https://your.instance/@you) in links, and late.sh/profiles/{slug} in your",
        "                    Mastodon profile's links, and Mastodon shows the link verified",
        "  Preview card      a pasted profile link unfurls into your runner's poster (late.sh/profiles/{slug}/poster.png)",
        "  Bio               comes from Settings > Bio; rendered as sanitized Markdown when non-empty",
        "  late.fetch        comes from identity settings: created date, theme, IDE, terminal, OS, languages",
        "  Showcases         all your projects appear below the profile when available",
        "                    each shows title, URL, description, tags, and links out to the project",
        "  Index rows        three lines: user, status and type; headline; skills and location",
        "",
        "Read-only profile modal",
        "  p                 open selected chat author's profile card",
        "  /profile [@user]  open your own profile card, or another user's",
        "  /chips [@user]    the same card, scrolled to the chip ledger",
        "  j / k, arrows     scroll profile modal",
        "  PageUp/PageDown   page profile modal",
        "  g / G             top / bottom of the profile modal",
        "  Esc / q           close profile modal",
        "  One scrolling column on every screen: the bonsai beside the late.fetch",
        "  grid (country, local time, chips and this month's Top Chips figure, gilds,",
        "  gallery, created, ide, os, terminal, theme, langs), then the markdown bio,",
        "  showcases, every badge, the aquarium, and the chip ledger: the newest",
        "  ledger rows with what each paid for, rows the board ignores marked off.",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn arcade_help_lines() -> Vec<String> {
    [
        "Arcade",
        "",
        "The Arcade is for single-player terminal games, daily puzzles, endless runs, and leaderboard play.",
        "  2                 open The Arcade",
        "  j / k or ↑ / ↓   browse games",
        "  Enter             play selected game",
        "  !                 the selected or open game's rules and what it pays; the only place a game's rules are written",
        "  Esc / q           leave current game",
        "  `                 in a daily puzzle or on the shared board: hop games waiting on you (boards, the shared board, tables, dailies, live dungeons)",
        "  s                 in the lobby: copy your day card (one square per daily won today, its icon beneath, plus your streak)",
        "  o                 in the lobby: who solved the selected daily today, by difficulty, hardest first; order is shuffled daily, nobody is first (dailies run on the UTC day). Esc closes.",
        "  s                 on a finished daily: copy that puzzle's share card, ready to paste anywhere",
        "",
        "Notes",
        "  Game-specific controls appear inside the Arcade page; ! opens the rules of whichever game is selected or open.",
        "  On top, under Shared Games, is one big board we all play together, 10 moves a day each. It's the Minefield (Minesweeper), the Mural (a hidden picture in nonograms) or the Quilt (sudokus joined at the corners), and when one is done we vote on the next. ! on it has the rules and what it pays. Once you've played, Home's now tile shows the board each day with the moves you have left.",
        "  Sliding Puzzle: the tiles are a gallery piece, yesterday's most applauded first, one piece a day. i toggles numbered tiles; the view is session only and keeps the same board and rewards.",
        "  Daily puzzle completions, run scores, chips, payouts, and leaderboards are covered in Economy.",
        "",
        "Leaderboard badges",
        "  Awarded each month to the previous month's top players. They show",
        "  first in your chat username badge stack, wrapped in brackets.",
        "  The trailing digit is your rank, 1-3 (so [AW1] is that month's #1).",
        "  [CHIP]    Top Chips",
        "  [AW]      Arcade Wins",
        "  [LA]      Lateris (Tetris)",
        "  [24#]     2048",
        "  [SN]      Snake",
        "  [LATE]    Late Time, to whoever was active the longest that month.",
        "            First place only, so no rank digit.",
        "  [DRNK]    Top Drinkers, retired: no longer awarded. Holders keep it; it went to",
        "            whoever took the most buzz from drinks in a month. No rank digit, no chips.",
        "  [ART]     Artboard Gallery: your most applauded piece of the month. Top 3 by best piece,",
        "            3 applause to count, and the one ranked badge that pays: 40,000 / 15,000 / 10,000 chips.",
        "            Vote on the Artboard rail is the month's pieces you can applaud. In the last week",
        "            #lounge gets three calls (7, 3 and 1 day left, 18:00 UTC): Enter on one opens Vote.",
        "  The door badges are one-off feats, shown with no rank digit. The badge lands the first",
        "  time; the chips land again on the gate shown here. Full guide on the Leaderboards page.",
        "  [LMG]     Lateania Archdemon             10,000 chips  per character, 30-day gap",
        "  [LKN]     Lateania Frontier King         10,000 chips  per character, 30-day gap",
        "  [LYS]     Lateania Sundering Deep        10,000 chips  per character, 30-day gap",
        "  [LKA]     Lateania Kaethyr Ascendant     10,000 chips  per character, 30-day gap",
        "  [NHA]     NetHack Amulet                 20,000 chips  per run, 30-day gap",
        "  [NHY]     NetHack Ascension              40,000 chips  per run, 30-day gap",
        "  [DCO]     DCSS Orb of Zot                20,000 chips  per run, 30-day gap",
        "  [DCW]     DCSS Escape                    40,000 chips  per run, 30-day gap",
        "  [BRE]     Brogue Escape                  20,000 chips  per run, 30-day gap",
        "  [BRM]     Brogue Mastery                 40,000 chips  per run, 30-day gap",
        "  [GDS]     Green Dragon Slayer            10,000 chips  per kill, 30-day gap",
        "  [ADE]     A Dark Room Escape             15,000 chips  per run, 30-day gap",
        "  [ADB]     A Dark Room Homefleet          20,000 chips  per run, 30-day gap",
        "  [SIG]     Old Signal                     40,000 chips  per mark, 30-day gap",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn lobby_help_lines() -> Vec<String> {
    [
        "Lobby",
        "",
        "The Lobby (Ctrl+G) is the front door for multiplayer play: async daily matches plus the fixed house tables, with paired embedded chat.",
        "  Ctrl+G            open / close the Lobby",
        "  j / k or \u{2191} / \u{2193}   move through matches and house tables",
        "  Enter             claim / open a match, or sit at a house table",
        "  Esc               close the Lobby",
        "",
        "Realm (Games hub, page 3)",
        "  Enter             open the standing world's board, to play or to watch",
        "  j                 on the map: take your spot while the gates are open (pick a colour)",
        "  one world at a time; the next rises within a day of the last one falling, a #lounge headline says so",
        "  a campaign of orders: you give them in secret through the day and they all resolve at once when night falls at the house hour (the header counts down to it)",
        "  a                 on a territory orders a take, sized in points; f on land you hold raises its walls instead (dearer to take — but taking ground is always worth more)",
        "  the order prompt: + / - or a digit size it, Enter places it, Esc puts it away; o lists tonight's orders from any view, x takes the highlighted one back",
        "  a few points a day, by how many are in the war, plus a little for every territory you hold; miss a day and most of it banks, miss several and it stops banking and your empire starts to crumble",
        "  three ways to win, each after half the season played: hold the share of the world the overview names for three nights running, be the last one standing, or hold the biggest share when the season's clock runs out",
        "  no quitting once in; no attacks on your first day and your own borders only for the next few, and everyone who arrives after you gets the same shield",
        "  odds fall with the front behind a target: your land beside it, a landing from across the sea, and whether its holder is encircled all count",
        "  the board is Tab-cycled map / targets / orders / overview / log / history; n walks your own territories, g shows a list row on the map",
        "  on the history, [ and ] walk the days and p replays a night fight by fight (p again plays or holds it, . and , step it, Esc stops it)",
        "  r                 the last season: who won, the final standings and the pot (q goes back to the standing world)",
        "  t                 the season on the board as a timelapse, a day a step (t again holds it)",
        "  a world opened before the campaign still takes actions resolved on the spot, first come first served",
        "  F4                show / hide the world's chat (one public room per world, players and watchers alike; hidden by default, the title bar counts what is new)",
        "  i                 type into it while it is shown; a clicked message takes the message keys until Esc lets it go",
        "",
        "Home's now tile lists what waits on you and what is happening, top to bottom:",
        "  `                 the backtick stops: a match on your move, the shared board while you have moves left today, a table you sit at, an unfinished daily, a door game left running, a watch kept open; a click goes straight there",
        "  a w p             the care row: the companions still due today, tank a, tree w, pet p; each opens its box, as a click on it does",
        "  s1-s9             every other row, counted from the top: what waits on you (the bulletin while it holds something new, a result, unread DMs and mentions), the headline (one thing that just happened, its picture while it is new), the live things to join; a click does the same",
        "  ^G                the house's tables and the counts under them: the Lobby",
        "The headline is a daily match move or result (yours included), a track queued in the YouTube booth, a stream gone live, or a door game started (never your own stream or game):",
        "  a track queued in the booth goes up next, ahead of whatever else is waiting; the rest take turns in the order they happened",
        "  a track stays exactly five minutes, a move or a result (with the final board) at least one",
        "  with nothing waiting the last one stays up to five minutes, then it goes away on its own",
        "  anything that waited ten minutes for its turn is dropped",
        "  the headline's row on a match watches it; on a track it tunes in to YouTube (already there, it opens the booth); a result opens nothing",
        "  a link shared to News is a live row for an hour and its card in #lounge (Enter on it reads the story)",
        "",
        "Daily matches",
        "  c                 post an open chess, chess960, battleship, connect4, reversi, checkers, backgammon, briscola, cribbage, gin, 8ball, 9ball, or snooker challenge",
        "  24h per move; boards live outside the Tab cycle, Esc returns to the Lobby",
        "  chess960 shuffles the back rank: same rules, and you castle by moving your king onto your own rook",
        "  briscola holds a hand: yours is drawn face up, theirs never is, and spectators see neither",
        "  cribbage is the six-card game to 61: pick two for the crib, then peg; go, the count and the show are automatic",
        "    Space picks a card for the crib, Space on a picked card sends both; Esc puts them back",
        "  gin is gin rummy to 100: draw from the stock or the discard, then throw; melds and layoffs are found for you",
        "    Space picks a card, Space again throws it; g knocks with the picked card (10 or less deadwood; none is gin)",
        "  8ball / 9ball are real pool, and nothing about a shot is sequenced: adjust anything, shoot whenever",
        "    every game breaks from in hand: snooker from the D, 8ball and 9ball anywhere behind the head string",
"  snooker is the full frame on a 12ft table: fifteen reds, colours re-spotted, then the colours in order",
"    scores: red 1, yellow 2, green 3, brown 4, blue 5, pink 6, black 7; each colour wears its value",
"    after their foul a dialog asks how to go on: play from there, make them play again from there, or",
"                      (after a miss) put the balls back and make them play again; y and b are its shortcuts",
"                      a miss is any failure to hit the ball on, except with only the black left or when either player needs snookers",
"    a foul pays the ball on or the ball at fault, whichever is worth more, never under 4; a snooker gives a free ball",
"    the board shows the break, the lead, the points left and how many snookers the player behind needs to win",
"    the frame plays on for snookers until only the black is left with more than 7 in it; then it is over",
        "    [ ]  '           step through the balls you may legally hit; ' jumps to the lowest one that is on",
        "    m                 ball in hand: every foul gives one, the cue ball follows the pointer, click to set it down",
        "    hold left+move    re-grip, like lifting the mouse off the pad: nothing moves, so an aim never runs out of screen",
        "    a                 aim mode: mouse left/right picks the side of centre, up/down how far off; h/l H/L by key",
        "    ctrl              hold while the mouse moves for a tenth of the travel: fine aim and fine spin",
        "    e                 spin mode: move the mouse over the cue ball to place the tip, or click its face",
        "    the cue panel is the shot: click the target ball to aim, the cue ball for spin, the cue to stroke",
        "    click             keep it and put the cue down; right-click (or c) zeroes it: centre ball, dead-on aim",
"    p                 down to the eight you must name a pocket, or the shot is refused; or click the pocket",
"    v                 swap the overhead table for the view down the shot, from behind the cue ball",
        "    x / s / w         arm the stroke light, normal or strong, then draw the mouse down and push",
        "                      back up through the ball to strike: the mouse is the cue, so how fast you push",
        "                      is the power, not how far you drew back (a couple of rows is enough to push from);",
        "                      by key, the pull is the power; light plays 0.2-1.2 m/s, normal 0.6-4.8, strong 2.4-8.4",
        "    j / k             with a stroke armed: 0.1 m/s slower or faster, inside the band; enter strikes",
        "    r / R             watch the last shot again, or the whole of their last visit; r again stops it",
        "    X                 resign: it asks first, y confirms and any other key backs out; pool keeps r for the replay",
        "    esc               undo the adjustment and put the cue down (esc again leaves the board)",
        "  the table is the overview and the cue panel is where you aim; potting keeps you at the table, so a run is one sitting",
"  while your opponent is at the table you watch them line it up: their target, aim, spin and cue draw are live on your board",
        "  pool wants a 112x30 terminal, and the shot plays out on both boards once the server has simulated it",
        "  `                 hop Home chat, boards on your move, seated tables, unfinished dailies, live door games (inside a roguelike, ` detaches and hops onward; inside Lateania it leaves with an autosave and keeps the door on the cycle for 5 minutes; inside A Dark Room or Green Dragon it hops with the door still loaded, and 30 minutes away ends the visit)",
        "",
        "House tables",
        "  Poker, Blackjack, Asterion, Tron, and Super Snake: one fixed table each, no setup forms",
        "  the Lobby row shows live occupancy; empty tables are always joinable",
        "  q / Esc           leave the table screen (your seat follows the game's rules)",
        "",
        "At a table",
        "  Layout            game on top, embedded game chat below",
        "  i                 compose in embedded chat",
        "  j / k             embedded-chat message selection unless game claims the key",
        "  PageUp/PageDown   scroll embedded chat",
        "  r/e/d/p/c/f       reply, edit, delete, profile, copy, react selected chat message",
        "  t                 translate the selected chat message",
        "  G                 jump to a reply's original even if it has an image or video",
        "  Arrows            game gets first chance; otherwise embedded chat handles them",
        "",
        "Economy",
        "  Economy tab        chips, stakes, payouts, and leaderboards.",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn lateania_help_lines() -> Vec<String> {
    [
        "Lateania",
        "",
        "Lateania is the persistent BBS-style world, opened from the Games hub.",
        "  3                 open the Games hub, then select the Lateania card",
        "  Enter             step through the gate from the hub",
        "  d                 reset your Lateania character after confirmation",
        "  Esc               leave the active world back to the Games hub",
        "  ?                 open global guide from the hub or active game",
        "",
        "Playing",
        "  w/s + Enter       choose your calling (1-9 quick-pick the first nine)",
        "  w/a/s/d or arrows move north/west/south/east",
        "  < / >             move up / down where exits exist",
        "  o                 look around",
        "  Space / Enter / x attack",
        "  1-9, 0            use ability slots 1-10 after choosing a class",
        "  v then Enter      cast any ability from the panel, however deep the roster",
        "  v then x          swap two abilities: x arms one, x on another swaps",
        "  v then x then r   reset the ability bar to its natural order",
        "  z                 flee combat",
        "",
        "Getting around",
        "  m                 world map: overhead, biome-coloured, only where you have been",
        "    wasd/arrows     pan the map; < > change level; Enter re-centres on you",
        "    markers         @ you, * a zone boss and its drops, a heart a tameable beast",
        "  i                 the ways: fast-travel between waystones, town to continent gates",
        "  r                 recall to Embergate when out of combat",
        "  ;                 retreat to the nearest safe haven when lost in a maze",
        "",
        "Panels",
        "  c                 character",
        "  v                 abilities",
        "  t                 inventory (Enter equips, or takes off what you wear)",
        "  b                 shop, when a merchant is present",
        "  j                 quest journal",
        "  k                 earned titles",
        "  f                 follow another adventurer in the room",
        "  y                 gather at a resource node",
        "  u                 craft where a station stands",
        "  q                 tame a wild beast where one roams",
        "  n                 housing ledger",
        "  e                 appearance and bio",
        "  !                 leaderboard",
        "  =                 the room side panel, full screen (handy on a phone)",
        "  '                 say to your room (local chat)",
        "  Enter             activate selected inventory/shop row",
        "  x                 sell selected inventory item at a shop",
        "  [ ]               scroll a panel that has no cursor",
        "",
        "Companions and the town",
        "  p                 stable: buy a companion, where one stands",
        "  G                 feed your companion (20g: heals, revives, and 4 meals a day raise it)",
        "  ~                 feed a stray you are courting, or your companion",
        "  g                 raise a fallen adventurer (Cleric/Paladin/Druid)",
        "  :                 set a personal waypoint",
        "  /                 warp to your waypoint, for gold",
        "  o                 read a quest board, meet a quest-giver, or look at anything here",
        "    quest-givers    named townsfolk; their quests pay an item on top of the gold",
        "    master smith    Market Row: gold tempers a gear slot, whatever you wear in it",
        "    alms-coffer     Temple of the Dawn: gold given earns patron titles, no power",
        "",
        "Persistence",
        "  Your Lateania character is saved when you leave and periodically while present.",
        "  Press d on the Lateania card in the Games hub to reset and start over.",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn minecraft_help_lines() -> Vec<String> {
    [
        "Minecraft",
        "",
        "late.sh runs a whitelist-only friends survival server for Minecraft: Java",
        "Edition. It is not played in the terminal: you join from the game client.",
        "  3                 open the Games hub, then select the Minecraft card",
        "                    (the card shows the client version and world settings)",
        "  Ctrl+J / Ctrl+K   scroll the card when it is taller than your terminal",
        "",
        "Joining",
        "  address           mc.late.sh",
        "  client            Minecraft: Java Edition on the card's version; Bedrock can't join",
        "  account           your Microsoft account; offline logins are refused",
        "  whitelist         DM a moderator (/dm) with your exact Java Edition username",
        "  then              Multiplayer > Add Server > mc.late.sh > Join",
        "",
        "Land claims (GriefPrevention)",
        "  chest             your first chest claims the 9x9 around it",
        "  golden shovel     right-click two opposite corners to claim, a corner to resize",
        "  stick             right-click to see who owns land and where its border runs",
        "  claim blocks      start with 100, earn 100 per hour played, up to 80000",
        "  /claimslist       your claims and the claim blocks you have left",
        "  /abandonclaim     drop the claim you stand in, blocks refunded",
        "  /trust name       full access: build and break",
        "  /containertrust   chests, crops, animals, and villager trades (add a name)",
        "  /accesstrust name doors, beds, buttons and levers only",
        "  /untrust name     take it all back",
        "  /trapped          stuck in someone's claim: teleports you out, long cooldown",
        "",
        "Griefing and world rules",
        "  In a claim nobody else builds, breaks, loots, uses switches, or hurts animals.",
        "  Outside claims anything goes, and the End cannot be claimed at all.",
        "  Creepers and TNT break blocks only outside claims and below sea level.",
        "  Mob griefing is on, so villager and piglin farms work; endermen can't take blocks.",
        "  Fire never spreads or burns blocks. PvP is on in the open, off inside claims.",
        "  Dying drops everything and anyone can pick it up; items despawn after 5 minutes.",
        "  A claim lapses after 60 days away, or 7 days for a first-chest claim never resized.",
        "",
        "Voice chat (Simple Voice Chat)",
        "  mod               Simple Voice Chat on a Fabric, NeoForge, Forge, or Quilt client",
        "                    (the card's version); vanilla clients join without voice",
        "  V                 in game: pick your microphone; players near you hear you",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn vintagestory_help_lines() -> Vec<String> {
    [
        "Vintage Story",
        "",
        "late.sh runs a whitelist-only friends survival server for Vintage Story: the",
        "official server plus a few mods. It is not played in the terminal: you join",
        "from the game.",
        "  3                 open the Games hub, then select the Vintage Story card",
        "                    (the card shows the game version and world settings)",
        "  Ctrl+J / Ctrl+K   scroll the card when it is taller than your terminal",
        "",
        "Joining",
        "  address           vs.late.sh",
        "  client            Vintage Story, on the version the card shows",
        "  account           your Vintage Story account; the server checks it with Anego",
        "  whitelist         DM a moderator (/dm) with your exact Vintage Story username",
        "  then              Multiplayer, add vs.late.sh as a server, and connect",
        "",
        "Mods (every player needs them; the game offers to download them when you join)",
        "  Carry On          pick up and carry chests and other blocks",
        "  ProspectTogether  prospecting results shared on everyone's map",
        "  Auto Map Markers  map markers for ores, traders, and more, added for you",
        "  QP's Chisel Tools better chiseling tools",
        "  VS Roofing        gridless, vanilla-style roofs",
        "  BetterRuins       many more ruins, above and below ground",
        "  A Wearable Light  head torches and belt lanterns; L toggles your light",
        "  BetterEr Prospecting",
        "                    density readings count the real ore blocks (no false",
        "                    positives); adds borehole, stone, and proximity modes",
        "  Pal's Enhanced Locusts",
        "                    Clockmaker locusts can be repaired, revived, commanded",
        "                    in fights, and sent to drill out ore veins",
        "  Cartographer      share your map waypoints with other players",
        "  Animal Cages      catch animals in a small or medium cage: hurt one below half",
        "                    health, then hit it with the cage; place the cage and break",
        "                    it to release the animal",
        "  Purposeful Storage",
        "                    racks, wardrobes, and bins that display what they hold",
        "  Food Shelves      food shelves, baskets, jars, and bucket hooks; coolers keep",
        "                    food fresh longer while closed, much longer with Cut Ice",
        "                    (saw glacier ice); an Ice Keeper stops ice melting",
        "  Oil Lamps Anywhere",
        "                    hang an oil lamp from a ceiling, a slab, or a fence: right",
        "                    click the underside without Shift, with air below it",
        "  From Golden Combs beekeeping: skeps, ceramic hives, and Langstroth hives with",
        "                    frames; bees need flowers nearby and pollinate your crops",
        "  Gearlock Firearms four guns (musket, two-barreled arquebus, petronel, and",
        "                    four-barreled derringer): buy a schematic from a trader, smith",
        "                    a Gearlock mechanism, finish it with a temporal gear; they fire",
        "                    paper cartridges with dry grass, Alt+R reloads, Alt+F holsters",
        "",
        "Land claims (built into the game)",
        "  /land claim new   start a claim, then mark two opposite corners:",
        "  /land claim start a corner where you stand; /land claim end, the opposite one",
        "  /land claim add   add the marked box to the claim (claims are 3D boxes,",
        "                    so reach down to bedrock and up to the sky as you need)",
        "  /land claim grow  grow the box a direction, e.g. /land claim grow up 20",
        "  /land claim save  save it under a name; nothing is protected until you do",
        "  allowance         up to 3 claims and 262144 blocks in all (a 64x64x64 box)",
        "  /land list        your claims; /land free N confirm deletes claim N",
        "  /land claim grant name all   let a friend build and break (use: containers",
        "                    and doors; traverse: doors only); load the claim first with",
        "                    /land claim load N, then save it again",
        "",
        "World rules",
        "  Inside a claim only its owner and those granted can build, break, or use things.",
        "  Outside claims anything goes. PvP is on. Fire spreads, so keep it off wood.",
        "  The world's clock stops while nobody is online.",
        "  Iron, meteoric iron, and steel arrows never break on impact.",
        "  The sailboat sails twice as fast as vanilla, and a ridden elk runs 25% faster.",
        "  X-ray mods (Block Overlay and its kind) are refused when you join.",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn overview_lines() -> Vec<String> {
    [
        "late.sh in one pass",
        "",
        "late.sh is a terminal clubhouse over SSH: chat, music, news, games, settings, and shared presence in one session.",
        "",
        "House rules",
        "  late.sh is 18+ throughout. Consensual adult content is allowed and",
        "  can appear in any room; images render inline, so you may see one",
        "  without opening it. Everyone shown must be an adult and must have",
        "  agreed to it being posted, and it comes down when they ask.",
        "  Terms: https://late.sh/terms. Reports: admin@dwarfforge.io.",
        "",
        "Primary screens",
        "  0 Clubhouse       the Late Lounge: walk around, everyone is live",
        "  1 Home            chat, music, and live activity",
        "  2 The Arcade      daily puzzles, endless games, quests at the top",
        "  3 Games           door games: Lateania, NetHack, DCSS, Brogue, Usurper,",
        "                    Green Dragon, A Dark Room, dopewars, CodeKeep, BashQuest, Rebels, Zork Trilogy, Minecraft,",
        "                    Vintage Story",
        "  4 Artboard        shared persistent ASCII canvas, and the gallery: frame your work, hang it, applaud others",
        "  5 People          the people, one row each: their projects and work cards",
        "  6 Leaderboards    every board, monthly and all-time",
        "  7 Calendars       the events board: anyone posts, i says I'm in; your own events beside it",
        "",
        "Calendars: the board is everyone's, your own events are yours alone.",
        "n new event (a title like movie night tomorrow at 9pm fills the time in),",
        "e edit your own, d delete your own (moderators any post), i I'm in or I'm out.",
        "c duplicates any visible event into a personal draft with editable dates/times.",
        "v Month or List, b show or hide the board, [ ] month, t today.",
        "Arrows or h/l move days (a day marks its first event), j/k move along the day's events,",
        "Enter opens the marked event, or starts a new one on an empty day.",
        "Click selects; double-click opens; right-click offers what you may do.",
        "Editor: Tab fields, Post to picks the board or just me, Ctrl+S saves,",
        "Post to also converts saved events; making one private clears its RSVPs.",
        "Times take 9, 09, 23, HH:MM, or HH:MM:SS (24-hour).",
        "Esc asks before discarding a changed draft. Dates take Oct 2, +2w, tomorrow.",
        "If a save loses to a newer edit, Ctrl+L reloads it and keeps your draft.",
        "A post is a line in #lounge; a timed event's start is a headline there.",
        "Today's board events share one row across the top of Home all day: timed ones",
        "show their start and dim once over. Yours stay on page 7.",
        "Times use your account timezone (UTC fallback); all-day dates do not shift.",
        "",
        "Leaderboards: j/k or arrows select a board; click its row to switch.",
        "Ctrl+J/K or wheel over standings scrolls; Top Chat's four panels scroll together.",
        "Top Chat: public messages, outside #lounge, longest daily chat streak (days), News posts.",
        "All four reset monthly in UTC. Bots, @bartender mentions and News cards don't count as chat.",
        "Each News item counts once on news posts only, even when its lounge card fails.",
        "Ctrl+J/K scroll the content. The wheel over the rail selects boards;",
        "over the content it scrolls all standings together, keeping headings fixed.",
        "",
        "You land in the Clubhouse: hjkl/arrows walk, i talks (your words float",
        "over your head and land in #lounge), w waves, x dances, Enter interacts.",
        "Landmarks answer Enter: the cabinet, the door and the easel walk you to",
        "their pages, the big table opens the Lobby, and the pool table under it",
        "opens the Lobby on a fresh eight-ball challenge.",
        "n (or Enter at the back door past the counter) steps out to Nightcap,",
        "the ai-free bar: 1-6 sit or stand, i talks once you hold a stool, d opens",
        "the drink menu, c carves a line into your stool, Esc comes back inside.",
        "",
        "The Games hub is a grouped sidebar: arrow keys or j/k move between its",
        "games; Enter launches the selected game; Ctrl+J/K or Ctrl+Down/Up scroll a",
        "landing too long for the terminal. CodeKeep needs 108x24 inside the frame.",
        "Any screen too small to draw says so, naming the size it needs and the size you have.",
        "Inside a running roguelike, ` steps out while the game keeps going (a green",
        "dot marks it; ` or Enter on its card resumes). c on the NetHack or DCSS card",
        "opens the config paste box (.nethackrc / init.txt).",
        "Zork Trilogy opens an edition menu: each has an autosave and one manual",
        "SAVE (six slots per account). SAVE accepts an optional description; RESTORE",
        "asks before returning to the edition menu. New/load manual asks first and",
        "keeps your manual fallback. ` steps out; Continue resumes the last prompt",
        "after disconnect or 20 minutes without game input. You play under your",
        "arcade name (claimed once, the first time you play), and anyone can watch.",
        "Watchers suggest a command with a chat line starting > (>open mailbox);",
        "F3 types the newest one at an empty prompt, Enter sends it. F4 opens the chat.",
        "Rebels in the Sky is pirate basketball across the galaxy, proxied live from",
        "frittura.org: Esc or Ctrl-C quits it, and a disconnect from either side also",
        "returns you to the Games hub.",
        "",
        "People has its own guide tab; Artboard keeps page-local editing help.",
        "Artboard may contain NSFW content: V views this visit, A always views",
        "on this device, and B returns to chat (1). Page keys 1-7 also work on",
        "the prompt. Settings > Tweaks > Artboard content disclaimer turns this",
        "default-on prompt off or back on, per device (the SSH key you logged in",
        "with), so it can stay on at work and off at home.",
        "With it off, the login splash shows the day's gallery piece instead of the coffee cup.",
        "The first-visit tour does not visit the Artboard and never changes",
        "disclaimer preferences.",
        "There is also a dedicated Architecture slide if you need system-level context.",
        "",
        "Global keys",
        "  Tab / Shift+Tab   next / previous screen",
        "  0-7               jump straight to a screen",
        "  ?                 open this guide",
        "  q                 open quit confirm (press q again to leave; r restarts the session in the late CLI)",
        "  Ctrl+O            open Settings",
        "  Ctrl+G            open / close the Lobby (daily games + house tables)",
        "  Ctrl+E            Home's layouts: arrange mode on Home (its rail, chat and panels as tiles; Esc when done), then 1-9 loads one (2 is street) and L lists them",
        "  Alt+1-9           on Home, load that layout in one chord (macOS: Option as Meta)",
        "  Alt+arrows/J/K    on Home, focus the next or previous chat tile",
        "  Ctrl+R            redraw the screen after outside terminal damage",
        "  /settings /lobby  typed fallbacks for Ctrl+O, Ctrl+G, Ctrl+E, Ctrl+E L,",
        "  /edit /layout     Ctrl+R and ?, for terminals that swallow those keys",
        "  /redraw /guide",
        "  Ctrl+S / /shop    open the Shop (games keep controls; editors save/post; Artboard keeps slot 2)",
        "  /aquarium feed    feed your Aquarium (free, once a day, +100 chips); 14 days running hatch a fry, 14 days unfed starve a fish; the reef is a tile of Home, and a on Home shows it full screen",
        "  Sprout            comes up on the tank floor every 14 days, fed or not; cut it on its Shop row (Companions, -) within 7 days, or it roots as a plant; plants never die",
        "  Ctrl+/            jump to a room, DM, or Home entry; ?query searches messages",
        "  ?                 open this guide; Pair and terminal-specific tabs live here; / searches every tab, n/N repeat",
        "  w  p  a           on Home: Bonsai Care, the pet's care box, the reef full screen (not while composing)",
        "  m                 mute paired client",
        "  + / -             paired client volume",
        "  v then v          open the Music Booth (submit + queue + votes)",
        "  v then x          switch audio source: Radio ⇄ YouTube",
        "  v then s          skip-vote the current YouTube track",
        "  v then p          YouTube: the track's video in the music tile, or the queue list (late CLI with mpv)",
        "  v then 1..5       tune to a pinned station (radio active)",
        "  v then r          open Stations: every radio, live now-playing, pin to v1..v5",
        "  w, m, + / - and the v music prefix are off on the Artboard: that page",
        "  spends those letters itself (v applauds; m opens gallery moderation for staff)",
        "",
        "Home",
        "  click top bar     jump screens",
        "  click room rail   select room or synthetic entry",
        "  click unread HUD  jump to Mentions",
        "",
        "Room favorites",
        "  f                 favorite / unfavorite the selected room (Home rail; with a message selected, f reacts instead)",
        "  /fav              the same from any chat, so a game's watch chat, a house table, a Realm world or a stream room can be favorited too",
        "  [ / ]             move the selected favorite up / down",
        "  favorites appear first in the room rail and room picker",
        "  a favorited game or stream chat stays in favorites (a stream after it ends too); unfavorite it and it leaves the rail until /fav again from that chat",
        "  `                 hop Home chat and games waiting on you (boards, tables, dailies)",
        "",
        "Shop",
        "  Ctrl+S / /shop    open the Shop; /shop works from any composer",
        "  Shop              j/k select, h/l subtab, Enter buy with Late Chips",
        "  PageUp/PageDown   jump 8 Shop items, stopping at either end of the list",
        "  name effects      Name Glow / Gradient / Shimmer sell by the day or by the month",
        "  badges and flags  rented for 24h or 30 days; the same one again adds time",
        "  title             your own words after your name in chat, 20 characters, rented the same way",
        "                    and screened before you are charged",
        "  burn milestones   Ultimates tab: permanent glyphs at 50,000 / 150,000 / 500,000,",
        "                    worn on top of a rented badge and flag, dearest one showing",
        "  Economy tab       chips, payouts, leaderboards, Arcade, table games",
        "",
        "Jump search",
        "  Ctrl+/            open / close jump modal",
        "  type              filter rooms, DMs, RSS, News, Cyberspace, Voice, Mentions, Discover",
        "  @query / #query   bias toward users or rooms",
        "  ↑/↓ or Ctrl+K/J   move selection",
        "  PageUp/PageDown   jump 8 rows",
        "  Backspace         delete query char",
        "  Ctrl+Backspace    delete query word",
        "  Enter             jump to selected destination",
        "  Esc               close",
        "",
        "Message search (inside the jump modal)",
        "  ?query            search messages in every room you're in",
        "  ?#room query      search one room; ?@user query searches a DM",
        "  ↑/↓               browse hits; the pane below shows the message with",
        "                    4 messages of surrounding conversation",
        "  Enter             jump to the hit's room and select it when loaded",
        "  Ctrl+Y            copy the selected hit's text",
        "  /search [query]   open message search from the composer",
        "",
                "This modal",
        "  Tab / Shift+Tab   next / previous tab",
        "  j / k / ↑ / ↓     scroll current tab",
        "  ? / Esc / q       close",
        "",
        "Use /binds in chat if you want to jump directly to this slide from the composer.",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn architecture_lines() -> Vec<String> {
    [
        "Architecture",
        "",
        "late.sh is a Rust workspace with four crates: late-cli, late-core, late-ssh, and late-web.",
        "",
        "What runs where",
        "  late-ssh          main SSH/TUI runtime",
        "  late-web          browser web UI and pairing flows",
        "  late-core         shared models, database access, infrastructure",
        "  late-cli          local CLI companion for audio playback and controls",
        "",
        "State and persistence",
        "  PostgreSQL stores users, chat, profiles, social feeds, game rooms, chips, and leaderboard data",
        "  services publish watch snapshots and broadcast events into SSH sessions",
        "",
        "Audio stack",
        "  Radio is a station catalogue: Nightride, Nightwave Plaza, Code Radio, Radio Paradise, FIP and Radio Swiss guest stations plus the lofi and classical house streams",
        "  Liquidsoap manages the house playlists",
        "  the paired CLI plays audio locally; late.sh/listen plays the same sources in a browser",
        "",
        "User-facing areas",
        "  Home/Dashboard with chat rail, The Arcade, Games (door-game hub: Lateania, the roguelikes, the BBS doors, CodeKeep, Rebels, Zork Trilogy, Minecraft, Vintage Story), Artboard, People, and the bonsai on Home",
        "  Home chat includes synthetic entries: RSS, News, Cyberspace, Voice, Mentions, Discover; People owns the projects and work-card feed",
        "  The Lobby fronts daily matches (DB rows) and fixed house tables with chat_rooms(kind='game')",
        "  House-table runtime state is process-local and can reset on SSH server restart",
        "",
        "Important characteristics",
        "  terminal-first, always-on, social, and zero-signup",
        "  SSH keys are identity/device anchors; linked keys can point to one late.sh identity",
        "",
        "Highest-risk runtime areas are render-loop backpressure, chat sync consistency, connection limiting, and paired-client state drift.",
        "",
        "The project is source-available under FSL-1.1-MIT, converting to MIT after two years.",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn news_help_lines() -> Vec<String> {
    // The payout is the one thing people ask about twice, so it leads rather
    // than sitting in a footnote. The amount comes from the constant the
    // service pays out, never from a copy of it.
    let mut lines = vec![
        "News processing".to_string(),
        "".to_string(),
        "The News room is a shared feed for links worth keeping around. It is built for URL drop-ins, AI summaries, and quick scanning from the terminal.".to_string(),
        "".to_string(),
        "What it pays".to_string(),
        format!(
            "  Sharing a link pays you {NEWS_SHARE_REWARD_CHIPS} chips, from the composer here or with s in your RSS inbox."
        ),
        "  A link already in News cannot be shared again, so only the first sharer is paid.".to_string(),
        "  You are paid once per link: deleting your own story and re-sharing it pays nothing.".to_string(),
        format!("  At most {NEWS_SHARE_MAX_PAID_PER_DAY} shares a day (UTC) are paid; the rest still publish, for nothing."),
        "  Full chip rules live in the Chips tab.".to_string(),
        "".to_string(),
    ];
    let saved_shelf_line = format!(
        "  s keeps up to {NEWS_SAVED_LIMIT} stories on your own shelf, on any device you sign in from."
    );
    let fresh_minutes = CARD_FRESH_FOR.num_minutes();
    let video_fold_line = format!(
        "  from the video's own description. After {fresh_minutes} minutes the thumbnail folds away and those stay."
    );
    let card_fold_line = format!(
        "     after {fresh_minutes} minutes it folds to its title, one line on what it is about, and where it is from"
    );
    lines.extend(
        [
            "How it works",
            "  i                 start the URL composer",
            "  Enter             open the reader on the selected story",
            "  c                 copy selected link",
            "  w                 watch a YouTube story in the terminal",
            "  Enter in composer submit link",
            "  Esc               cancel URL entry",
            "  j / k             browse stories",
            "  s                 save the selected story for later, or let it go",
            "  r                 reply in #lounge quoting the selected story",
            "  d                 delete your own story",
            "  /                 toggle filter to only your stories",
            "  Enter on a card   open the reader from a story's #lounge card",
            "",
            "Saved for later",
            saved_shelf_line.as_str(),
            "  The shelf sits under the feed behind a \"saved\" rule, newest save at the bottom, and a",
            "  saved story stays readable after the feed has moved on. s on a saved story takes it off.",
            "  The feed shows the newest forty stories, oldest first so the newest share sits at the",
            "  bottom just over the shelf, each with its link and summary.",
            "",
            "Watching",
            "  A YouTube video card reads \"watch\". w plays it right here, over the page.",
            "  Needs the late CLI, a Kitty-graphics terminal (kitty, Ghostty, WezTerm, Konsole, Rio),",
            "  no tmux or screen, and mpv 0.36+ with yt-dlp installed on your machine.",
            "  Missing something? w shows exactly what, and how to get it.",
            "  Space             pause / play",
            "  ←/→, h/l          seek 10s",
            "  Shift+←/→, H/L    seek a minute",
            "  0, Home           start over",
            "  m                 mute the video",
            "  f                 full screen / window",
            "  Esc               stop and close",
            "  Close partway through and the card reads where you left it; w resumes there.",
            "  A YouTube link in chat plays the same way: Enter (or a click) on its message.",
            "  Its preview has the video's title and, in public rooms, a line on what it is about, written by AI",
            video_fold_line.as_str(),
            "  A reply quoting the link has no preview:",
            "  Enter on it jumps to the original message, and Enter again plays it.",
            "  Closed partway, Enter on it again picks up there until you log off.",
            "",
            "The reader",
            "  It shows the article's own text in the terminal once late.sh has fetched it.",
            "  Videos, X posts, paywalled or script-only pages show the summary and the link instead.",
            "  A card reads \"7 min read\" once the text is in, \"link\" when there is none to read here,",
            "  \"watch\" for a YouTube video.",
            "  j / k, wheel      scroll a line",
            "  Space / b         page down / up",
            "  g / G             top / bottom",
            "  1-9               copy the numbered link [n] from the Links list",
            "  c                 copy the story's link",
            "  w                 watch it, on a YouTube story",
            "  r                 reply in #lounge quoting the story",
            "  s                 save the story for later, or let it go",
            "  d                 delete your own story",
            "  N                 jump to News with story selected",
            "  Esc               close",
            "",
            "What happens after submit",
            "  1. AI researches the link and writes a compact summary",
            "  2. ASCII art / preview is generated when possible",
            "  3. the story lands in the shared feed for everyone",
            "  4. its card goes up in #lounge as your line: title, summary, art (Enter on it opens the story);",
            card_fold_line.as_str(),
            "  5. the chips land in your balance",
            "  6. late.sh fetches the page's text for the reader (not for videos or X posts)",
            "",
            "Good inputs",
            "  tech articles, launch posts, docs, YouTube links, tweets/x links",
            "  private RSS/Atom entries from the RSS room when you press s there",
            "",
            "RSS relationship",
            "  RSS is a private inbox in the Home room rail, oldest first, the newest entry at the bottom.",
            "  RSS/Atom subscriptions are managed in Settings > RSS.",
            "  Sharing an RSS entry sends its URL through this News pipeline.",
            "  Only shared entries become public News articles and post a card in #lounge.",
            "",
            "Notes",
            "  summaries are intentionally compact for terminal reading",
            "  a story's art shows at its right when the list or a fresh #lounge card is wide enough",
            "  a YouTube story shows its video's thumbnail there in place of the ascii art",
            "  the room acts like a curated backlog, not high-speed chat",
        ]
        .into_iter()
        .map(str::to_string),
    );
    lines
}

fn layouts_help_lines() -> Vec<String> {
    [
        "Layouts",
        "",
        "Home is a page of tiles you arrange yourself: the room rail, chats, your bonsai, the reef (or its small tank), the pet, music, the visualizer, a clock, the now tile, an ascii piece, the pulse and more. Ctrl+E, or /edit from any composer, enters arrange mode, where the keys below edit the page; Esc when done. Outside it Home's keys are its chat's, and Alt+arrows or Alt+J/K move between chat tiles.",
        "",
        "A device keeps up to nine named layouts, saved on its SSH key. Every device starts with two: home (Home as it always drew) and street (the tiles Home does not draw: an ascii piece and the tank over two chats, news and #announcements, with the clock, pulse, friends and activity, boxed). Street is seeded once and then yours: arrange it, rename it by saving, or delete it. Nothing switches a layout for you.",
        "",
        "In arrange mode every tile names its keys on the right of its title, and the bottom row lists the mode's keys. ? opens this list, with every key.",
        "",
        "Layouts",
        "  Ctrl+E 1-9        load that layout and leave arrange mode (2 is street)",
        "  Alt+1-9           the same in one chord, on Home outside a composer (macOS: Option as Meta)",
        "  Ctrl+E L          the layouts list: Enter loads, n saves the page as a new layout, d deletes, R resets one, Esc closes",
        "  /layout           the list from any composer; /layout <name or 1-9> loads one, /layout save <name> saves the page as a new one",
        "",
        "Focus and tiles",
        "  Tab / Shift+Tab   focus the next or previous tile",
        "  ←↓↑→              move focus",
        "  space             open the tile picker for the focused tile: j k or arrows move, Enter picks, Esc closes",
        "  O                 keep the focused tile to the room the rail is on: in any other room it goes down and the tiles beside it take its space; O again frees it (the rail and chat tiles always stay; the stock reef and pet keep to #lounge)",
        "  S                 split the focused tile (side by side when wide, stacked when tall)",
        "  X                 close the focused tile (the last one stays)",
        "  < >               trade one column of width with the nearest side-by-side split",
        "  { }               trade one row of height with the nearest stacked split",
        "  F                 flip the focused tile's parent split",
        "  R                 reset home to its stock; no other layout has one",
        "",
        "Look",
        "  b                 cycle the border: none draws Home's rules, the rest box every tile",
        "  g                 cycle the gap between boxed tiles",
        "  t                 the focused tile's title: named, a bare rule, hidden",
        "",
        "Chat tiles",
        "  A page holds up to ten chat tiles, each bound to a room. The focused one is the page's chat, and the rail follows it: it has the composer and the selection, and reading it marks the room read. The others watch their rooms and keep their unread counts until you focus them, by a click, Alt+arrows or Alt+J/K.",
        "  [ ]               in arrange mode, bind the focused chat tile to the previous or next joined room",
        "  Ctrl+/            pick a room (/picker too); a room another chat tile shows moves the focus there, otherwise it binds the page's chat tile and the rail follows; in arrange mode it always binds the focused tile",
        "",
        "Tile keys, in arrange mode",
        "  [ ]  Enter        on an ascii tile, step through the pieces, or pick one from the list",
        "  random            one random scene/style per visit to Home or screensaver activation",
        "  randomer          a different landscape every five minutes, in dots or pixels",
        "  Screensaver       the same choices in Settings > Tweaks > Screensaver",
        "",
        "Everywhere on Home",
        "  w                 open Bonsai Care, tile or no tile, arranging or not",
        "  p                 open the pet's care box, the same (with a message selected, p is its author's profile)",
        "  a                 the reef full screen, the same: w feeds it, s opens the Shop for more fish, q or a closes",
        "  m  - =  v x  v1-5 mute, volume, audio source, and station, as everywhere",
        "  click             the pet: pet it, give it a waiting treat, or pick what it hatches or grows into; its floor: throw a ball",
        "  right-click       the pet's tile: its care box (or a click on its status row)",
        "  click             on the reef or the tank, feed it (free, once a day, +100 chips)",
        "  s1-9              with the now tile on the page, open its row wearing that key (a DM or mention opens in the first chat tile)",
        "  click             on a row of the now tile, the same; on a ` row, straight to that stop",
        "  @                 the rail's Mentions row",
        "  sprout            no page key: its Shop row (/shop, Companions) cuts it with - within the week",
        "  `                 hop through the games waiting on you, the now tile's ` rows; the last hop comes back to Home",
    ]
    .iter()
    .map(|line| line.to_string())
    .collect()
}

fn settings_help_lines() -> Vec<String> {
    let graybeard_mention_cooldown_sec = GRAYBEARD_MENTION_COOLDOWN.as_secs();

    vec![
        "Settings and identity".to_string(),
        "".to_string(),
        "Your identity and preferences live in the settings modal.".to_string(),
        "".to_string(),
        "Tabs".to_string(),
        "  Settings          username, late.fetch fields, country, timezone, notifications, layout toggles"
            .to_string(),
        "  Bio               multiline markdown bio".to_string(),
        "  Themes            expanded theme browser; / searches it, f stars a theme into Favorites"
            .to_string(),
        "  Tweaks            power-user toggles for appearance, input, display, and startup"
            .to_string(),
        "  Statusline        arrange the bottom status bar and customize its components"
            .to_string(),
        "  Account           invite friends, link SSH keys across accounts, reset/revoke your IRC access token, or delete your account"
            .to_string(),
        "  RSS               private RSS/Atom subscriptions".to_string(),
        "".to_string(),
        "What you can set".to_string(),
        "  username".to_string(),
        "  theme and terminal background sync".to_string(),
        "  notifications, bell, cooldown, notification format".to_string(),
        "  multiline bio".to_string(),
        "  country via picker, with Unicode flag rendering".to_string(),
        "  timezone via picker".to_string(),
        "  IDE, terminal, OS, and languages for profile/late.fetch surfaces".to_string(),
        "  Tweaks: terminal background sync, text brightness, composer send behavior, plain glyphs, terminal images, chat badges, landing page, input mode"
            .to_string(),
        "  Statusline: bottom status bar components, their order, and display options".to_string(),
        "  private RSS/Atom subscriptions".to_string(),
        "  IRC access token for external IRC clients".to_string(),
        "  who invited you, in your first week".to_string(),
        "".to_string(),
        "How to open it".to_string(),
        "  on login, the settings modal opens automatically".to_string(),
        "  press Ctrl+O anywhere in the app".to_string(),
        "  or use /settings from chat".to_string(),
        "".to_string(),
        "Modal controls".to_string(),
        "  Tab / Shift+Tab switch settings tabs".to_string(),
        "  Click a tab or row to activate it immediately; [x] closes the foreground dialog".to_string(),
        "  Wheel scrolls only the pane under the pointer, three visual rows per notch".to_string(),
        "  Scrolling changes neither selection nor settings; keyboard navigation reveals its row".to_string(),
        "  Clicking away from a text field saves it, the same as Enter".to_string(),
        "  Click a field to place the caret; Save/Cancel mirror Enter/Esc; Bio has Done (Esc saves)".to_string(),
        "  Themes: click to apply, headings to fold, ☆/★ to favorite, search to filter".to_string(),
        "  Statusline: labels open options; checkboxes toggle; [↑↓] arrows reorder".to_string(),
        "  Amber ◂/▸ controls cycle backward/forward; ordinary row/value clicks cycle forward".to_string(),
        "  Target language and Interaction mode: Enter/Space opens a chooser; Left/Right still cycles".to_string(),
        "  Language search matches English/native names and stored codes. Profile Langs uses the tag picker".to_string(),
        "  Interaction mode offers Keyboard, Mouse, Hybrid; Keyboard disables clicks and wheel input".to_string(),
        "  Statusline Label and component options use ◂/▸; Brief and Auto-hide are toggles".to_string(),
        "  Chat badges: click picks or unpicks a row".to_string(),
        "  Country/timezone/Target language/Interaction mode: Enter or click a result applies; Esc/[x] cancels".to_string(),
        "  RSS: click subscriptions to select; Add, Remove, Refresh manage them".to_string(),
        "  Account: click fields, choices and buttons; typed confirmations still apply".to_string(),
        "  Mouse controls are disabled in keyboard-only interaction mode".to_string(),
        "  j / k or arrows move rows".to_string(),
        "  Left / Right cycle option rows".to_string(),
        "  Enter / e edit text or open pickers".to_string(),
        "  Space quick-cycles simple toggles".to_string(),
        "  Pickers: type to filter, Enter pick, Esc cancel".to_string(),
        "  Statusline: Space toggles a component; Enter opens its options"
            .to_string(),
        "  Account: Enter opens Invites, Link Accounts, IRC access token, or Delete Account"
            .to_string(),
        "  ? opens this guide; Esc / q closes".to_string(),
        "".to_string(),
        "Invites".to_string(),
        "  Settings > Account > Invites shows your own command: ssh invite-<code>@late.sh".to_string(),
        "  A friend who connects with it for the first time is invited by you.".to_string(),
        format!(
            "  Once they become an active regular, you get {} chips and they get {}.",
            thousands(crate::app::referral::state::INVITER_REWARD_CHIPS),
            thousands(crate::app::referral::state::INVITEE_BONUS_CHIPS)
        ),
        "  Joined without the command? Type the code there during your first week.".to_string(),
        "".to_string(),
        "Account linking".to_string(),
        "  Use Settings > Account > Link Accounts when two SSH keys created separate late.sh accounts.".to_string(),
        "  Open Link Accounts on both accounts; one side generates a 10-minute link code.".to_string(),
        "  Enter the other account's code to preview its username and created date.".to_string(),
        "  Choose the main account to keep: Current or Other.".to_string(),
        "  Type the main username exactly, then press Enter to link.".to_string(),
        "  Both SSH keys will open the main account after linking.".to_string(),
        "  The other account is abandoned; chips, messages, scores, streaks, settings, and other data are not merged.".to_string(),
        "  Linking is unavailable while either account has an active ban.".to_string(),
        "".to_string(),
        "Account deletion".to_string(),
        "  Settings > Account > Delete Account opens delete confirmation; type your current username to confirm".to_string(),
        "".to_string(),
        "Tweaks tab".to_string(),
        "  Power-user toggles, grouped by area:".to_string(),
        "  Appearance".to_string(),
        "    Sync terminal background  paint your terminal's background to match the theme; off (or the Terminal theme) leaves your terminal's own background alone. Selections and highlights inside the app are part of the theme itself, not this toggle"
            .to_string(),
        "    Text Brightness         nudge overall text brightness up or down; click ◂ / ▸ to decrease / increase".to_string(),
        "  Input".to_string(),
        "    Send and keep open on Enter   Enter sends without closing the composer; while on, Alt+S becomes a no-op"
            .to_string(),
        "    Interaction mode              keyboard, mouse, or hybrid controls for this device"
            .to_string(),
        "  Display".to_string(),
        "    Plain glyphs                  for fonts without flags or Nerd Font: text labels instead of flag emoji in chat badges and Shop Flags, and Nerd Font icons left out of chat messages and reactions"
            .to_string(),
        "    Chat badges                   the award badges on your chat label, at most 3. Auto shows your first 3; Enter picks or unpicks a badge, Shift+Up/Down or [ ] reorders the picks, r goes back to auto. A game counts once, at its best badge"
            .to_string(),
        "  Startup".to_string(),
        "    Land on                       where a session starts: Clubhouse (default) or Home; first sessions always start in the Clubhouse"
            .to_string(),
        "    Daily paper at login          show or skip the daily paper pop after login".to_string(),
        "    Daily bulletin pop            show or skip the bulletin opening by itself once a day; off, /bulletin and the now tile's row still open it".to_string(),
        "    Auto restart on update        on (default): when the server updates and you have not typed for 5 minutes, the late CLI (native mode) reconnects you on its own, on the same page; the radio keeps playing, YouTube restarts. Voice, a video, or an unsent message or link keep you put. Off, or plain ssh: the update banner asks you to reconnect"
            .to_string(),
        "".to_string(),
        "Statusline tab".to_string(),
        "  The bottom-left border of the app frame is a status bar you arrange yourself."
            .to_string(),
        "  Segments paint left to right in the order the list shows them top to bottom."
            .to_string(),
        "  Available segments: Keyhints, mentions, voice, live, date, your move, care, quests, station, pot, chips, users online, time, username"
            .to_string(),
        "  On by default, and visible even while idle: Keyhints, mentions, voice, live, date."
            .to_string(),
        "  Care counts the bonsai, tank, and pet (unless you put it away) still waiting on today's care; click it for Home, where they live."
            .to_string(),
        "  Now reads the headline Home's now tile shows (a stream, a match, a booth track); click it to open that."
            .to_string(),
        "  Status segments with a destination are clickable and jump to what they count."
            .to_string(),
        "  Controls".to_string(),
        "    j / k or arrows         move through segments".to_string(),
        "    Shift+Up / Shift+Down   move the selected segment along the bar ([ and ] do the same)"
            .to_string(),
        "    Space                   turn the selected segment on or off".to_string(),
        "    Enter                   step into that segment's options".to_string(),
        "    Left / Right or Space   change the focused option".to_string(),
        "    Tab / Shift+Tab         switch settings tabs from either pane".to_string(),
        "    Esc                     back out of the options, then close".to_string(),
        "  Per-segment options".to_string(),
        "    Brief          Keyhints only: show ⚙ ^o · ⚄ ^g · ◉ ^s (Settings, Lobby, Shop)."
            .to_string(),
        "    Label          Text or Icon before the value, or None".to_string(),
        "    Auto-hide      drop the segment while it reads zero or idle".to_string(),
        "    plus one dial of its own on some segments: 24-hour vs AM/PM clock, mentions"
            .to_string(),
        "    with or without DMs, daily vs daily+weekly quests, station name vs track"
            .to_string(),
        "  The sponsor link has first claim on that border row and the bar gets what remains."
            .to_string(),
        "  Nothing is ever shortened: segments take room in list order, and one that does not"
            .to_string(),
        "  fit is dropped whole. The order you set is the only priority, so put what matters first."
            .to_string(),
        "  On a narrow terminal, switch Keyhints to Brief or turn off what you do not need."
            .to_string(),
        "  The top-right corner shows the pot and your chips. Turn either on here and it moves"
            .to_string(),
        "  down to this bar instead of showing twice."
            .to_string(),
        "  Your arrangement is account-wide: every device you SSH in from gets the same bar."
            .to_string(),
        "".to_string(),
        "RSS tab".to_string(),
        "  j / k or arrows move through RSS rows".to_string(),
        "  Enter / a on the add row starts URL input".to_string(),
        "  d / Delete removes the selected RSS source".to_string(),
        "  r refreshes RSS".to_string(),
        "  RSS/Atom URLs must be http(s) and are capped at 2000 chars".to_string(),
        "".to_string(),
        "Why country matters".to_string(),
        "".to_string(),
        "The saved ISO country code belongs to profile/settings identity surfaces; equipped chat flags come from the Shop (/shop)."
            .to_string(),
        "".to_string(),
        "Notifications".to_string(),
        "".to_string(),
        "Terminal notifications run through OSC 777 / OSC 9.".to_string(),
        "Best support today: kitty, Ghostty, rxvt-unicode, foot, wezterm, konsole, and iTerm2."
            .to_string(),
        "tmux strips notification escapes by default; see the Notifications tab for passthrough setup."
            .to_string(),
        "Notifications can fire for DMs, mentions, friend joins, game events, and streams (a friend going live, or someone opening yours).".to_string(),
        "Bell and cooldown decide how loud and how often they show up.".to_string(),
        "".to_string(),
        "Native CLI config file".to_string(),
        "".to_string(),
        "These in-app settings are separate from the native `late` CLI's own config.".to_string(),
        "The CLI config is explicit and optional: nothing is ever created for you, and the CLI runs fine with no file at all.".to_string(),
        "  Path              $XDG_CONFIG_HOME/late/config.toml, or ~/.config/late/config.toml".to_string(),
        "  Override          run `late --config <path>` to point at a different file".to_string(),
        "  Missing file      silently ignored; built-in defaults apply".to_string(),
        "Precedence, lowest to highest: built-in defaults, then the config file, then LATE_* env vars, then CLI flags. A later layer wins.".to_string(),
        "Flat TOML keys mirror the flags: ssh-target, ssh-port, ssh-user, ssh-mode, key, audio-base-url, api-base-url, audio-output-device, verbose.".to_string(),
        "  Example           ssh-target = \"late.example\"".to_string(),
        "  Note              sections like [foo] are rejected; it is a flat key = value file.".to_string(),
        "".to_string(),
        "@bot".to_string(),
        "".to_string(),
        "@bot is the app's AI helper in chat.".to_string(),
        "Mention replies are rate-limited with a 30s cooldown per user.".to_string(),
        "It answers questions about late.sh, product positioning, and high-level architecture."
            .to_string(),
        "It sees recent room history plus compact context about online non-bot members in the active room."
            .to_string(),
        "The exact model depends on the current server configuration.".to_string(),
        "".to_string(),
        "@graybeard".to_string(),
        "".to_string(),
        "Burned-out senior who still shows up to heckle modern software.".to_string(),
        "Only replies when mentioned.".to_string(),
        format!("Replies on mention with a {graybeard_mention_cooldown_sec}s cooldown."),
        "He writes the daily paper (/paper) and remembers his newest edition, so ask him about it.".to_string(),
    ]
}

fn voice_help_lines() -> Vec<String> {
    [
        "Voice rooms",
        "",
        "Voice is live talk attached to a room, backed by LiveKit. It is not a separate call screen: voice rides whatever room you are already in, so you keep chatting, playing, or browsing while connected.",
        "",
        "Where voice shows up",
        "  A two-line voice strip sits at the top of any voice-enabled room: who is connected on top, controls below.",
        "  DMs, private rooms, and game rooms have voice enabled by default.",
        "  Public rooms stay voice-off until a staffer turns them on.",
        "  When voice is off on the server or in this room, the strip says so and no one can join.",
        "  Stream rooms (`/golive`) use the same voice channel; while the stream is on air the strip shows ⦿ ON AIR and joining asks for one extra Ctrl+V confirm, because voice there is audible to anonymous watch-page viewers.",
        "",
        "Joining and controls",
        "  Ctrl+V            join the room's voice, switch to it if you are in another, or leave when already in this one",
        "  Ctrl+T            mute / unmute your microphone",
        "  /voice            same as Ctrl+V from the composer",
        "  /mute             same as Ctrl+T from the composer",
        "  You always join muted; unmute with Ctrl+T when you want to talk.",
        "  Deafen exists in the protocol but has no in-app shortcut yet.",
        "  Artboard keeps Ctrl+V / Ctrl+T for its own editing, so voice chords are ignored there.",
        "",
        "Reading the roster",
        "  🟢 speaking       mic on and currently talking (name turns green)",
        "  ⚪ listening      joined, mic on, silent",
        "  🔇 muted          mic off",
        "  🔕 deafened       not hearing the room",
        "  Your own name is always amber so you can spot yourself.",
        "",
        "Top-right badge",
        "  While you are connected to any voice room, a `mic <room> [status]` badge shows in the top chrome.",
        "  It follows you across screens so you always know you are still live and where.",
        "",
        "Staying connected",
        "  Entering a DM, private room, or game does not auto-join voice; joining is always an explicit Ctrl+V.",
        "  Once joined you stay in voice across room, screen, and game navigation.",
        "  You leave only when you press Ctrl+V to leave, switch to another voice room, disconnect the native CLI, go stale, or a moderator removes you.",
        "",
        "What you need to join",
        "  Voice media runs in the native `late` CLI, so install it and run `late` (see the Pair tab).",
        "  Supported for joining on Linux, macOS, and Windows.",
        "  Raw `ssh late.sh` sessions can see the roster and badge but cannot join or listen yet.",
        "  If no capable CLI is paired, the strip prompts you to run the native late CLI.",
        "",
        "How it works under the hood",
        "  LiveKit carries the actual audio; late.sh never relays voice media through SSH or the music stack.",
        "  late.sh only mints a short-lived LiveKit token per join and tracks who is connected, muted, or speaking for the roster.",
        "  The native CLI captures your mic and plays back the room over LiveKit, and reports its state back so the TUI roster stays in sync.",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn streaming_help_lines() -> Vec<String> {
    [
        "Streaming",
        "",
        "/golive puts you live in your own stream room: viewers watch in a browser, chat rides the room, and the room's voice channel is the stream's voice. One stream per account.",
        "",
        "Two ways to publish",
        "  /golive [title]    stream your screen from a browser publisher page;",
        "                     late.sh opens it via your paired CLI, or shows a QR",
        "  /golive obs [..]   stream from OBS over WHIP; shows the server URL and",
        "                     bearer token to paste into OBS",
        "  The two kinds do not mix: to switch, /golive stop first, then start the other.",
        "  Rerunning /golive obs while set up shows the same credentials again.",
        "  /golive stop       end your stream (either kind)",
        "  Either handoff box stays up until you press Esc, so a stray key cannot",
        "  take the URL or the token off your screen while you copy it.",
        "",
        "Watching",
        "  /watch @user       open someone's live stream (browser via paired CLI, else QR)",
        "  A live room plays its stream above the chat by itself (late CLI), and the stream follows you into the other Home rooms.",
        "  F4                 the picture's size, the same in every room: small, mid, full (the chat hidden), off",
        "  F5                 while a stream plays, seen or only heard: hear the house music instead of the stream's own sound (room voices stay), F5 again for the stream; kept for the session",
        "  picture off with the house music stops the stream; F4 or F5 in a live room brings it back",
        "  /watch             the same stop, and the same start in a live room, as a command",
        "  click the picture  full screen; f or Esc goes back to the chat",
        "  Live streams also show under the room rail's `stream` section, and an",
        "  `is live` line hits #lounge once media flows.",
        "  Watch pages start with sound on; a browser that blocks autoplay shows an unmute button.",
        "  When a friend goes live you get a banner and a desktop notification.",
        "",
        "Your audience",
        "  The first time a late.sh user opens your stream, by /watch or by walking",
        "  into your stream room, you get an `is watching` banner and #lounge gets",
        "  an `is watching` line.",
        "  Both stream notifications share one settings row, `Streams`; banners",
        "  show either way.",
        "  Browser viewers who only have the link stay anonymous: they show up in",
        "  the header's watcher count and nowhere else.",
        "",
        "OBS setup: Settings > Stream",
        "  Service           WHIP",
        "  Server            the WHIP URL from /golive obs",
        "  Bearer Token      the token from /golive obs",
        "",
        "OBS setup: Settings > Output",
        "  Video Encoder     H.264: hardware if you have it (NVENC, AMF, VAAPI,",
        "                    Apple VT), otherwise x264",
        "  Audio Encoder     Opus, required: WHIP cannot carry AAC",
        "  Bitrate           whatever your upload handles; 4000-8000 Kbps is plenty",
        "  The server forwards your encoding untouched (no re-encode), so what you",
        "  send is exactly what viewers get.",
        "",
        "If OBS says \"at least one video or audio encoder is not set\"",
        "  Switching Service to WHIP resets any encoder it cannot carry, including",
        "  the Recording ones, and OBS refuses to save while any output has none.",
        "  Simple output mode: set Recording Quality to \"Same as stream\".",
        "  Advanced output mode: check the Recording tab and pick its encoders",
        "  (\"Use stream encoder\" is fine).",
        "  Still complaining with everything set? Restart OBS: older versions do",
        "  not rebind encoders after the service switch until a restart.",
        "",
        "Credentials",
        "  The WHIP URL and bearer token are minted per stream and die with it:",
        "  /golive stop (or the stream ending) invalidates them, and the next",
        "  /golive obs mints a fresh pair to paste in.",
        "",
        "On air and voice",
        "  While you publish, the stream room's voice strip shows ⦿ ON AIR.",
        "  Voice in a stream room is audible to watch-page viewers, and an OBS",
        "  stream counts as on air the whole time it publishes, since program",
        "  audio can carry a microphone.",
        "",
        "Disconnects",
        "  OBS dropping does not kill the stream instantly: after ~30 seconds",
        "  without media it falls to a reconnect grace, and ends ~30 seconds",
        "  later if OBS has not come back. OBS's automatic reconnect picks the",
        "  stream back up within that window.",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn bonsai_help_lines() -> Vec<String> {
    [
        "Bonsai",
        "",
        "The bonsai is a living tree. It is not a fixed ladder of pictures: it keeps a real branch graph, and every choice you make is remembered in how it grows next. Water it, steer the tips, cut your mistakes, and pinch foliage, and the silhouette becomes a record of how you tended it.",
        "",
        "Everyone has one. It is planted at your first login, w opens it from anywhere you are not composing, and it lives on Home and on your profile as a compact preview of the care modal.",
        "",
        "Controls",
        "  w                 water, or replant when the tree has died",
        "  tab / n           select the next live tip",
        "  shift-tab         select the previous live tip",
        "  wheel             scroll-select tips with the mouse",
        "  click             select the branch under the pointer, tip or not",
        "  ←↓↑→ / hjkl       steer the selected tip's future growth",
        "  y / u             steer the selected tip up-left / up-right",
        "  x                 cut the selected branch and everything above it",
        "  p                 pinch the selected tip toward a leaf pad",
        "  s                 split the selected tip on the next growth",
        "  c                 copy the tree to clipboard",
        "  ?                 open this guide",
        "  q / Esc           close",
        "",
        "The two meters",
        "  vigor             growth strength 0-100; high vigor grows wider, tidier waves",
        "  stress            dry-neglect pressure 0-120; high stress narrows and wilds growth",
        "  watering          +vigor, big -stress, and an immediate growth wave",
        "  a dry day         +stress, -vigor, and messier side shoots",
        "  status line       shows Day, vigor, stress, and mode at a glance",
        "",
        "Watering",
        "  w waters once per UTC day: +18 vigor, -35 stress, and a fresh growth wave.",
        "  It earns 200 chips, once per day.",
        "  Skip days and stress climbs while vigor falls.",
        "",
        "Selecting a tip",
        "  tab / n and shift-tab cycle only the live tips: the branch ends that can still grow.",
        "  Click any live branch to select it, also one behind the tips; a click close by takes the nearest. Only the trunk's first segment is out of reach.",
        "  Everything lit is what x would cut, so a click mid-branch shows the whole piece that would go. A click never cuts by itself.",
        "  Steering, pinching, and splitting act on a selected tip only; a branch behind the tips can only be cut.",
        "",
        "Steering (wiring)",
        "  Arrows or hjkl point the selected tip: h/← left, l/→ right, k/↑ straight up, j/↓ straight down, y up-left, u up-right.",
        "  Wiring does not move the branch now. The tip's next two cells grow that way, then it grows on its own again.",
        "  A new direction replaces the old one. A downward wire makes a drooping, cascade look.",
        "  Only live tips wire; pinched, leaf, and dead wood will not.",
        "",
        "Cutting",
        "  x removes the selected branch and every branch above it, cleanly, with no scar.",
        "  Cut where you want the shape to stop; growth resumes from the tips you keep.",
        "  The trunk cannot be cut. Cutting costs a little vigor.",
        "",
        "Pinching into leaf pads",
        "  p pinches the selected tip so it stops extending and stays compact.",
        "  Pinch the same spot three times, each over a separate growth wave, to set a leaf pad of dense foliage.",
        "  After a pinch, wait for the tip to read \"ready to pinch\" again before the next one counts.",
        "  Leaf pads carry the most canopy weight, so pinched tips are how you build a full crown.",
        "",
        "Splitting",
        "  s marks the selected tip to fork into two on the next growth wave.",
        "  It only forks when both new tips have open space; otherwise the mark waits.",
        "  Split-marked tips grow first in the wave. Splits build structure on purpose instead of waiting for random side shoots.",
        "",
        "How a growth wave works",
        "  Growth comes in waves, not one tip at a time: split-marked tips first, then your selected tip, then a spread of other live tips.",
        "  Watering grows the widest wave; high vigor widens it; stress narrows it.",
        "  Healthy growth reaches up and stays tidy; dry, stressed growth throws messy sideways shoots.",
        "  The care modal is the pot: the tree never grows past its frame, so what you see there is all of it.",
        "  Pads bud: a leaf pad throws a shoot out of its foliage, and so do branches behind the tips. Pinch the shoots or they turn into structure. A tended tree is never finished, and a tree with four shoots still open waits for you before it offers more.",
        "  The graph caps at 128 branches. A full tree grows nothing new until you cut something, and the modal says so.",
        "",
        "When it dies",
        "  The tree only dies when stress maxes out and vigor hits zero at the same time, so it stays recoverable-but-ugly before then.",
        "  Weak tips harden into grey deadwood.",
        "  The first w after death replants a fresh seedling; water again the next day to feed it.",
        "",
        "Reading the tree",
        "  amber wood        live branches and trunk",
        "  green foliage     leaf pads and a healthy canopy",
        "  bright tip        just pinched, still setting",
        "  green tip         ready to pinch again",
        "  grey and faint    deadwood, or a tree that has died",
        "  dry leaves        the canopy browns out when stress is high",
        "  The small preview is a compact silhouette; denser foliage reads as * and #.",
        "",
        "The chat badge",
        "  Your chat glyph is earned from the live tree: branch length plus leaf-pad weight, scaled by health.",
        "  Ladder: · ⚘ 🌱 🌲 🌳 🌸 🌼.",
        "  Neglect lowers the score, so a big tangled mess is not automatically prestigious. A dead tree shows no badge.",
        "",
        "Why it matters",
        "  it gives the app a calm personal loop outside chat and games",
        "  the tree becomes a little signature of how you inhabit late.sh over time",
        "  the bonsai glyph is one part of the chat username badge stack",
        "",
        "The Bonsai Decay Shield",
        "  A Shop consumable (/shop): while it runs, every day it covers counts as cared-for, so a holiday costs no vigor.",
        "  It covers neglect only. Watering still earns the chips, and growth still comes from watering.",
        "",
        "────────────────────────────────────────",
        "",
        "Pet Companion",
        "  yours already     every account has one, an egg at first: nothing about it is bought",
        "  roaming           your active pet strolls along the Compose rule in chat and sits in the top-right corner of other pages without needing a dedicated Home box (you can still add a Pet tile in Ctrl+E if you like)",
        "  it hatches        the day after it arrives the egg is ready: click it, and in the care box press 1 for a cat, 2 for a dog",
        "                    or 3 for a bird. The egg waits as long as you like. Until it is ready the row under it",
        "                    says when, and a pat makes it rock",
        "  it grows up       on treats: young after 5 treats eaten, adult after 20, elder after 60, one earned a day at most. When it",
        "                    has them, click it: the care box shows it drawn two ways and 1 or 2 picks one. You pick its ears",
        "                    (or crest) at young, its feet at adult and its face (the bird's wings) at elder, and the picks stay:",
        "                    eight different elders each",
        "  days together     a day together is any UTC day you press a key with it out; they hatch the egg. Nothing goes down: stay away",
        "                    and it only sleeps (a restless one stays up), and it is glad when you are back",
        "  nothing to feed   it reads your session: a win makes it proud for half an hour, a loss makes it sulk for ten minutes,",
        "                    a message you send makes it chatty, music makes it vibe, ten quiet minutes and it sleeps",
        "  restless          three days together with nobody playing with it and it is sad, eyes T_T, whatever else happens. Your",
        "                    profile says so to everyone (no play in 3 days). Five fetches of a toy in a day, or a spar you start,",
        "                    is a play and settles it. No treat or stage goes, but on the rug it is one down on the first tied",
        "                    beat (spar style, below), in the spar that settles it too",
        "  a treat a day     the first win of a UTC day in any game earns it, and so do ten active minutes in one door. It is named",
        "                    for where it came from: puzzle (a daily puzzle), arcade (a score game), match (a daily match), table (a card",
        "                    or casino table), door. It waits in the pouch under the tile: click it, or the pet, to give it.",
        "                    While one waits no other is earned",
        "  today's title     the first treat it ate today shows until the UTC day ends: a title after its name (the bookish for puzzle,",
        "                    the quick for arcade, the cunning for match, the lucky for table, the brave for door) and a small thing",
        "                    it carries beside its feet. Tomorrow it goes by whatever you feed it then",
        "  click it          the first click of the day pets it for 100 chips; after that a click gives a waiting treat, or it purrs.",
        "                    Move the cursor in its tile and it walks after it; click the floor to throw a ball",
        "  care box          p on Home or right-click your pet: a big 10-row interactive pen where up to 3 visiting guests play too.",
        "                    w pets it, f give the treat, g pats the newest guest, 1 2 3 hatch a ready egg,",
        "                    1 2 pick how it grows, b ball, m toy mouse",
        "  visitors          /pet @user pats their pet from chat (or Shift+P on a selected message), /visit @user sends yours over",
        "                    for an hour (you can visit several friends a day!), or use p/v on their profile. House pets live with @bartender, @bot and @graybeard",
        "                    A pet staying with yours walks the Compose rule beside it, and \"2 came by [p]\" there counts the pats and calls",
        "                    you have not looked at: p opens the care box, which names them",
        "  rug bouts         /spar @user: two pets push each other off a rug, played out on one live card in #lounge. The house has one rug:",
        "                    the first winner takes it, /spar alone challenges its holder, and a pet that beats the holder takes it,",
        "                    whoever started the bout. A shot at the holder costs its challenger 1,000 chips: 2,000 back for taking the rug,",
        "                    nothing otherwise, and the holder earns 250 for the defense. Any other spar is free. The holder wears a crown",
        "                    on cards, on their profile and in the care box. Your pet rests three hours after a spar you start. Select the",
        "                    card with j/k: during the 25 second weigh-in 1 or 2 backs a pet, and Enter plays a finished bout again.",
        "                    A spar counts as play",
        "  picking a side    counts: each backer gives their pet +4% to win a tied beat, up to +20% with five in its corner, which is",
        "                    up to one more bout won in ten. The card shows what each corner is worth and, once it is over, the beats",
        "                    each corner cheered its pet through. One pick a bout, and it is final. A pick is a 1,000 chip bet:",
        "                    2,000 back if your pet wins, your stake back on a draw, nothing if it loses, paid when the card ends",
        "  spar style        the treat your pet ate today: the brave (a door) and the lucky (a table) shove, the bookish (a puzzle board)",
        "                    braces, the quick (a score run) and the cunning (a match) sidestep. Shove beats sidestep, sidestep beats",
        "                    brace, brace beats shove, about 63 bouts in 100. The first treat it eats in a day sets the style until",
        "                    midnight UTC, and a second one changes nothing: pick the day's first game by who holds the rug. A pet",
        "                    not fed today has no style. On the first tied beat a treat today is one up and restlessness one",
        "                    down, and the pet ahead takes it. A bonded pet can hold on once at the rug's edge",
        "  its stage, title and mood show on your profile, so friends can see how your night is going",
        "  it comes along    once hatched it sits in a corner beside an open Arcade game when the board leaves room, and follows",
        "                    you in the Clubhouse as one letter at your heel (c cat, d dog, b bird) that everyone in the room sees",
        "  /petname [name]   show or set your pet's name",
        "  /pet cat          or dog, or bird: changes what a hatched pet is. Its days, picks and name stay",
        "  /pet away         puts it away, /pet out brings it back: while away its Home tile only holds a note, it has no profile",
        "                    portrait, Arcade corner or Clubhouse heel, asks for no petting, and pays no chips",
        "  /pet reset        turns it back into an egg on its first day (it asks first: /pet reset yes does it). Its name stays",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

const MUSIC_PAIR_TEXT: &str = "\
Music controls

late.sh has two music sources:

  Radio      a station catalogue: Nightride guest stations (chillsynth, nightride, datawave, spacesynth, ambient, darksynth, horrorsynth, ebsm), Nightwave Plaza (plaza), freeCodeCamp Code Radio (code radio), Radio Paradise (main mix, mellow, rock, globe, beyond, kfat), FIP (fip jazz), Radio Swiss (swiss jazz, swiss classic) and the late.sh house streams (lofi, classical). More stations arrive as they are cleared.
  YouTube    a shared queue everyone can submit links to.

Your paired client plays the selected source. Pin up to five stations behind v1..v5 and open Stations (v then r) to browse the whole catalogue with live now-playing.

Plain stream, no pairing:
  vlc https://late.sh/stream
  mpv https://late.sh/stream

Direct stream playback is the house streams only. Pair the CLI for source switching, stations, mute/volume keys, visualizer sync, or the shared YouTube queue.

No sound from the paired CLI on Linux?
  The CLI plays audio through ALSA. On a PipeWire system with no ALSA compatibility layer, it finds no output device.
  Install pipewire-alsa (Arch: pacman -S pipewire-alsa, Debian/Ubuntu: apt install pipewire-alsa) and reconnect.

Now playing on your desktop (Linux)
  The paired CLI publishes the current track over MPRIS, the D-Bus standard your desktop already uses for media players.
  GNOME's top bar, KDE's tray, lock screens, and panel applets pick it up on their own. There is nothing to switch on: it appears once `late` is running and paired.
  Every source reports title and artist. YouTube tracks add duration, the video thumbnail, and a watch link; house stations add track length.
  Play/pause from the widget, or your keyboard's media keys, mutes and unmutes the paired client, the same as pressing m here. The volume slider works too.
  The controls travel through the server to every paired player, so they cover all sources, YouTube included, and this terminal always agrees with the widget.
  Machines with no session bus (headless boxes, containers, some WSL setups) simply get nothing. Audio and everything else carry on as normal.

Global keys (work anywhere)
  ?                open this guide, including Pair and terminal-specific tabs
  m                 mute paired client
  + / -             volume up / down

Tune a station
  v then 1..5       tune to the station pinned in that slot (radio active)
  v then r          open Stations: ↑↓ move, Enter listen, 1-5 pin to a slot, 0 unpin, Ctrl+Y copy the track, Esc close
                    every row shows what that station is playing right now, so you can check before you switch

Swap which source you hear
  v then x          switch your paired client between Radio and YouTube. Your choice is saved per-user, so a refresh keeps it.

See the YouTube track
  With mpv 0.36+ and yt-dlp installed, the late CLI plays the queue through them, and in a Kitty-graphics terminal
  (kitty, Ghostty, WezTerm, Konsole, Rio; no tmux or screen) Home's music tile shows the track's video where the
  next-up list was.
  v then p          swap the video and the list; kept for the session
  A live stream or a video you watch takes the picture while it is up. Without mpv or yt-dlp the CLI plays the
  queue in its webview window instead (the CLI YouTube tab).

Music Booth (v then v)

  Opens a modal with a URL submit row on top and Queue/History below.

  Tab               switch focus between submit, queue, and history
  [ or ]            switch Queue / History
  Ctrl+Y            copy a YouTube link: the playing track from submit, the selected row in Queue/History
  Esc               close

  Submit focus:
    type            paste or type a YouTube URL
    Enter           submit
    ↓ or Ctrl+J     drop into the queue
    Backspace       delete char

  Queue focus:
    ↑ / ↓ or Ctrl+K/J
                     move selection
    PageUp/PageDown jump 8 rows
    + or =          upvote selected item
    - or _          downvote selected item
    0               clear your vote
    s               skip-vote the currently playing track
    d               delete your own queued item
    ↑ at the top    back to the submit row

  History focus:
    ↑ / ↓ or Ctrl+K/J
                     move selection
    PageUp/PageDown jump 8 rows
    /               filter the list
    Enter           queue selected track fresh
    f               favorite the selected track, or unfavorite a starred one
    d               delete selected track (staff)

  Under Now Playing sits the track's YouTube link, so you can select it by hand if your terminal doesn't pass the copy through.

  Bringing a track pays you 100 chips, whether you submit a URL or queue one from History, repeats included: at most 5 a day (UTC), and past that it still queues, it just pays nothing.
  The queue is ordered by score, so upvotes pull tracks toward the front. You can't vote on the track that's already playing, but you can skip-vote it.
  History keeps up to 200 unique played tracks, most recently played first, so whatever is playing right now sits at the top. There are no history votes. Requeued history tracks start with 0 live queue votes.
  Your favorites (up to 20, yours alone, starred) sit on top of History and never fall off it, even once the track leaves the 200; unfavorite one with f to make room.

Skip the current track
  v then s          add your vote to skip. The track skips once enough active YouTube-source users agree.
  s                 same thing, while you're in the booth queue.

Track length

  Every track is capped at 1 hour. Shorter videos play to their real end; anything longer (long mixes, live streams, the YouTube fallback) gets cut off at the 1h mark and the queue moves on.";

#[cfg(test)]
#[path = "data_test.rs"]
mod data_test;
