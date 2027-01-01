use late_core::models::field::FieldGame;
use uuid::Uuid;

use crate::app::activity::event::{
    ActivityEvent, ActivityGame, ClearedField, FieldClearedStory, FieldOpenedStory,
};
use crate::app::activity::filter::*;
use crate::app::chat::headline::Headline;

#[test]
fn lounge_includes_rented_badges_and_titles() {
    use late_core::models::rental::{RENTAL_DAY_SECS, RENTAL_MONTH_SECS};

    let badge = ActivityEvent::badge_rented(Uuid::nil(), "mira", "🐱", RENTAL_DAY_SECS);
    assert!(lounge_includes(&badge));
    assert_eq!(badge.action, "rented 🐱 (24h)");

    let title =
        ActivityEvent::title_applied(Uuid::nil(), "mira", "the night clerk", RENTAL_MONTH_SECS);
    assert!(lounge_includes(&title));
    assert_eq!(title.action, "is now the night clerk (30d)");
    // Feed bodies never carry an @.
    assert!(!badge.action.contains('@') && !title.action.contains('@'));
}

#[test]
fn lounge_includes_username_effects() {
    use late_core::models::rental::{RENTAL_DAY_SECS, RENTAL_MONTH_SECS};
    use late_core::models::username_effect::{GlowColor, UsernameEffect};

    let event = ActivityEvent::username_effect_applied(
        Uuid::nil(),
        "user",
        UsernameEffect::Glow(GlowColor::Gold),
        RENTAL_DAY_SECS,
    );

    assert!(lounge_includes(&event));
    assert_eq!(event.action, "is glowing (24h)");

    // The month tier announces its own window rather than the day tier's.
    let month = ActivityEvent::username_effect_applied(
        Uuid::nil(),
        "user",
        UsernameEffect::Shimmer,
        RENTAL_MONTH_SECS,
    );

    assert!(lounge_includes(&month));
    assert_eq!(month.action, "is shimmering (30d)");
}

#[test]
fn lounge_includes_stream_viewers() {
    let event = ActivityEvent::watching_stream(Uuid::nil(), "bob", "mat".to_string());

    assert!(lounge_includes(&event));
    assert_eq!(event.action, "is watching mat's stream");
}

/// The threshold line ships, it names only the author, it points at the room,
/// and it carries no `@` (feed bodies run through the mention pipeline).
#[test]
fn lounge_includes_the_gild_threshold_line() {
    use late_core::models::chat_message_gild::GILD_FEED_THRESHOLD;

    let event = ActivityEvent::message_gilded(
        Uuid::nil(),
        "mira",
        Uuid::nil(),
        GILD_FEED_THRESHOLD,
        Some("lounge".to_string()),
    );
    assert!(lounge_includes(&event));
    assert_eq!(event.action, "got a message gilded 3 times in #lounge");
    assert!(!event.action.contains('@'));

    // A room with no slug still posts; it just cannot say where.
    let roomless = ActivityEvent::message_gilded(Uuid::nil(), "mira", Uuid::nil(), 3, None);
    assert_eq!(roomless.action, "got a message gilded 3 times");
}

/// A ticker-only event stays out of chat history: it never headlines.
#[test]
fn lounge_headline_skips_ticker_only_events() {
    let joined = ActivityEvent::joined(Uuid::nil(), "tom");
    assert!(lounge_includes(&joined));
    assert_eq!(lounge_headline(&joined), None);
}

/// A roguelike won headlines as well as tickers: a real #lounge row naming
/// the winner in the event's own words, for the bulletin to list a day
/// later. Every other win, the other doors' endings included, stays the
/// ticker's.
#[test]
fn lounge_headlines_a_roguelike_win_and_no_other_win() {
    let roguelikes = [
        (
            ActivityGame::Dcss,
            None,
            "\u{1F3C6} @mat escaped DCSS with the Orb of Zot.",
        ),
        (
            ActivityGame::Nethack,
            None,
            "\u{1F3C6} @mat conquered NetHack.",
        ),
        (
            ActivityGame::Brogue,
            None,
            "\u{1F3C6} @mat conquered Brogue.",
        ),
        (
            ActivityGame::Brogue,
            Some("mastery".to_string()),
            "\u{1F3C6} @mat conquered Brogue (mastery).",
        ),
    ];
    for (game, detail, body) in roguelikes {
        let won = ActivityEvent::game_won(Uuid::nil(), "mat", game, detail, None);
        assert!(lounge_includes(&won), "{game:?}");
        assert_eq!(
            lounge_headline(&won),
            Some((Headline::RoguelikeWin, body.to_string())),
            "{game:?}"
        );
    }

    for game in [
        ActivityGame::GreenDragon,
        ActivityGame::Darkroom,
        ActivityGame::Chess,
        ActivityGame::Sudoku,
    ] {
        let won = ActivityEvent::game_won(Uuid::nil(), "mat", game, None, None);
        assert!(lounge_includes(&won), "{game:?}");
        assert_eq!(lounge_headline(&won), None, "{game:?}");
    }
}

/// The pot's one line. The draw names the winner and the odds and also
/// headlines (a real #lounge row, so a winner who was offline reads it on
/// return).
#[test]
fn lounge_includes_the_pots_draw_line() {
    let pot_id = Uuid::nil();
    let drawn = ActivityEvent::pot_drawn(Uuid::nil(), "mira", pot_id, 67_360, 3, 312);
    assert!(lounge_includes(&drawn));
    assert_eq!(
        drawn.action,
        "won 67,360 chips from the pot on 3 of 312 tickets"
    );
    assert_eq!(
        lounge_headline(&drawn),
        Some((
            Headline::PotDrawn,
            "\u{1F3B0} @mira won the pot: 67,360 chips on 3 of 312 tickets.".to_string()
        ))
    );

    // Feed bodies never carry an @.
    assert!(!drawn.action.contains('@'));
}

/// A cleared field board is the one field line #lounge gets, a real row
/// naming whoever opened the last cell.
#[test]
fn lounge_includes_the_fields_cleared_board_line() {
    let story = FieldClearedStory {
        board_id: Uuid::nil(),
        number: 7,
        field: ClearedField::Minefield,
        took: "6d 4h".to_string(),
        hands: 31,
        cells: 1140,
        craters: 12,
        top: vec![
            ("kira".to_string(), 212),
            ("mo".to_string(), 140),
            ("eggy".to_string(), 96),
        ],
        paid: 18,
        reward_opens: 6,
        reward_chips: 1_000,
        next: vec![FieldGame::Quilt, FieldGame::Mural],
        vote_closes_at: chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2026, 12, 4, 20, 0, 0)
            .unwrap(),
    };
    let cleared = ActivityEvent::field_cleared(Uuid::nil(), "mira", story.clone());
    assert!(lounge_includes(&cleared));
    assert_eq!(
        cleared.action,
        "opened the last cell of minefield board 7, cleared by 31 hands"
    );
    assert_eq!(
        lounge_headline(&cleared),
        Some((
            Headline::FieldCleared,
            "\u{1F6A9} Minefield cleared in 6d 4h! 31 players opened 1,140 cells and hit 12 \
             mines.\n\
             Most opens: @kira 212, @mo 140, @eggy 96. @mira opened the last cell.\n\
             18 players made 6 or more moves and get 1,000 chips each. What's next: the Quilt or \
             the Mural? Press 2 for the Arcade and vote, it closes Friday at 20:00 UTC."
                .to_string()
        ))
    );
    assert!(!cleared.action.contains('@'));

    // A board one hand finished alone, short of a share.
    let alone = ActivityEvent::field_cleared(
        Uuid::nil(),
        "mira",
        FieldClearedStory {
            hands: 1,
            craters: 1,
            top: vec![("mira".to_string(), 1140)],
            paid: 0,
            ..story.clone()
        },
    );
    assert_eq!(
        lounge_headline(&alone),
        Some((
            Headline::FieldCleared,
            "\u{1F6A9} Minefield cleared in 6d 4h! 1 player opened 1,140 cells and hit 1 mine.\n\
             Most opens: @mira 1,140. @mira opened the last cell.\n\
             Nobody made 6 moves on it, so no chips this time. What's next: the Quilt or the \
             Mural? Press 2 for the Arcade and vote, it closes Friday at 20:00 UTC."
                .to_string()
        ))
    );
}

/// A mural's headline says what the picture was on its first line, and
/// the ticker line says it too.
#[test]
fn lounge_is_told_what_a_finished_mural_turned_out_to_be() {
    let cleared = ActivityEvent::field_cleared(
        Uuid::nil(),
        "mira",
        FieldClearedStory {
            board_id: Uuid::nil(),
            number: 8,
            field: ClearedField::Mural {
                title: "cat in the window".to_string(),
            },
            took: "6d 4h".to_string(),
            hands: 31,
            cells: 1_073,
            craters: 1,
            top: vec![("kira".to_string(), 90)],
            paid: 18,
            reward_opens: 6,
            reward_chips: 1_000,
            next: vec![FieldGame::Minefield],
            vote_closes_at: chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2026, 12, 4, 20, 0, 0)
                .unwrap(),
        },
    );
    assert_eq!(
        cleared.action,
        "filled the last cell of the mural, 31 hands' work: cat in the window"
    );
    assert_eq!(
        lounge_headline(&cleared),
        Some((
            Headline::FieldCleared,
            "\u{1F9E9} The mural is done, and it's: cat in the window! 31 players filled 1,073 \
             cells in 6d 4h with 1 mistake.\n\
             Most cells: @kira 90. @mira filled the last cell.\n\
             18 players made 6 or more moves and get 1,000 chips each. Next up is the \
             Minefield, it opens Friday at 20:00 UTC."
                .to_string()
        ))
    );

    let opened = ActivityEvent::field_opened(FieldOpenedStory {
        board_id: Uuid::nil(),
        number: 8,
        game: FieldGame::Mural,
        daily_opens: 10,
        reward_opens: 6,
        reward_chips: 1_000,
    });
    assert_eq!(opened.username, "mural");
    assert_eq!(
        lounge_headline(&opened),
        Some((
            Headline::FieldOpened,
            "\u{1F9E9} A new mural is open, and nobody knows what it is.\n\
             It's a hidden picture in nonograms, and we all fill it in together. You get 10 moves \
             a day. Make 6 or more before it's done and you get 1,000 chips. Press 2 for the \
             Arcade to play."
                .to_string()
        ))
    );
}

/// A field board opening is the call to join it: a real row from the
/// house, with the rules and the pay a newcomer needs.
#[test]
fn lounge_includes_a_field_board_opening_as_an_invitation() {
    let opened = ActivityEvent::field_opened(FieldOpenedStory {
        board_id: Uuid::nil(),
        number: 8,
        game: FieldGame::Minefield,
        daily_opens: 5,
        reward_opens: 6,
        reward_chips: 1_000,
    });
    assert!(lounge_includes(&opened));
    assert_eq!(opened.user_id, None, "the opening is the house's");
    assert_eq!(opened.username, "minefield");
    assert_eq!(opened.action, "board 8 is open in the Arcade");
    assert_eq!(
        lounge_headline(&opened),
        Some((
            Headline::FieldOpened,
            "\u{1F6A9} A new minefield is open.\n\
             Minesweeper on a huge board, and we all clear it together. You get 5 moves a day. \
             Make 6 or more before it's done and you get 1,000 chips. Press 2 for the Arcade to \
             play."
                .to_string()
        ))
    );
    // Feed bodies never carry an @.
    assert!(!opened.action.contains('@'));
}

/// Going live headlines too: a real #lounge row with the streamer as an
/// @mention, the title the ticker line already made mention-safe, and the
/// watch URL, so someone who missed the ticker can still walk in.
#[test]
fn lounge_headlines_a_stream_going_live_with_the_title_and_the_watch_url() {
    let url = "https://late.sh/live/abc".to_string();
    let titled = ActivityEvent::went_live(
        Uuid::nil(),
        "mat",
        Some("refactoring the render loop with @mira".to_string()),
        url.clone(),
    );
    assert!(lounge_includes(&titled));
    assert_eq!(
        lounge_headline(&titled),
        Some((
            Headline::WentLive,
            "\u{1F4FA} @mat is live: refactoring the render loop with mira.\nhttps://late.sh/live/abc"
                .to_string()
        ))
    );

    let untitled = ActivityEvent::went_live(Uuid::nil(), "mat", None, url);
    assert_eq!(
        lounge_headline(&untitled),
        Some((
            Headline::WentLive,
            "\u{1F4FA} @mat is live.\nhttps://late.sh/live/abc".to_string()
        ))
    );
}
