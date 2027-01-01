use crate::app::common::text_layout;

use super::*;
use chrono::Utc;
use late_core::models::chat_room::ChatRoom;
use std::{
    collections::{HashMap, HashSet},
    sync::OnceLock,
};

#[test]
fn short_user_id_returns_first_eight_chars() {
    let id = Uuid::parse_str("01234567-89ab-cdef-0123-456789abcdef").unwrap();
    assert_eq!(short_user_id(id), "01234567");
}

#[test]
fn short_user_id_handles_nil() {
    assert_eq!(short_user_id(Uuid::nil()), "00000000");
}

#[test]
fn is_bot_author_matches_all_ghost_users() {
    assert!(is_bot_author("bot"));
    assert!(is_bot_author("graybeard"));
    assert!(is_bot_author("bartender"));
    assert!(is_bot_author(" Bartender "));
    assert!(!is_bot_author("mat"));
}

#[test]
fn poll_row_widths_uses_full_label_when_space_allows() {
    let (label_width, bar_width) = poll_row_widths(64, 7, 100);

    assert_eq!(label_width, 64);
    assert_eq!(bar_width, 21);
}

#[test]
fn poll_row_widths_keeps_long_labels_beyond_old_cap() {
    let (label_width, bar_width) = poll_row_widths(80, 7, 100);

    assert_eq!(label_width, 80);
    assert_eq!(bar_width, 5);
}

#[test]
fn poll_row_widths_shrinks_labels_only_when_row_is_full() {
    let (label_width, bar_width) = poll_row_widths(80, 7, 60);

    assert_eq!(label_width, 44);
    assert_eq!(bar_width, 1);
}

#[test]
fn poll_title_shows_who_started_it() {
    let (question, byline) = poll_title_parts("Which editor wins?", Some("mat"), 12, 80);

    assert_eq!(question, "Which editor wins?");
    assert_eq!(byline, " · @mat");
}

#[test]
fn poll_title_drops_the_byline_before_it_eats_the_question() {
    // Narrow strip: the question has to survive, the attribution does not.
    let (question, byline) = poll_title_parts("Which editor wins?", Some("mat"), 12, 34);

    assert_eq!(byline, "");
    // The whole 12-cell budget goes to the question once the byline is gone.
    assert_eq!(question, "Which edito…");
}

#[test]
fn poll_title_without_an_author_reads_as_it_always_did() {
    let (question, byline) = poll_title_parts("Which editor wins?", None, 12, 80);

    assert_eq!(question, "Which editor wins?");
    assert_eq!(byline, "");
}

#[test]
fn author_badge_suffix_keeps_badges_compact() {
    assert_eq!(
        format_author_badge_suffix(&["mod", "dev"], None, None),
        " mod dev"
    );
    assert_eq!(
        format_author_badge_suffix(&["mod"], Some("🐱"), Some("bonsai")),
        " mod bonsai 🐱"
    );
    assert_eq!(format_author_badge_suffix(&[], Some("🐱"), None), " 🐱");
    assert_eq!(
        format_author_badge_suffix(&[], None, Some("bonsai")),
        " bonsai"
    );
    assert_eq!(format_author_badge_suffix(&[], None, None), "");
}

fn live_stream_view(watch_url: &str) -> crate::app::stream::registry::LiveStreamView {
    crate::app::stream::registry::LiveStreamView {
        user_id: Uuid::from_u128(7),
        username: "mat".to_string(),
        title: "hacking on late".to_string(),
        room_id: Uuid::from_u128(8),
        voice_channel_id: Uuid::from_u128(9),
        stream_id: "abc123".to_string(),
        live: true,
        went_live_at: None,
        watching: 3,
        watch_url: watch_url.to_string(),
    }
}

#[test]
fn stream_header_never_lets_the_watch_url_touch_the_right_edge() {
    let url = "https://late.sh/live/abc123";
    let width = 80;
    let line = stream_header_line(
        &live_stream_view(url),
        crate::app::video::state::StreamKeys::Unavailable,
        None,
        width,
    );
    let text: String = line
        .spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect();

    // Terminals detect links over the cell grid, so a URL flush against the
    // last column absorbs the pane border `│` and the `────` rule below it.
    assert_eq!(text_layout::width(text.as_str()), width);
    assert!(text.ends_with(&format!("{url} ")), "got {text:?}");
}

/// A session that can play the stream in its terminal is told what F4 and
/// F5 hold or do, ahead of the watch URL; in a row too tight for both it
/// keeps the keys, not the link. A pending stream has nothing to play.
#[test]
fn stream_header_says_what_the_keys_do_for_a_session_that_can_play() {
    use crate::app::video::state::{StreamKeys, StreamPicture};
    use crate::paired_clients::StreamSound;
    let url = "https://late.sh/live/abc123";
    let text = |stream: &crate::app::stream::registry::LiveStreamView, keys, picture, width| {
        stream_header_line(stream, keys, picture, width).to_string()
    };
    let stream = live_stream_view(url);

    // Nothing playing: the two keys are how it starts.
    let stopped = text(&stream, StreamKeys::Stopped, None, 120);
    assert!(
        stopped.ends_with(&format!("F4 watch · F5 listen · watch: {url} ")),
        "got {stopped:?}"
    );
    let tight = text(&stream, StreamKeys::Stopped, None, 50);
    assert!(tight.ends_with("F4 watch · F5 listen"), "got {tight:?}");
    // Too tight for both keys: F4's stays.
    let tighter = text(&stream, StreamKeys::Stopped, None, 26);
    assert!(tighter.ends_with("F4 watch"), "got {tighter:?}");
    assert!(!tight.contains("watch:"), "got {tight:?}");

    let mut pending = live_stream_view(url);
    pending.live = false;
    let waiting = text(&pending, StreamKeys::Stopped, None, 120);
    assert!(!waiting.contains("F4"), "got {waiting:?}");

    // Playing and seated in this pane, with a CLI that can switch the
    // sound: each key reads as the state it holds.
    let playing = |picture, sound, width| text(&stream, StreamKeys::Playing(sound), picture, width);
    let both = playing(Some(StreamPicture::Mid), Some(StreamSound::Stream), 60);
    assert!(
        both.ends_with("F4 picture: mid · F5 sound: stream"),
        "got {both:?}"
    );
    assert!(!both.contains("/watch"), "got {both:?}");
    let unseen = playing(Some(StreamPicture::Off), Some(StreamSound::Music), 60);
    assert!(
        unseen.ends_with("F4 picture: off · F5 sound: music"),
        "got {unseen:?}"
    );

    // Not seated here (a modal over the pane): the sound alone.
    let unseated = playing(None, Some(StreamSound::Music), 60);
    assert!(unseated.ends_with("F5 sound: music"), "got {unseated:?}");
    assert!(!unseated.contains("F4"), "got {unseated:?}");

    // A CLI with no F5 cannot stop a stream with the keys: it keeps the
    // command that does.
    let no_f5 = playing(Some(StreamPicture::Small), None, 60);
    assert!(
        no_f5.ends_with("F4 picture: small · /watch to stop"),
        "got {no_f5:?}"
    );

    // Too tight for both: F4's part where F5 goes, the command where
    // there is no F5.
    let tight = playing(Some(StreamPicture::Mid), Some(StreamSound::Stream), 40);
    assert!(tight.ends_with("F4 picture: mid"), "got {tight:?}");
    assert!(!tight.contains("F5"), "got {tight:?}");
    let tight_no_f5 = playing(Some(StreamPicture::Mid), None, 40);
    assert!(
        tight_no_f5.ends_with("/watch to stop"),
        "got {tight_no_f5:?}"
    );
    assert!(!tight_no_f5.contains("F4"), "got {tight_no_f5:?}");
}

#[test]
fn stream_header_drops_the_watch_url_when_the_row_is_too_tight() {
    let line = stream_header_line(
        &live_stream_view("https://late.sh/live/abc123"),
        crate::app::video::state::StreamKeys::Unavailable,
        None,
        30,
    );
    let text: String = line
        .spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect();

    assert!(!text.contains("watch:"), "got {text:?}");
}

#[test]
fn chat_composer_layout_keeps_one_blank_row_gap() {
    let area = Rect::new(0, 0, 80, 20);
    let (messages_area, composer_area) = split_chat_and_composer(area, 3);

    // Embedded chats draw no ticker, so the ticker's row goes to the
    // messages and only the breather stays.
    assert_eq!(composer_area.y, messages_area.y + messages_area.height + 1);
    assert_eq!(messages_area.height, 20 - 3 - 1);
}

#[test]
fn effective_chat_scroll_keeps_selected_message_off_top_edge() {
    let (scroll, overflow) = effective_chat_scroll(40, 10, Some((24, 25)), 0);
    assert_eq!(scroll, 8);
    assert_eq!(overflow, 0);
}

#[test]
fn effective_chat_scroll_keeps_selected_message_off_bottom_edge() {
    let (scroll, overflow) = effective_chat_scroll(40, 10, Some((29, 31)), 0);
    assert_eq!(scroll, 3);
    assert_eq!(overflow, 0);
}

#[test]
fn effective_chat_scroll_reports_overflow_for_a_message_taller_than_the_pane() {
    // 25 rows of message in a 10-row pane: the top pins at start - margin
    // (row 8), the pane shows rows 8..18, and rows 18..37 (message end 35
    // plus the 2-row margin) are left to walk through.
    let (scroll, overflow) = effective_chat_scroll(40, 10, Some((10, 35)), 0);
    assert_eq!(scroll, 40 - 18);
    assert_eq!(overflow, 19);
}

#[test]
fn effective_chat_scroll_offset_walks_a_tall_message_bottom_into_view() {
    let (base_scroll, overflow) = effective_chat_scroll(40, 10, Some((10, 35)), 0);
    // Each offset step reveals one more row below.
    let (scroll, _) = effective_chat_scroll(40, 10, Some((10, 35)), 5);
    assert_eq!(scroll, base_scroll - 5);
    // At full overflow the message's last row plus the margin is visible.
    let (scroll, _) = effective_chat_scroll(40, 10, Some((10, 35)), overflow);
    assert_eq!(40 - scroll, 35 + 2);
    // An offset past the overflow clamps rather than scrolling into the
    // messages below.
    let (clamped, _) = effective_chat_scroll(40, 10, Some((10, 35)), overflow + 50);
    assert_eq!(clamped, scroll);
}

#[test]
fn effective_chat_scroll_overflow_stops_at_the_newest_row() {
    // A tall message at the very tail: nothing below it, so the walk ends
    // exactly at the bottom of the loaded rows.
    let (_, overflow) = effective_chat_scroll(40, 10, Some((15, 40)), 0);
    let (scroll, _) = effective_chat_scroll(40, 10, Some((15, 40)), overflow);
    assert_eq!(scroll, 0);
}

#[test]
fn a_rented_title_renders_after_the_author_name_in_chat() {
    theme::set_current_by_id("late");

    let room_id = Uuid::from_u128(1);
    let current_user_id = Uuid::from_u128(2);
    let author_id = Uuid::from_u128(3);
    let created = Utc::now();
    let message = ChatMessage {
        id: Uuid::from_u128(10),
        created,
        updated: created,
        reply_to_message_id: None,
        reply_to_user_id: None,
        is_activity: false,
        pinned_until: None,
        room_id,
        user_id: author_id,
        body: "rain again".to_string(),
    };

    let usernames = HashMap::from([
        (current_user_id, "alice".to_string()),
        (author_id, "bob".to_string()),
    ]);
    let countries = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let ladder_marks: HashMap<Uuid, String> = HashMap::new();
    let chat_badges = HashMap::from([(author_id, "🐱".to_string())]);
    let friend_user_ids = HashSet::new();
    let live_user_ids = HashSet::new();
    let message_reactions = HashMap::new();
    let message_gilds = HashMap::new();
    let inline_images = HashMap::new();
    let profile_award_badges = HashMap::new();
    let drunk_levels = HashMap::new();
    let name_flair = HashMap::from([(
        author_id,
        crate::app::common::username_effect::ResolvedName {
            style: None,
            title: Some("the night clerk".to_string()),
            milestone: None,
        },
    )]);
    let away_user_ids = HashSet::new();
    let translations = HashMap::new();
    let translation_hidden = HashSet::new();
    let spoilers_revealed = HashSet::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let ctx = ChatRowsContext {
        versions: ChatRowsVersions::default(),
        current_user_id,
        live_user_ids: &live_user_ids,
        show_flag_fallback: false,
        usernames: &username_lookup,
        countries: &countries,
        friend_user_ids: &friend_user_ids,
        bonsai_glyphs: &bonsai_glyphs,
        ladder_marks: &ladder_marks,
        chat_badges: &chat_badges,
        profile_award_badges: &profile_award_badges,
        message_reactions: &message_reactions,
        message_gilds: &message_gilds,
        inline_images: &inline_images,
        news_cards: &HashMap::new(),
        news_pictures: &HashMap::new(),
        gallery_cards: &HashMap::new(),
        spar_cards: &HashMap::new(),
        artboard_gated: false,
        dividers: ChatDividers::default(),
        drunk_levels: &drunk_levels,
        name_flair: &name_flair,
        away_user_ids: &away_user_ids,
        name_flicker: None,
        translations: &translations,
        translation_hidden: &translation_hidden,
        spoilers_revealed: &spoilers_revealed,
        runner_looks: None,
    };

    let mut cache = ChatRowsCache::default();
    ensure_chat_rows_cache(&mut cache, vec![&message], 60, ctx);

    let rendered: Vec<String> = cache
        .all_rows
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect();

    // The title reads as an aside on the name and still lets the badge trail
    // the whole label.
    assert!(
        rendered
            .iter()
            .any(|row| row.contains("bob, the night clerk 🐱")),
        "no titled author header in {rendered:#?}"
    );
}

/// The ladder's marks are part of the name: one space after it, before the
/// rented title and the badge stack.
#[test]
fn the_ladder_marks_glue_to_the_name_ahead_of_the_title() {
    theme::set_current_by_id("late");

    let room_id = Uuid::from_u128(1);
    let current_user_id = Uuid::from_u128(2);
    let author_id = Uuid::from_u128(3);
    let created = Utc::now();
    let message = ChatMessage {
        id: Uuid::from_u128(10),
        created,
        updated: created,
        reply_to_message_id: None,
        reply_to_user_id: None,
        is_activity: false,
        pinned_until: None,
        room_id,
        user_id: author_id,
        body: "rain again".to_string(),
    };

    let usernames = HashMap::from([
        (current_user_id, "alice".to_string()),
        (author_id, "bob".to_string()),
    ]);
    let countries = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let ladder_marks = HashMap::from([(author_id, "☽ ✦".to_string())]);
    let chat_badges = HashMap::from([(author_id, "🐱".to_string())]);
    let friend_user_ids = HashSet::new();
    let live_user_ids = HashSet::new();
    let message_reactions = HashMap::new();
    let message_gilds = HashMap::new();
    let inline_images = HashMap::new();
    let profile_award_badges = HashMap::new();
    let drunk_levels = HashMap::new();
    let name_flair = HashMap::from([(
        author_id,
        crate::app::common::username_effect::ResolvedName {
            style: None,
            title: Some("the night clerk".to_string()),
            milestone: None,
        },
    )]);
    let away_user_ids = HashSet::new();
    let translations = HashMap::new();
    let translation_hidden = HashSet::new();
    let spoilers_revealed = HashSet::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let ctx = ChatRowsContext {
        versions: ChatRowsVersions::default(),
        current_user_id,
        live_user_ids: &live_user_ids,
        show_flag_fallback: false,
        usernames: &username_lookup,
        countries: &countries,
        friend_user_ids: &friend_user_ids,
        bonsai_glyphs: &bonsai_glyphs,
        ladder_marks: &ladder_marks,
        chat_badges: &chat_badges,
        profile_award_badges: &profile_award_badges,
        message_reactions: &message_reactions,
        message_gilds: &message_gilds,
        inline_images: &inline_images,
        news_cards: &HashMap::new(),
        news_pictures: &HashMap::new(),
        gallery_cards: &HashMap::new(),
        spar_cards: &HashMap::new(),
        artboard_gated: false,
        dividers: ChatDividers::default(),
        drunk_levels: &drunk_levels,
        name_flair: &name_flair,
        away_user_ids: &away_user_ids,
        name_flicker: None,
        translations: &translations,
        translation_hidden: &translation_hidden,
        spoilers_revealed: &spoilers_revealed,
        runner_looks: None,
    };

    let mut cache = ChatRowsCache::default();
    ensure_chat_rows_cache(&mut cache, vec![&message], 60, ctx);

    let rendered: Vec<String> = cache
        .all_rows
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect();

    // The moon and the star sit a space after the name, ahead of the title
    // and the badge stack.
    assert!(
        rendered
            .iter()
            .any(|row| row.contains("bob ☽ ✦, the night clerk 🐱")),
        "no marked author header in {rendered:#?}"
    );
}

/// A `/me` action shows only the bare username, with none of the author's
/// badges, marks, title, presence tags or drunk label; the same author's
/// normal message keeps the full decorated header.
#[test]
fn action_message_renders_bare_username_without_author_flair() {
    theme::set_current_by_id("late");

    let room_id = Uuid::from_u128(1);
    let current_user_id = Uuid::from_u128(2);
    let author_id = Uuid::from_u128(3);
    let created = Utc::now();
    let normal = ChatMessage {
        id: Uuid::from_u128(10),
        created,
        updated: created,
        reply_to_message_id: None,
        reply_to_user_id: None,
        is_activity: false,
        pinned_until: None,
        room_id,
        user_id: author_id,
        body: "rain again".to_string(),
    };
    let action_created = created + chrono::Duration::minutes(10);
    let action = ChatMessage {
        id: Uuid::from_u128(11),
        created: action_created,
        updated: action_created,
        reply_to_message_id: None,
        reply_to_user_id: None,
        is_activity: false,
        pinned_until: None,
        room_id,
        user_id: author_id,
        body: crate::app::chat::action::encode_action_body("waves").expect("action"),
    };

    // "spoon" is on the special-badge allowlist, so the normal header also
    // proves special badges still render while the action drops them.
    let usernames = HashMap::from([
        (current_user_id, "alice".to_string()),
        (author_id, "spoon".to_string()),
    ]);
    let countries = HashMap::new();
    let bonsai_glyphs = HashMap::from([(author_id, "🌱".to_string())]);
    let ladder_marks = HashMap::from([(author_id, "☽ ✦".to_string())]);
    let chat_badges = HashMap::from([(author_id, "🐱".to_string())]);
    let profile_award_badges = HashMap::from([(author_id, "AW1 CHIP2".to_string())]);
    let friend_user_ids = HashSet::from([author_id]);
    let live_user_ids = HashSet::from([author_id]);
    let away_user_ids = HashSet::from([author_id]);
    let message_reactions = HashMap::new();
    let message_gilds = HashMap::new();
    let inline_images = HashMap::new();
    let drunk_levels = HashMap::from([(author_id, 4)]);
    let name_flair = HashMap::from([(
        author_id,
        crate::app::common::username_effect::ResolvedName {
            style: None,
            title: Some("the night clerk".to_string()),
            milestone: Some("🔥".to_string()),
        },
    )]);
    let translations = HashMap::new();
    let translation_hidden = HashSet::new();
    let spoilers_revealed = HashSet::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let ctx = ChatRowsContext {
        versions: ChatRowsVersions::default(),
        current_user_id,
        live_user_ids: &live_user_ids,
        show_flag_fallback: false,
        usernames: &username_lookup,
        countries: &countries,
        friend_user_ids: &friend_user_ids,
        bonsai_glyphs: &bonsai_glyphs,
        ladder_marks: &ladder_marks,
        chat_badges: &chat_badges,
        profile_award_badges: &profile_award_badges,
        message_reactions: &message_reactions,
        message_gilds: &message_gilds,
        inline_images: &inline_images,
        news_cards: &HashMap::new(),
        news_pictures: &HashMap::new(),
        gallery_cards: &HashMap::new(),
        spar_cards: &HashMap::new(),
        artboard_gated: false,
        dividers: ChatDividers::default(),
        drunk_levels: &drunk_levels,
        name_flair: &name_flair,
        away_user_ids: &away_user_ids,
        name_flicker: None,
        translations: &translations,
        translation_hidden: &translation_hidden,
        spoilers_revealed: &spoilers_revealed,
        runner_looks: None,
    };

    let mut cache = ChatRowsCache::default();
    ensure_chat_rows_cache(&mut cache, vec![&action, &normal], 80, ctx);
    let rendered: Vec<String> = cache
        .all_rows
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect();

    // The normal message keeps every decoration and its clickable header.
    let header = rendered
        .iter()
        .find(|row| row.contains("★ spoon"))
        .unwrap_or_else(|| panic!("no decorated header in {rendered:#?}"));
    assert!(header.contains("spoon ☽ ✦, the night clerk"), "{header:?}");
    assert!(header.contains("[AW1 CHIP2]"), "{header:?}");
    assert!(header.contains("🛡️"), "{header:?}");
    assert!(header.contains("🌱"), "{header:?}");
    assert!(header.contains("🐱"), "{header:?}");
    assert!(header.contains("🔥"), "{header:?}");
    assert!(header.contains("▶LIVE"), "{header:?}");
    assert!(header.contains('💤'), "{header:?}");
    assert!(header.contains("(wasted)"), "{header:?}");
    assert!(cache.header_segments.contains_key(&normal.id));

    // The action line carries only the bare username and what they typed.
    let action_row = rendered
        .iter()
        .find(|row| row.contains("* spoon"))
        .unwrap_or_else(|| panic!("no action row in {rendered:#?}"));
    assert_eq!(action_row, " * spoon waves");
    assert!(
        !action_row.contains("★")
            && !action_row.contains("🐱")
            && !action_row.contains('🔥')
            && !action_row.contains("the night clerk")
            && !action_row.contains('💤'),
        "action leaked decorations: {action_row:?}"
    );
    assert!(
        cache.header_segments.get(&action.id).is_none(),
        "an action line has no clickable header segments"
    );
}

/// Plain glyphs (`show_flag_fallback`) is the one switch that keeps Nerd Font
/// icons off the screen: with it on, a body loses them and a reaction chip
/// whose icon was nothing but Nerd Font keeps its count behind `?`. With it
/// off both render as posted.
#[test]
fn plain_glyphs_drops_nerd_font_icons_from_the_body_and_the_reaction_chips() {
    theme::set_current_by_id("late");

    let render = |show_flag_fallback: bool| -> String {
        let room_id = Uuid::from_u128(1);
        let current_user_id = Uuid::from_u128(2);
        let author_id = Uuid::from_u128(3);
        let created = Utc::now();
        let message = ChatMessage {
            id: Uuid::from_u128(10),
            created,
            updated: created,
            reply_to_message_id: None,
            reply_to_user_id: None,
            is_activity: false,
            pinned_until: None,
            room_id,
            user_id: author_id,
            body: "ship \u{e7a8} now".to_string(),
        };
        let usernames = HashMap::from([
            (current_user_id, "alice".to_string()),
            (author_id, "bob".to_string()),
        ]);
        let countries = HashMap::new();
        let bonsai_glyphs = HashMap::new();
        let ladder_marks: HashMap<Uuid, String> = HashMap::new();
        let chat_badges = HashMap::new();
        let friend_user_ids = HashSet::new();
        let live_user_ids = HashSet::new();
        let message_reactions = HashMap::from([(
            message.id,
            vec![
                ChatMessageReactionSummary {
                    icon: "\u{e7a8}".to_string(),
                    count: 2,
                },
                ChatMessageReactionSummary {
                    icon: "🚀".to_string(),
                    count: 1,
                },
            ],
        )]);
        let message_gilds = HashMap::new();
        let inline_images = HashMap::new();
        let profile_award_badges = HashMap::new();
        let drunk_levels = HashMap::new();
        let name_flair = HashMap::new();
        let away_user_ids = HashSet::new();
        let translations = HashMap::new();
        let translation_hidden = HashSet::new();
        let spoilers_revealed = HashSet::new();
        let username_lookup = UsernameLookup::new(&usernames, None);
        let ctx = ChatRowsContext {
            versions: ChatRowsVersions::default(),
            current_user_id,
            live_user_ids: &live_user_ids,
            show_flag_fallback,
            usernames: &username_lookup,
            countries: &countries,
            friend_user_ids: &friend_user_ids,
            bonsai_glyphs: &bonsai_glyphs,
            ladder_marks: &ladder_marks,
            chat_badges: &chat_badges,
            profile_award_badges: &profile_award_badges,
            message_reactions: &message_reactions,
            message_gilds: &message_gilds,
            inline_images: &inline_images,
            news_cards: &HashMap::new(),
            news_pictures: &HashMap::new(),
            gallery_cards: &HashMap::new(),
            spar_cards: &HashMap::new(),
            artboard_gated: false,
            dividers: ChatDividers::default(),
            drunk_levels: &drunk_levels,
            name_flair: &name_flair,
            away_user_ids: &away_user_ids,
            name_flicker: None,
            translations: &translations,
            translation_hidden: &translation_hidden,
            spoilers_revealed: &spoilers_revealed,
            runner_looks: None,
        };

        let mut cache = ChatRowsCache::default();
        ensure_chat_rows_cache(&mut cache, vec![&message], 60, ctx);
        cache
            .all_rows
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    let as_posted = render(false);
    assert!(as_posted.contains("ship \u{e7a8} now"), "{as_posted}");
    assert!(as_posted.contains("[\u{e7a8} 2] [🚀 1]"), "{as_posted}");

    let plain = render(true);
    assert!(plain.contains("ship  now"), "{plain}");
    assert!(plain.contains("[? 2] [🚀 1]"), "{plain}");
    assert!(
        !plain.chars().any(is_nerd_font_glyph),
        "a Nerd Font glyph survived: {plain}"
    );
}

#[test]
fn spoilers_render_masked_until_revealed() {
    theme::set_current_by_id("late");
    let message_id = Uuid::from_u128(10);

    let render = |body: &str, revealed: bool, plain_glyphs: bool| -> String {
        let current_user_id = Uuid::from_u128(2);
        let author_id = Uuid::from_u128(3);
        let created = Utc::now();
        let message = ChatMessage {
            id: message_id,
            created,
            updated: created,
            reply_to_message_id: None,
            reply_to_user_id: None,
            is_activity: false,
            pinned_until: None,
            room_id: Uuid::from_u128(1),
            user_id: author_id,
            body: body.to_string(),
        };
        let usernames = HashMap::from([
            (current_user_id, "alice".to_string()),
            (author_id, "bob".to_string()),
        ]);
        let empty_ids = HashSet::new();
        let spoilers_revealed = match revealed {
            true => HashSet::from([message_id]),
            false => HashSet::new(),
        };
        let username_lookup = UsernameLookup::new(&usernames, None);
        let ctx = ChatRowsContext {
            versions: ChatRowsVersions::default(),
            current_user_id,
            live_user_ids: &empty_ids,
            show_flag_fallback: plain_glyphs,
            usernames: &username_lookup,
            countries: &HashMap::new(),
            friend_user_ids: &empty_ids,
            bonsai_glyphs: &HashMap::new(),
            ladder_marks: &HashMap::new(),
            chat_badges: &HashMap::new(),
            profile_award_badges: &HashMap::new(),
            message_reactions: &HashMap::new(),
            message_gilds: &HashMap::new(),
            inline_images: &HashMap::new(),
            news_cards: &HashMap::new(),
            news_pictures: &HashMap::new(),
            gallery_cards: &HashMap::new(),
            spar_cards: &HashMap::new(),
            artboard_gated: false,
            dividers: ChatDividers::default(),
            drunk_levels: &HashMap::new(),
            name_flair: &HashMap::new(),
            away_user_ids: &empty_ids,
            name_flicker: None,
            translations: &HashMap::new(),
            translation_hidden: &empty_ids,
            spoilers_revealed: &spoilers_revealed,
            runner_looks: None,
        };

        let mut cache = ChatRowsCache::default();
        ensure_chat_rows_cache(&mut cache, vec![&message], 60, ctx);
        cache
            .all_rows
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    let hidden = render("today is ||CRANE||", false, false);
    assert!(hidden.contains("today is ▒▒▒▒▒"), "{hidden}");
    assert!(!hidden.contains("CRANE"), "{hidden}");

    let revealed = render("today is ||CRANE||", true, false);
    assert!(revealed.contains("today is CRANE"), "{revealed}");
    assert!(!revealed.contains("||"), "{revealed}");

    // Plain glyphs drops the icon at the spoiler's edge; the words behind
    // it must stay hidden all the same.
    let plain = render("today is ||\u{e000} CRANE||", false, true);
    assert!(!plain.contains("CRANE"), "{plain}");
    assert!(plain.contains('▒'), "{plain}");
}

#[test]
fn chat_rows_cache_key_changes_when_theme_changes() {
    let user_id = Uuid::from_u128(2);
    let usernames = HashMap::from([(user_id, "alice".to_string())]);
    let countries = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let ladder_marks: HashMap<Uuid, String> = HashMap::new();
    let chat_badges = HashMap::new();
    let friend_user_ids = HashSet::new();
    let live_user_ids = HashSet::new();
    let message_reactions = HashMap::new();
    let message_gilds = HashMap::new();
    let inline_images = HashMap::new();
    let profile_award_badges = HashMap::new();
    let drunk_levels = HashMap::new();
    let name_flair = HashMap::new();
    let away_user_ids = HashSet::new();
    let translations = HashMap::new();
    let translation_hidden = HashSet::new();
    let spoilers_revealed = HashSet::new();
    let username_lookup = UsernameLookup::new(&usernames, None);

    let ctx = ChatRowsContext {
        versions: ChatRowsVersions::default(),
        current_user_id: user_id,
        live_user_ids: &live_user_ids,
        show_flag_fallback: false,
        usernames: &username_lookup,
        countries: &countries,
        friend_user_ids: &friend_user_ids,
        bonsai_glyphs: &bonsai_glyphs,
        ladder_marks: &ladder_marks,
        chat_badges: &chat_badges,
        profile_award_badges: &profile_award_badges,
        message_reactions: &message_reactions,
        message_gilds: &message_gilds,
        inline_images: &inline_images,
        news_cards: &HashMap::new(),
        news_pictures: &HashMap::new(),
        gallery_cards: &HashMap::new(),
        spar_cards: &HashMap::new(),
        artboard_gated: false,
        dividers: ChatDividers::default(),
        drunk_levels: &drunk_levels,
        name_flair: &name_flair,
        away_user_ids: &away_user_ids,
        name_flicker: None,
        translations: &translations,
        translation_hidden: &translation_hidden,
        spoilers_revealed: &spoilers_revealed,
        runner_looks: None,
    };

    theme::set_current_by_id("late");
    let late_key = chat_rows_cache_key(&ctx, 80);
    theme::set_current_by_id("contrast");
    let contrast_key = chat_rows_cache_key(&ctx, 80);

    assert_ne!(late_key, contrast_key);
}

#[test]
fn chat_rows_cache_key_changes_with_any_version_counter() {
    // The counters are the whole invalidation contract now: a bump to the
    // room version or either context epoch, or a different rendered room,
    // must produce a different cache key so the rows rebuild.
    let user_id = Uuid::from_u128(2);
    let usernames = HashMap::from([(user_id, "alice".to_string())]);
    let countries = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let ladder_marks: HashMap<Uuid, String> = HashMap::new();
    let chat_badges = HashMap::new();
    let friend_user_ids = HashSet::new();
    let live_user_ids = HashSet::new();
    let message_reactions = HashMap::new();
    let message_gilds = HashMap::new();
    let inline_images = HashMap::new();
    let profile_award_badges = HashMap::new();
    let drunk_levels = HashMap::new();
    let name_flair = HashMap::new();
    let away_user_ids = HashSet::new();
    let translations = HashMap::new();
    let translation_hidden = HashSet::new();
    let spoilers_revealed = HashSet::new();
    let news_cards = HashMap::new();
    let news_pictures = HashMap::new();
    let gallery_cards = HashMap::new();
    let spar_cards = HashMap::new();
    let username_lookup = UsernameLookup::new(&usernames, None);

    let base_versions = ChatRowsVersions {
        room_id: Some(Uuid::from_u128(1)),
        room_version: 1,
        chat_ctx_epoch: 1,
        app_ctx_epoch: 1,
    };
    let ctx = |versions| ChatRowsContext {
        versions,
        current_user_id: user_id,
        live_user_ids: &live_user_ids,
        show_flag_fallback: false,
        usernames: &username_lookup,
        countries: &countries,
        friend_user_ids: &friend_user_ids,
        bonsai_glyphs: &bonsai_glyphs,
        ladder_marks: &ladder_marks,
        chat_badges: &chat_badges,
        profile_award_badges: &profile_award_badges,
        message_reactions: &message_reactions,
        message_gilds: &message_gilds,
        inline_images: &inline_images,
        news_cards: &news_cards,
        news_pictures: &news_pictures,
        gallery_cards: &gallery_cards,
        spar_cards: &spar_cards,
        artboard_gated: false,
        dividers: ChatDividers::default(),
        drunk_levels: &drunk_levels,
        name_flair: &name_flair,
        away_user_ids: &away_user_ids,
        name_flicker: None,
        translations: &translations,
        translation_hidden: &translation_hidden,
        spoilers_revealed: &spoilers_revealed,
        runner_looks: None,
    };

    let base_key = chat_rows_cache_key(&ctx(base_versions), 80);
    let variants = [
        ChatRowsVersions {
            room_id: Some(Uuid::from_u128(9)),
            ..base_versions
        },
        ChatRowsVersions {
            room_version: 2,
            ..base_versions
        },
        ChatRowsVersions {
            chat_ctx_epoch: 2,
            ..base_versions
        },
        ChatRowsVersions {
            app_ctx_epoch: 2,
            ..base_versions
        },
    ];
    for versions in variants {
        assert_ne!(base_key, chat_rows_cache_key(&ctx(versions), 80));
    }
    assert_ne!(base_key, chat_rows_cache_key(&ctx(base_versions), 40));
}

/// "(edited)" rides in the author header's stamp, and a message grouped under
/// the one above it has no header, so editing the second message in a run
/// used to leave no trace at all. An edit breaks the run instead.
#[test]
fn editing_a_grouped_message_gives_it_its_own_header() {
    theme::set_current_by_id("late");

    let room_id = Uuid::from_u128(1);
    let current_user_id = Uuid::from_u128(2);
    let author_id = Uuid::from_u128(3);
    let created = Utc::now();
    let make_message = |id: u128, body: &str, updated| ChatMessage {
        id: Uuid::from_u128(id),
        created,
        updated,
        reply_to_message_id: None,
        reply_to_user_id: None,
        is_activity: false,
        pinned_until: None,
        room_id,
        user_id: author_id,
        body: body.to_string(),
    };

    let first = make_message(10, "first thing", created);
    let second = make_message(11, "second thing", created + chrono::Duration::seconds(30));

    let usernames = HashMap::from([
        (current_user_id, "alice".to_string()),
        (author_id, "bob".to_string()),
    ]);
    let countries = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let ladder_marks: HashMap<Uuid, String> = HashMap::new();
    let chat_badges = HashMap::new();
    let friend_user_ids = HashSet::new();
    let live_user_ids = HashSet::new();
    let message_reactions = HashMap::new();
    let message_gilds = HashMap::new();
    let inline_images = HashMap::new();
    let profile_award_badges = HashMap::new();
    let drunk_levels = HashMap::new();
    let name_flair = HashMap::new();
    let away_user_ids = HashSet::new();
    let translations = HashMap::new();
    let translation_hidden = HashSet::new();
    let spoilers_revealed = HashSet::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let ctx = ChatRowsContext {
        versions: ChatRowsVersions::default(),
        current_user_id,
        live_user_ids: &live_user_ids,
        show_flag_fallback: false,
        usernames: &username_lookup,
        countries: &countries,
        friend_user_ids: &friend_user_ids,
        bonsai_glyphs: &bonsai_glyphs,
        ladder_marks: &ladder_marks,
        chat_badges: &chat_badges,
        profile_award_badges: &profile_award_badges,
        message_reactions: &message_reactions,
        message_gilds: &message_gilds,
        inline_images: &inline_images,
        news_cards: &HashMap::new(),
        news_pictures: &HashMap::new(),
        gallery_cards: &HashMap::new(),
        spar_cards: &HashMap::new(),
        artboard_gated: false,
        dividers: ChatDividers::default(),
        drunk_levels: &drunk_levels,
        name_flair: &name_flair,
        away_user_ids: &away_user_ids,
        name_flicker: None,
        translations: &translations,
        translation_hidden: &translation_hidden,
        spoilers_revealed: &spoilers_revealed,
        runner_looks: None,
    };

    let mut cache = ChatRowsCache::default();
    // `ensure_chat_rows_cache` walks the slice newest-first.
    ensure_chat_rows_cache(&mut cache, vec![&second, &first], 60, ctx);

    let rendered: Vec<String> = cache
        .all_rows
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect();

    assert!(
        rendered.iter().any(|row| row.contains("(edited)")),
        "no edited marker anywhere in {rendered:#?}"
    );
    assert_eq!(
        cache
            .row_kind
            .iter()
            .zip(&cache.row_message)
            .filter(|(kind, owner)| {
                matches!(kind, RowKindLite::Header) && **owner == Some(second.id)
            })
            .count(),
        1,
        "the edited message should carry its own author header"
    );
}

#[test]
fn unread_boundary_ignores_read_and_own_messages() {
    let room_id = Uuid::from_u128(1);
    let current_user_id = Uuid::from_u128(2);
    let other_user_id = Uuid::from_u128(3);
    let marker = Utc::now();
    let make_message = |user_id, created| ChatMessage {
        id: Uuid::now_v7(),
        created,
        updated: created,
        reply_to_message_id: None,
        reply_to_user_id: None,
        is_activity: false,
        pinned_until: None,
        room_id,
        user_id,
        body: "hello".to_string(),
    };

    assert!(is_unread_boundary_message(
        Some(marker),
        &make_message(other_user_id, marker + chrono::Duration::seconds(1)),
        current_user_id
    ));
    assert!(!is_unread_boundary_message(
        Some(marker),
        &make_message(current_user_id, marker + chrono::Duration::seconds(1)),
        current_user_id
    ));
    assert!(!is_unread_boundary_message(
        Some(marker),
        &make_message(other_user_id, marker - chrono::Duration::seconds(1)),
        current_user_id
    ));
    assert!(!is_unread_boundary_message(
        None,
        &make_message(other_user_id, marker + chrono::Duration::seconds(1)),
        current_user_id
    ));
}

#[test]
fn mentions_user_matches_the_same_way_the_notifier_does() {
    assert!(mentions_user("hey @alice look", Some("alice")));
    // Case-insensitive, like the mention notification path.
    assert!(mentions_user("hey @Alice look", Some("alice")));
    // A longer name that merely starts with ours is a different person.
    assert!(!mentions_user("hey @alicebob look", Some("alice")));
    // A mention inside a code span is not a mention.
    assert!(!mentions_user("try `@alice` here", Some("alice")));
    assert!(!mentions_user("hey @alice look", None));
}

#[test]
fn replies_to_user_resolves_the_target_author() {
    let room_id = Uuid::from_u128(1);
    let current_user_id = Uuid::from_u128(2);
    let other_user_id = Uuid::from_u128(3);
    let our_message_id = Uuid::from_u128(10);
    let their_message_id = Uuid::from_u128(11);
    let message_authors = HashMap::from([
        (our_message_id, current_user_id),
        (their_message_id, other_user_id),
    ]);
    let make_reply = |reply_to_message_id, reply_to_user_id| ChatMessage {
        id: Uuid::from_u128(20),
        created: Utc::now(),
        updated: Utc::now(),
        reply_to_message_id,
        reply_to_user_id,
        is_activity: false,
        pinned_until: None,
        room_id,
        user_id: other_user_id,
        body: "sure".to_string(),
    };

    // A human reply carries only the target message id.
    assert!(replies_to_user(
        &make_reply(Some(our_message_id), None),
        current_user_id,
        &message_authors
    ));
    assert!(!replies_to_user(
        &make_reply(Some(their_message_id), None),
        current_user_id,
        &message_authors
    ));
    // A bot reply carries the target user id directly.
    assert!(replies_to_user(
        &make_reply(None, Some(current_user_id)),
        current_user_id,
        &message_authors
    ));
    // A reply whose target is no longer loaded cannot be resolved.
    assert!(!replies_to_user(
        &make_reply(Some(Uuid::from_u128(99)), None),
        current_user_id,
        &message_authors
    ));
    assert!(!replies_to_user(
        &make_reply(None, None),
        current_user_id,
        &message_authors
    ));
}

#[test]
fn mentions_replies_and_headlines_paint_a_background_wash() {
    theme::set_current_by_id("late");

    let room_id = Uuid::from_u128(1);
    let current_user_id = Uuid::from_u128(2);
    let other_user_id = Uuid::from_u128(3);
    let our_message_id = Uuid::from_u128(10);
    let created = Utc::now();
    let make_message = |id, user_id, body: &str, reply_to_message_id| ChatMessage {
        id,
        created,
        updated: created,
        reply_to_message_id,
        reply_to_user_id: None,
        is_activity: false,
        pinned_until: None,
        room_id,
        user_id,
        body: body.to_string(),
    };

    let plain = make_message(Uuid::from_u128(12), other_user_id, "just talking", None);
    let mention = make_message(Uuid::from_u128(11), other_user_id, "hey @alice", None);
    let reply = make_message(
        Uuid::from_u128(13),
        other_user_id,
        "on it",
        Some(our_message_id),
    );
    let ours = make_message(our_message_id, current_user_id, "who can help?", None);
    // The house's headlines, both with their pin run out: one names nobody
    // here, one names us.
    let headline = ChatMessage {
        pinned_until: Some(created),
        ..make_message(Uuid::from_u128(14), other_user_id, "The pot is won!", None)
    };
    let headline_naming_us = ChatMessage {
        pinned_until: Some(created),
        ..make_message(Uuid::from_u128(15), other_user_id, "@alice won it", None)
    };
    // `ensure_chat_rows_cache` walks the slice newest-first.
    let messages = vec![
        &headline_naming_us,
        &headline,
        &reply,
        &plain,
        &mention,
        &ours,
    ];

    let usernames = HashMap::from([
        (current_user_id, "alice".to_string()),
        (other_user_id, "bob".to_string()),
    ]);
    let countries = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let ladder_marks: HashMap<Uuid, String> = HashMap::new();
    let chat_badges = HashMap::new();
    let friend_user_ids = HashSet::new();
    let live_user_ids = HashSet::new();
    let message_reactions = HashMap::new();
    let message_gilds = HashMap::new();
    let inline_images = HashMap::new();
    let profile_award_badges = HashMap::new();
    let drunk_levels = HashMap::new();
    let name_flair = HashMap::new();
    let away_user_ids = HashSet::new();
    let translations = HashMap::new();
    let translation_hidden = HashSet::new();
    let spoilers_revealed = HashSet::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let ctx = ChatRowsContext {
        versions: ChatRowsVersions::default(),
        current_user_id,
        live_user_ids: &live_user_ids,
        show_flag_fallback: false,
        usernames: &username_lookup,
        countries: &countries,
        friend_user_ids: &friend_user_ids,
        bonsai_glyphs: &bonsai_glyphs,
        ladder_marks: &ladder_marks,
        chat_badges: &chat_badges,
        profile_award_badges: &profile_award_badges,
        message_reactions: &message_reactions,
        message_gilds: &message_gilds,
        inline_images: &inline_images,
        news_cards: &HashMap::new(),
        news_pictures: &HashMap::new(),
        gallery_cards: &HashMap::new(),
        spar_cards: &HashMap::new(),
        artboard_gated: false,
        dividers: ChatDividers::default(),
        drunk_levels: &drunk_levels,
        name_flair: &name_flair,
        away_user_ids: &away_user_ids,
        name_flicker: None,
        translations: &translations,
        translation_hidden: &translation_hidden,
        spoilers_revealed: &spoilers_revealed,
        runner_looks: None,
    };

    let width = 60;
    let mut cache = ChatRowsCache::default();
    ensure_chat_rows_cache(&mut cache, messages, width, ctx);

    let bar_of = |message_id: Uuid| {
        let row = cache
            .row_message
            .iter()
            .position(|owner| *owner == Some(message_id))
            .expect("message should own at least one row");
        let visible = visible_chat_rows(&cache, None, None, cache.all_rows.len(), None);
        visible.lines[row].spans[0].style
    };
    let background_of = |message_id: Uuid| bar_of(message_id).bg;

    assert_eq!(background_of(mention.id), Some(theme::CHAT_MENTION_BG()));
    assert_eq!(background_of(reply.id), Some(theme::CHAT_REPLY_BG()));
    // A headline has a wash and a bar of its own, and keeps them after its
    // pin; one that names us is our mention first.
    assert_eq!(background_of(headline.id), Some(theme::CHAT_HEADLINE_BG()));
    assert_eq!(bar_of(headline.id).fg, Some(theme::SUCCESS()));
    assert_eq!(
        background_of(headline_naming_us.id),
        Some(theme::CHAT_MENTION_BG())
    );
    assert_eq!(background_of(plain.id), None);
    // Our own message never washes, even though it is the reply target.
    assert_eq!(background_of(ours.id), None);
}

#[test]
fn background_wash_fills_the_whole_row_width() {
    theme::set_current_by_id("late");

    let room_id = Uuid::from_u128(1);
    let current_user_id = Uuid::from_u128(2);
    let other_user_id = Uuid::from_u128(3);
    let created = Utc::now();
    let mention = ChatMessage {
        id: Uuid::from_u128(11),
        created,
        updated: created,
        reply_to_message_id: None,
        reply_to_user_id: None,
        is_activity: false,
        pinned_until: None,
        room_id,
        user_id: other_user_id,
        body: "hey @alice".to_string(),
    };

    let usernames = HashMap::from([
        (current_user_id, "alice".to_string()),
        (other_user_id, "bob".to_string()),
    ]);
    let countries = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let ladder_marks: HashMap<Uuid, String> = HashMap::new();
    let chat_badges = HashMap::new();
    let friend_user_ids = HashSet::new();
    let live_user_ids = HashSet::new();
    let message_reactions = HashMap::new();
    let message_gilds = HashMap::new();
    let inline_images = HashMap::new();
    let profile_award_badges = HashMap::new();
    let drunk_levels = HashMap::new();
    let name_flair = HashMap::new();
    let away_user_ids = HashSet::new();
    let translations = HashMap::new();
    let translation_hidden = HashSet::new();
    let spoilers_revealed = HashSet::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let ctx = ChatRowsContext {
        versions: ChatRowsVersions::default(),
        current_user_id,
        live_user_ids: &live_user_ids,
        show_flag_fallback: false,
        usernames: &username_lookup,
        countries: &countries,
        friend_user_ids: &friend_user_ids,
        bonsai_glyphs: &bonsai_glyphs,
        ladder_marks: &ladder_marks,
        chat_badges: &chat_badges,
        profile_award_badges: &profile_award_badges,
        message_reactions: &message_reactions,
        message_gilds: &message_gilds,
        inline_images: &inline_images,
        news_cards: &HashMap::new(),
        news_pictures: &HashMap::new(),
        gallery_cards: &HashMap::new(),
        spar_cards: &HashMap::new(),
        artboard_gated: false,
        dividers: ChatDividers::default(),
        drunk_levels: &drunk_levels,
        name_flair: &name_flair,
        away_user_ids: &away_user_ids,
        name_flicker: None,
        translations: &translations,
        translation_hidden: &translation_hidden,
        spoilers_revealed: &spoilers_revealed,
        runner_looks: None,
    };

    let width = 60;
    let mut cache = ChatRowsCache::default();
    ensure_chat_rows_cache(&mut cache, vec![&mention], width, ctx);
    let visible = visible_chat_rows(&cache, None, None, cache.all_rows.len(), None);

    for (index, line) in visible.lines.iter().enumerate() {
        if cache.row_message.get(index).copied().flatten() != Some(mention.id) {
            continue;
        }
        let painted: usize = line
            .spans
            .iter()
            .map(|span| text_layout::width(span.content.as_ref()))
            .sum();
        assert_eq!(painted, width, "row {index} should be washed edge to edge");
        assert!(
            line.spans
                .iter()
                .all(|span| span.style.bg == Some(theme::CHAT_MENTION_BG())),
            "row {index} should be washed in one background color"
        );
    }
}

fn composer_view<'a>(textarea: &'a TextArea<'static>) -> ComposerBlockView<'a> {
    ComposerBlockView {
        composer: textarea,
        composing: true,
        selected_message: false,
        selected_image_message: false,
        reaction_picker_active: false,
        reply_author: None,
        is_editing: false,
        mention_active: false,
        mention_matches: &[],
        mention_selected: 0,
        keep_composer_focused: false,
        inert: ComposerInert::No,
        idle_hint: ComposerIdleHint::Room,
    }
}

#[allow(clippy::too_many_arguments)]
fn chat_view<'a>(
    rows_cache: &'a mut ChatRowsCache,
    rooms: &'a [(ChatRoom, Vec<ChatMessage>)],
    selected_room_id: Option<Uuid>,
    usernames: &'a UsernameLookup<'a>,
    countries: &'a HashMap<Uuid, String>,
    message_reactions: &'a HashMap<Uuid, Vec<ChatMessageReactionSummary>>,
    unread_counts: &'a HashMap<Uuid, i64>,
    bonsai_glyphs: &'a HashMap<Uuid, String>,
    chat_badges: &'a HashMap<Uuid, String>,
    profile_award_badges: &'a HashMap<Uuid, String>,
    composer: &'a TextArea<'static>,
    news_composer: &'a TextArea<'static>,
) -> ChatRenderInput<'a> {
    static INLINE_IMAGES: OnceLock<HashMap<Uuid, InlinePreview>> = OnceLock::new();
    static NEWS_PICTURES: OnceLock<HashMap<Uuid, Vec<Line<'static>>>> = OnceLock::new();
    static NEWS_CARDS: OnceLock<HashMap<Uuid, late_core::models::article::ArticleFeedItem>> =
        OnceLock::new();
    static GALLERY_CARDS: OnceLock<
        HashMap<Uuid, crate::app::artboard::gallery::svc::GalleryPiece>,
    > = OnceLock::new();
    static SPAR_CARDS: OnceLock<HashMap<Uuid, crate::app::pet::spar::svc::SparCard>> =
        OnceLock::new();
    static FRIEND_USER_IDS: OnceLock<HashSet<Uuid>> = OnceLock::new();
    static LIVE_USER_IDS: OnceLock<HashSet<Uuid>> = OnceLock::new();
    static IGNORED_USER_IDS: OnceLock<HashSet<Uuid>> = OnceLock::new();
    static READ_ON_OPEN: OnceLock<std::collections::HashSet<Uuid>> = OnceLock::new();
    static VOICE_SNAPSHOT: OnceLock<crate::app::voice::svc::VoiceSnapshot> = OnceLock::new();
    static VOICE_CHANNELS: OnceLock<HashMap<Uuid, late_core::models::voice_channel::VoiceChannel>> =
        OnceLock::new();
    static COLLAPSED_SECTIONS: OnceLock<HashSet<RoomSection>> = OnceLock::new();
    static TRANSLATIONS: OnceLock<HashMap<Uuid, crate::app::chat::state::TranslationDisplay>> =
        OnceLock::new();
    static TRANSLATION_HIDDEN: OnceLock<HashSet<Uuid>> = OnceLock::new();
    static SPOILERS_REVEALED: OnceLock<HashSet<Uuid>> = OnceLock::new();
    static ACTIVE_ROOM_EFFECTS: OnceLock<HashMap<Uuid, Vec<ActiveChatRoomEffect>>> =
        OnceLock::new();
    static ROOM_LAST_MESSAGE_AT: OnceLock<HashMap<Uuid, Option<DateTime<Utc>>>> = OnceLock::new();
    static AFK_LINES: OnceLock<HashMap<Uuid, DateTime<Utc>>> = OnceLock::new();
    static DRUNK_LEVELS: OnceLock<HashMap<Uuid, u8>> = OnceLock::new();
    static NEWS_MARKER: OnceLock<HashSet<Uuid>> = OnceLock::new();
    static NEWS_WATCH_POSITIONS: OnceLock<
        HashMap<Uuid, late_core::models::article_read::WatchPosition>,
    > = OnceLock::new();
    static NAME_STYLES: OnceLock<HashMap<Uuid, crate::app::common::username_effect::ResolvedName>> =
        OnceLock::new();
    static AWAY_USER_IDS: OnceLock<HashSet<Uuid>> = OnceLock::new();
    static RUNNER_LOOKS: OnceLock<
        HashMap<Uuid, crate::app::deadchannel::runner::svc::RunnerEntry>,
    > = OnceLock::new();
    static ROOM_VERSIONS: OnceLock<HashMap<Uuid, u64>> = OnceLock::new();
    static MESSAGE_GILDS: OnceLock<HashMap<Uuid, ChatMessageGildSummary>> = OnceLock::new();
    static LADDER_MARKS: OnceLock<HashMap<Uuid, String>> = OnceLock::new();

    ChatRenderInput {
        activity_ticker: &[],
        feeds_selected: false,
        feeds_processing: false,
        feeds_unread_count: 0,
        cyberspace_selected: false,
        cyberspace_notifications_selected: false,
        cyberspace_rooms: &[],
        cyberspace_room_selected: None,
        cyberspace_mail: &[],
        cyberspace_mail_selected: None,
        cyberspace_feeds_unread: 0,
        cyberspace_notifications_unread: 0,
        cyberspace_unread_saturated: false,
        cyberspace: None,
        feeds_view: crate::app::chat::feeds::ui::FeedListView {
            entries: &[],
            selected_index: 0,
            has_feeds: false,
            marker_read_at: None,
            scroll: Box::leak(Box::new(std::cell::Cell::new(0))),
        },
        news_selected: false,
        news_unread_count: 0,
        news_view: crate::app::chat::news::ui::ArticleListView {
            articles: &[],
            saved_len: 0,
            saved_count: 0,
            selected_index: 0,
            marker: NEWS_MARKER.get_or_init(HashSet::new),
            watch_positions: NEWS_WATCH_POSITIONS.get_or_init(HashMap::new),
            pictures: NEWS_PICTURES.get_or_init(HashMap::new),
            mine_only: false,
            scroll: None,
        },
        discover_selected: false,
        discover_view: crate::app::chat::discover::ui::DiscoverListView {
            items: Vec::new(),
            selected_index: 0,
            loading: false,
            filtering: false,
            query: "",
            sort: crate::app::chat::discover::state::SortMode::default(),
        },
        rows_cache,
        room_versions: ROOM_VERSIONS.get_or_init(HashMap::new),
        chat_ctx_epoch: 0,
        app_ctx_epoch: 0,
        chat_rooms: rooms,
        live_streams: &[],
        overlay: None,
        image_modal: None,
        usernames,
        countries,
        friend_user_ids: FRIEND_USER_IDS.get_or_init(HashSet::new),
        message_reactions,
        message_gilds: MESSAGE_GILDS.get_or_init(HashMap::new),
        inline_images: INLINE_IMAGES.get_or_init(HashMap::new),
        news_cards: NEWS_CARDS.get_or_init(HashMap::new),
        news_pictures: NEWS_PICTURES.get_or_init(HashMap::new),
        gallery_cards: GALLERY_CARDS.get_or_init(HashMap::new),
        spar_cards: SPAR_CARDS.get_or_init(HashMap::new),
        artboard_gated: false,
        afk_lines: AFK_LINES.get_or_init(HashMap::new),
        device_left_at: None,
        unread_counts,
        room_last_message_at: ROOM_LAST_MESSAGE_AT.get_or_init(HashMap::new),
        favorite_room_ids: &[],
        active_room_effects: ACTIVE_ROOM_EFFECTS.get_or_init(HashMap::new),
        active_poll: None,
        collapsed_sections: COLLAPSED_SECTIONS.get_or_init(HashSet::new),
        selected_room_id,
        room_jump_active: false,
        room_section_prefix_armed: false,
        rail_scroll_nudge: 0,
        selected_message_id: None,
        selected_image_message: false,
        reaction_picker_active: false,
        highlighted_message_id: None,
        composer,
        composing: false,
        current_user_id: Uuid::nil(),
        live_user_ids: LIVE_USER_IDS.get_or_init(HashSet::new),
        ignored_user_ids: IGNORED_USER_IDS.get_or_init(HashSet::new),
        sticky_unread_dm: None,
        show_flag_fallback: false,
        cursor_visible: false,
        mention_matches: &[],
        mention_selected: 0,
        mention_active: false,
        reply_author: None,
        is_editing: false,
        bonsai_glyphs,
        ladder_marks: LADDER_MARKS.get_or_init(HashMap::new),
        chat_badges,
        profile_award_badges,
        drunk_levels: DRUNK_LEVELS.get_or_init(HashMap::new),
        name_flair: NAME_STYLES.get_or_init(HashMap::new),
        runner_looks: RUNNER_LOOKS.get_or_init(HashMap::new),
        away_user_ids: AWAY_USER_IDS.get_or_init(HashSet::new),
        name_flicker: None,
        translations: TRANSLATIONS.get_or_init(HashMap::new),
        translation_hidden: TRANSLATION_HIDDEN.get_or_init(HashSet::new),
        spoilers_revealed: SPOILERS_REVEALED.get_or_init(HashSet::new),
        news_composer,
        news_composing: false,
        news_processing: false,
        notifications_selected: false,
        notifications_unread_count: 0,
        notifications_view: crate::app::chat::notifications::ui::NotificationListView {
            items: &[],
            selected_index: 0,
            read_on_open: READ_ON_OPEN.get_or_init(std::collections::HashSet::new),
        },
        voice_channels_by_room_id: VOICE_CHANNELS.get_or_init(HashMap::new),
        voice_snapshot: VOICE_SNAPSHOT.get_or_init(Default::default),
        voice_paired_cli_supports_voice: false,
        showcase_selected: false,
        showcase_unread_count: 0,
        showcase_view: crate::app::chat::showcase::ui::ShowcaseListView {
            items: &[],
            selected_index: 0,
            current_user_id: Uuid::nil(),
            is_admin: false,
            marker_read_at: None,
            mine_only: false,
        },
        showcase_state: None,
        work_selected: false,
        work_unread_count: 0,
        work_view: crate::app::chat::work::ui::WorkListView {
            items: &[],
            selected_index: 0,
            current_user_id: Uuid::nil(),
            is_admin: false,
            marker_read_at: None,
            profile_base_url: "http://localhost:3000",
            mine_only: false,
        },
        work_state: None,
        stream_room_drawn: None,
        stream_video: None,
        stream_keys: crate::app::video::state::StreamKeys::Unavailable,
        stream_playing: None,
        keep_composer_focused: false,
        composer_rect_slot: None,
        composer_viewport_top_slot: None,
        chat_hit_slot: None,
        selection_scroll: None,
    }
}

#[test]
fn pick_title_that_fits_selects_longest_tier_that_fits() {
    let tiers = ["aaaaaa", "bbbb", "cc", ""];
    // block_width = N, available for title = N - 2.
    assert_eq!(pick_title_that_fits(8, &tiers), "aaaaaa");
    assert_eq!(pick_title_that_fits(7, &tiers), "bbbb");
    assert_eq!(pick_title_that_fits(5, &tiers), "cc");
    assert_eq!(pick_title_that_fits(3, &tiers), "");
}

#[test]
fn pick_title_that_fits_uses_display_width_not_byte_length() {
    // ⏎ is 3 bytes but 1 display column.
    let tiers = ["⏎⏎⏎⏎", ""];
    assert_eq!(pick_title_that_fits(6, &tiers), "⏎⏎⏎⏎");
}

#[test]
fn composer_viewport_top_scrolls_to_keep_cursor_visible() {
    assert_eq!(next_composer_viewport_top(Some(0), 0, 4), 0);
    assert_eq!(next_composer_viewport_top(Some(0), 3, 4), 0);
    assert_eq!(next_composer_viewport_top(Some(0), 4, 4), 1);
    assert_eq!(next_composer_viewport_top(Some(6), 4, 4), 4);
}

#[test]
fn composer_viewport_top_treats_zero_height_as_one_row() {
    assert_eq!(next_composer_viewport_top(Some(0), 2, 0), 2);
}

#[test]
fn composer_viewport_top_keeps_prev_top_when_cursor_moves_up_within_view() {
    // Regression: a 10-row draft in a 5-row viewport scrolls to top 5
    // while typing. Pressing Up to row 6 must keep top 5, like the
    // widget's own viewport, not re-anchor to 6 - 5 + 1 = 2. This relies
    // on the slot persisting across frames so prev_top is real.
    assert_eq!(next_composer_viewport_top(Some(5), 9, 5), 5);
    assert_eq!(next_composer_viewport_top(Some(5), 6, 5), 5);
    // Only a fresh slot (first ever render) bottom-anchors at the cursor.
    assert_eq!(next_composer_viewport_top(None, 6, 5), 2);
}

#[test]
fn composer_title_collapses_across_block_widths() {
    let ta = TextArea::default();
    let view = composer_view(&ta);
    let full = " Compose (Enter send, Alt+S stay, Alt+Enter/Ctrl+J newline, Esc cancel) ";
    let long = " (Enter send, Alt+S stay, Alt+Enter/Ctrl+J newline, Esc cancel) ";
    let short = " (⏎ send, Alt+S stay, Alt+⏎/Ctrl+J newline, Esc cancel) ";
    let compact = " Compose (Enter send, Esc cancel) ";
    let minimal = " (⏎ send, Esc cancel) ";
    let cancel = " (Esc cancel) ";
    let esc = " Esc ";
    let need = |title: &str| (text_layout::width(title) + 2) as u16;
    let titled = |title: &str| format!("──{title}");

    assert_eq!(composer_title(&view, need(full)), titled(full));
    assert_eq!(composer_title(&view, need(full) - 1), titled(long));

    assert_eq!(composer_title(&view, need(long)), titled(long));
    assert_eq!(composer_title(&view, need(long) - 1), titled(short));

    assert_eq!(composer_title(&view, need(short)), titled(short));
    assert_eq!(composer_title(&view, need(short) - 1), titled(compact));

    assert_eq!(composer_title(&view, need(compact)), titled(compact));
    assert_eq!(composer_title(&view, need(compact) - 1), titled(minimal));

    assert_eq!(composer_title(&view, need(minimal)), titled(minimal));
    assert_eq!(composer_title(&view, need(minimal) - 1), titled(cancel));

    assert_eq!(composer_title(&view, need(cancel)), titled(cancel));
    assert_eq!(composer_title(&view, need(cancel) - 1), titled(esc));

    assert_eq!(composer_title(&view, need(esc)), titled(esc));
    assert_eq!(composer_title(&view, need(esc) - 1), "");
}

#[test]
fn composer_title_with_keep_composer_focused_drops_alt_s_copy() {
    let ta = TextArea::default();
    let mut view = composer_view(&ta);
    view.keep_composer_focused = true;
    let full = composer_title(&view, 100);
    assert!(
        full.contains("send & stay"),
        "expected 'send & stay' copy, got {full:?}"
    );
    assert!(
        !full.contains("Alt+S"),
        "expected Alt+S to be removed, got {full:?}"
    );

    view.reply_author = Some("alice");
    let reply = composer_title(&view, 100);
    assert!(
        reply.contains("send & stay"),
        "expected reply copy to mention 'send & stay', got {reply:?}"
    );
    assert!(!reply.contains("Alt+S"));

    view.reply_author = None;
    view.is_editing = true;
    let edit = composer_title(&view, 100);
    assert!(
        edit.contains("save & stay"),
        "expected edit copy to mention 'save & stay', got {edit:?}"
    );
    assert!(!edit.contains("Alt+S"));
}

#[test]
fn visible_rows_paint_background_for_selected_highlighted_message() {
    let message_id = Uuid::now_v7();
    let mut cache = ChatRowsCache {
        all_rows: vec![
            Line::from(Span::raw("alice")),
            Line::from(Span::raw("hello")),
        ],
        ..Default::default()
    };
    cache.selected_ranges.insert(message_id, (1, 2));
    cache.highlighted_ranges.insert(message_id, (0, 2));

    let visible = visible_chat_rows(&cache, Some(message_id), Some(message_id), 4, None);
    assert_eq!(
        visible.lines.len(),
        visible.hits.len(),
        "visible_chat_rows must return lines and hits of identical length"
    );
    assert!(
        visible
            .lines
            .iter()
            .flat_map(|row| row.spans.iter())
            .any(|span| span.style.bg == Some(theme::BG_SELECTION())),
        "expected selected highlighted message to receive background"
    );
}

#[test]
fn selection_marker_takes_the_gutter_over_a_gild_bar() {
    // A gilded message paints its tier bar in the gutter cell; selecting it
    // must still show the marker there. Selection always sits on top.
    let message_id = Uuid::now_v7();
    let bar = Span::styled("┃", Style::default().fg(theme::BADGE_GOLD()));
    let mut cache = ChatRowsCache {
        all_rows: vec![
            Line::from(vec![bar.clone(), Span::raw("alice [1m]")]),
            Line::from(vec![bar.clone(), Span::raw("hello")]),
            Line::from(vec![bar, Span::raw("◆◆◆")]),
        ],
        ..Default::default()
    };
    cache.selected_ranges.insert(message_id, (0, 3));

    let visible = visible_chat_rows(&cache, Some(message_id), None, 3, None);
    for (row, line) in visible.lines.iter().enumerate() {
        let marker = &line.spans[0];
        assert_eq!(marker.content, "▸", "row {row}: {:?}", marker.content);
        assert_eq!(marker.style.fg, Some(theme::AMBER()), "row {row}");
    }
}

#[test]
fn selection_marker_keeps_the_highlight_inversion_on_reset_canvas() {
    // On the terminal palette the highlighted row carries no bg, only
    // `REVERSED`; the marker must inherit the row's whole treatment, not
    // just its bg, or it punches a one-cell hole in the inversion.
    theme::set_current_by_id("terminal");
    let message_id = Uuid::now_v7();
    let mut cache = ChatRowsCache {
        all_rows: vec![Line::from(vec![Span::raw(" "), Span::raw("hello")])],
        ..Default::default()
    };
    cache.selected_ranges.insert(message_id, (0, 1));
    cache.highlighted_ranges.insert(message_id, (0, 1));

    let visible = visible_chat_rows(&cache, Some(message_id), Some(message_id), 1, None);
    let marker_fg = theme::AMBER();
    theme::set_current_by_id("contrast");

    let marker = &visible.lines[0].spans[0];
    assert_eq!(marker.content, "▸");
    assert_eq!(marker.style.fg, Some(marker_fg));
    assert!(
        marker
            .style
            .add_modifier
            .contains(ratatui::style::Modifier::REVERSED),
        "marker dropped the row inversion: {:?}",
        marker.style
    );
}

#[test]
fn composer_title_reply_state_degrades_through_name_only_and_label() {
    let ta = TextArea::default();
    let mut view = composer_view(&ta);
    view.reply_author = Some("alice");
    assert_eq!(
        composer_title(&view, 100),
        "── Reply to @alice (Enter send, Alt+S stay, Alt+Enter/Ctrl+J newline, Esc cancel) "
    );
    // Far too narrow for even the shortest reply form → drops to " Reply ".
    // " Reply " = 7 cols → needs block_w ≥ 9.
    assert_eq!(composer_title(&view, 10), "── Reply ");
    assert_eq!(composer_title(&view, 9), "── Reply ");
    // " Esc " = 5 cols → needs block_w ≥ 7.
    assert_eq!(composer_title(&view, 8), "── Esc ");
    assert_eq!(composer_title(&view, 7), "── Esc ");
    assert_eq!(composer_title(&view, 6), "");
}

#[test]
fn composer_title_when_not_composing_shows_press_i_prompt() {
    let ta = TextArea::default();
    let mut view = composer_view(&ta);
    view.composing = false;
    assert_eq!(composer_title(&view, 30), "── Compose (press i) ");
    assert_eq!(composer_title(&view, 13), "── (press i) ");
    // " i " = 3 cols → needs block_w ≥ 5.
    assert_eq!(composer_title(&view, 5), "── i ");
    assert_eq!(composer_title(&view, 4), "");
}

#[test]
fn composer_title_never_truncates_across_block_widths() {
    use ratatui::{Terminal, backend::TestBackend};
    // Render the composer block at every block width where a non-empty
    // title is expected (≥7 for the " Esc " fallback). At each width,
    // confirm the picked title survives intact in the top border row.
    let ta = TextArea::default();
    let view = composer_view(&ta);
    for block_w in 7u16..=120 {
        let backend = TestBackend::new(block_w, 3);
        let mut terminal = Terminal::new(backend).expect("term");
        let expected_title = composer_title(&view, block_w);
        terminal
            .draw(|f| draw_composer_block(f, Rect::new(0, 0, block_w, 3), &view))
            .unwrap();
        let buf = terminal.backend().buffer();
        let row: String = (0..block_w)
            .map(|x| buf[(x, 0)].symbol().to_string())
            .collect();
        assert!(
            row.contains(&expected_title),
            "title {expected_title:?} truncated at block_w={block_w}: rendered {row:?}",
        );
    }
}

#[test]
fn reaction_picker_placeholder_uses_one_line() {
    let lines = reaction_picker_placeholder_lines(Style::default(), usize::MAX);
    assert_eq!(lines.len(), 1);

    let rendered: String = lines[0]
        .spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect();
    assert_eq!(
        rendered,
        "1 👍  2 🧡  3 😂  4 👀  5 🔥  6 🙌  7 🚀  8 🤔  9 💩  w 👋  0 icon  f list"
    );
}

#[test]
fn reaction_picker_placeholder_wraps_at_narrow_width() {
    let lines = reaction_picker_placeholder_lines(Style::default(), 48);
    assert_eq!(lines.len(), 2);
    let rendered: Vec<String> = lines
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect()
        })
        .collect();

    assert_eq!(
        rendered,
        vec![
            "1 👍  2 🧡  3 😂  4 👀  5 🔥  6 🙌  7 🚀  8 🤔",
            "9 💩  w 👋  0 icon  f list",
        ]
    );
}

#[test]
fn chat_composer_placeholder_counts_wrapped_reaction_picker_lines() {
    let ta = TextArea::default();
    let lines = chat_composer_placeholder_lines(&ta, false, true, 48);
    assert_eq!(lines, 2);
}

#[test]
fn reaction_picker_placeholder_keeps_custom_zero_choice_at_mid_width() {
    let lines = reaction_picker_placeholder_lines(Style::default(), 50);
    let rendered: String = lines
        .iter()
        .flat_map(|line| line.spans.iter())
        .map(|span| span.content.as_ref())
        .collect();

    assert!(
        rendered.contains("0 icon"),
        "custom icon reaction choice missing from {rendered:?}",
    );
}

#[test]
fn draw_composer_block_renders_reaction_picker_in_placeholder() {
    use ratatui::{Terminal, backend::TestBackend};

    let ta = TextArea::default();
    let mut view = composer_view(&ta);
    view.reaction_picker_active = true;
    view.composing = false;
    view.selected_message = true;

    let backend = TestBackend::new(96, 3);
    let mut terminal = Terminal::new(backend).expect("term");

    terminal
        .draw(|f| draw_composer_block(f, Rect::new(0, 0, 96, 3), &view))
        .unwrap();

    let buf = terminal.backend().buffer();
    let row_1: String = (0..96).map(|x| buf[(x, 1)].symbol().to_string()).collect();
    assert!(
        row_1.contains("1 👍"),
        "reaction choices missing from {row_1:?}",
    );
    assert!(
        row_1.contains("1 👍   2 🧡"),
        "reaction choices should preserve two separator spaces plus wide emoji padding: {row_1:?}",
    );
    assert!(
        row_1.contains("8 🤔"),
        "extended reaction choices missing from {row_1:?}",
    );
    assert!(
        row_1.contains("9 💩"),
        "ninth reaction choice missing from {row_1:?}",
    );
    assert!(
        row_1.contains("w 👋"),
        "wave reaction choice missing from {row_1:?}",
    );
    assert!(
        row_1.contains("0 icon"),
        "custom icon reaction choice missing from {row_1:?}",
    );
    assert!(
        row_1.contains("f list"),
        "reaction owner hint missing from {row_1:?}",
    );
    assert!(
        row_1.contains("0 icon  f list"),
        "reaction owner hint should preserve separator spacing after custom icon choice: {row_1:?}",
    );
}

#[test]
fn empty_composer_placeholder_is_dim_while_composing() {
    use ratatui::{Terminal, backend::TestBackend};

    let ta = TextArea::default();
    let view = composer_view(&ta);
    let placeholder = empty_composer_placeholder(&view, 20);
    let width = 20u16;
    let backend = TestBackend::new(width, 1);
    let mut terminal = Terminal::new(backend).expect("term");

    terminal
        .draw(|f| f.render_widget(placeholder, Rect::new(0, 0, width, 1)))
        .unwrap();

    let buf = terminal.backend().buffer();
    let rendered: String = (0..17).map(|x| buf[(x, 0)].symbol()).collect();
    assert_eq!(rendered, "Type a message...");
    assert_eq!(buf[(0, 0)].fg, theme::TEXT_DIM());
    assert!(
        buf[(0, 0)]
            .modifier
            .contains(ratatui::style::Modifier::REVERSED)
    );
    assert_eq!(buf[(1, 0)].fg, theme::TEXT_DIM());
}

#[test]
fn empty_composer_placeholder_uses_hint_text_when_not_composing() {
    use ratatui::{Terminal, backend::TestBackend};

    let ta = TextArea::default();
    let mut view = composer_view(&ta);
    view.composing = false;

    let expected =
        "Type a message · j/k select · Ctrl+] icon picker · or just ask @bot about anything";
    let width = expected.chars().count() as u16;
    let placeholder = empty_composer_placeholder(&view, width as usize);
    let backend = TestBackend::new(width, 1);
    let mut terminal = Terminal::new(backend).expect("term");

    terminal
        .draw(|f| f.render_widget(placeholder, Rect::new(0, 0, width, 1)))
        .unwrap();

    let buf = terminal.backend().buffer();
    let rendered: String = (0..width).map(|x| buf[(x, 0)].symbol()).collect();
    assert_eq!(rendered, expected);
    assert_eq!(buf[(0, 0)].fg, theme::TEXT_DIM());
}

#[test]
fn empty_composer_placeholder_names_the_gild_key_for_a_selected_message() {
    use ratatui::{Terminal, backend::TestBackend};

    let ta = TextArea::default();
    let mut view = composer_view(&ta);
    view.composing = false;
    view.selected_message = true;

    let expected = "f react · r reply · e edit · d delete · g gild · p profile · t translate · Enter jump to reply";
    let width = expected.chars().count() as u16;
    let placeholder = empty_composer_placeholder(&view, width as usize);
    let backend = TestBackend::new(width, 1);
    let mut terminal = Terminal::new(backend).expect("term");

    terminal
        .draw(|f| f.render_widget(placeholder, Rect::new(0, 0, width, 1)))
        .unwrap();

    let buf = terminal.backend().buffer();
    let rendered: String = (0..width).map(|x| buf[(x, 0)].symbol()).collect();
    assert_eq!(rendered, expected);
}

#[test]
fn empty_composer_placeholder_contextualizes_selected_image_message() {
    use ratatui::{Terminal, backend::TestBackend};

    let ta = TextArea::default();
    let mut view = composer_view(&ta);
    view.composing = false;
    view.selected_message = true;
    view.selected_image_message = true;

    let expected = "f react · r reply · e edit · d delete · p profile · c copy · Enter view image";
    let width = expected.chars().count() as u16;
    let placeholder = empty_composer_placeholder(&view, width as usize);
    let backend = TestBackend::new(width, 1);
    let mut terminal = Terminal::new(backend).expect("term");

    terminal
        .draw(|f| f.render_widget(placeholder, Rect::new(0, 0, width, 1)))
        .unwrap();

    let buf = terminal.backend().buffer();
    let rendered: String = (0..width).map(|x| buf[(x, 0)].symbol()).collect();
    assert_eq!(rendered, expected);
}

#[test]
fn rooms_scroll_keeps_selection_near_center() {
    // height=9 -> anchor row = 4, leaving context above and below.
    assert_eq!(rooms_scroll_for_selection(20, 9, Some(4)), 0);
    assert_eq!(rooms_scroll_for_selection(20, 9, Some(7)), 3);
    // Selections near the end clamp to max_scroll = total - height.
    assert_eq!(rooms_scroll_for_selection(20, 9, Some(19)), 11);
}

#[test]
fn rooms_scroll_with_no_selection_does_not_scroll() {
    assert_eq!(rooms_scroll_for_selection(50, 10, None), 0);
}

#[test]
fn rooms_scroll_when_content_fits_returns_zero() {
    assert_eq!(rooms_scroll_for_selection(5, 10, Some(4)), 0);
}

fn blank_rail_rows(total: usize, selected_row_index: Option<usize>) -> RoomListRows {
    RoomListRows {
        lines: vec![Line::default(); total],
        hit_slots: vec![None; total],
        selected_row_index,
    }
}

#[test]
fn rail_scroll_nudge_moves_off_the_selection_within_the_rows() {
    let rows = blank_rail_rows(20, Some(7));
    // Selection-centred start: row 3 (see rooms_scroll_keeps_selection_near_center).
    assert_eq!(room_rail_scroll(&rows, 9, 0), 3);
    assert_eq!(room_rail_scroll(&rows, 9, 3), 6);
    assert_eq!(room_rail_scroll(&rows, 9, -3), 0);
    // Either end clamps: max_scroll = 20 - 9.
    assert_eq!(room_rail_scroll(&rows, 9, 100), 11);
    assert_eq!(room_rail_scroll(&rows, 9, -100), 0);
}

#[test]
fn rail_scroll_nudge_is_inert_when_the_rail_fits() {
    let rows = blank_rail_rows(5, Some(4));
    assert_eq!(room_rail_scroll(&rows, 10, 6), 0);
    assert_eq!(room_rail_scroll(&rows, 10, -6), 0);
}

#[test]
fn room_list_hit_test_follows_the_rail_scroll_nudge() {
    let topic_room = |slug: String| ChatRoom {
        id: Uuid::now_v7(),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Topic(RoomVisibility::Public),
        auto_join: false,
        slug: Some(slug),
        permanent: false,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    };
    let rooms: Vec<_> = (0..40)
        .map(|i| (topic_room(format!("room-{i:02}")), Vec::new()))
        .collect();
    let selected = rooms[0].0.id;
    let mut rows_cache = ChatRowsCache::default();
    let usernames = HashMap::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let composer = TextArea::default();
    let profile_award_badges = HashMap::new();
    let news_composer = TextArea::default();
    let view = chat_view(
        &mut rows_cache,
        &rooms,
        Some(selected),
        &username_lookup,
        &countries,
        &message_reactions,
        &unread_counts,
        &bonsai_glyphs,
        &chat_badges,
        &profile_award_badges,
        &composer,
        &news_composer,
    );

    let area = Rect::new(1, 1, 74, 24);
    let rooms_area = room_list_area(area, chat_selection_mode(&view, area));
    let mut room_list_view = room_list_view_from_render_input(&view);
    let (list_area, _) = room_rail_split(rooms_area);
    let (base, max_scroll) = room_rail_scroll_bounds(rooms_area, &room_list_view);
    assert!(
        max_scroll > base + 5,
        "the rail must overflow for the nudge to show; base={base} max={max_scroll}"
    );
    let room_rows = build_cozy_room_rail_rows(&room_list_view, rooms_area.width.saturating_sub(2));
    let slot_at = |row: usize| room_rows.hit_slots.get(row).copied().flatten();

    // A room row lands under the pointer at its offset from the first visible
    // row: `base` untouched, `base + 5` once the rail is scrolled five rows.
    // Render and hit test read the same nudge, so they agree on the rows.
    for nudge in [0usize, 5] {
        room_list_view.rail_scroll_nudge = nudge as isize;
        let scroll = base + nudge;
        let row = (scroll..)
            .find(|row| slot_at(*row).is_some())
            .expect("a room row below the visible top");
        assert_eq!(
            room_list_hit_test(
                rooms_area,
                &room_list_view,
                list_area.x,
                list_area.y + (row - scroll) as u16
            ),
            slot_at(row),
            "nudge={nudge}"
        );
    }
}

#[test]
fn cozy_room_rail_displays_lounge() {
    let lounge = ChatRoom {
        id: Uuid::now_v7(),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Lounge,
        auto_join: true,
        slug: Some("lounge".to_string()),
        permanent: true,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    };
    let rooms = vec![(lounge.clone(), Vec::new())];
    let mut rows_cache = ChatRowsCache::default();
    let usernames = HashMap::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let composer = TextArea::default();
    let profile_award_badges = HashMap::new();
    let news_composer = TextArea::default();
    let view = chat_view(
        &mut rows_cache,
        &rooms,
        Some(lounge.id),
        &username_lookup,
        &countries,
        &message_reactions,
        &unread_counts,
        &bonsai_glyphs,
        &chat_badges,
        &profile_award_badges,
        &composer,
        &news_composer,
    );

    let room_list_view = room_list_view_from_render_input(&view);
    let room_rows = build_cozy_room_rail_rows(&room_list_view, 40);
    let rendered = room_rows
        .lines
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect::<Vec<_>>();

    assert!(
        rendered.iter().any(|line| line.contains("lounge")),
        "expected room list to show lounge: {rendered:?}"
    );
}

#[test]
fn cozy_room_rail_keeps_directory_surfaces_out_of_home() {
    let rooms = Vec::new();
    let mut rows_cache = ChatRowsCache::default();
    let usernames = HashMap::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let composer = TextArea::default();
    let profile_award_badges = HashMap::new();
    let news_composer = TextArea::default();
    let view = chat_view(
        &mut rows_cache,
        &rooms,
        None,
        &username_lookup,
        &countries,
        &message_reactions,
        &unread_counts,
        &bonsai_glyphs,
        &chat_badges,
        &profile_award_badges,
        &composer,
        &news_composer,
    );

    let room_list_view = room_list_view_from_render_input(&view);
    let room_rows = build_cozy_room_rail_rows(&room_list_view, 40);
    let hit_slots: Vec<_> = room_rows.hit_slots.into_iter().flatten().collect();

    assert_eq!(
        hit_slots,
        vec![RoomSlot::News, RoomSlot::Notifications, RoomSlot::Discover,]
    );
}

#[test]
fn cozy_room_rail_places_news_and_feeds_under_lounge_with_jump_keys() {
    let lounge = ChatRoom {
        id: Uuid::from_u128(1),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Lounge,
        auto_join: true,
        slug: Some("lounge".to_string()),
        permanent: true,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    };
    let rust = ChatRoom {
        id: Uuid::from_u128(2),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Topic(RoomVisibility::Public),
        auto_join: false,
        slug: Some("rust".to_string()),
        permanent: false,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    };
    let rooms = vec![(lounge.clone(), Vec::new()), (rust.clone(), Vec::new())];
    let mut rows_cache = ChatRowsCache::default();
    let usernames = HashMap::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let composer = TextArea::default();
    let profile_award_badges = HashMap::new();
    let news_composer = TextArea::default();
    let mut view = chat_view(
        &mut rows_cache,
        &rooms,
        None,
        &username_lookup,
        &countries,
        &message_reactions,
        &unread_counts,
        &bonsai_glyphs,
        &chat_badges,
        &profile_award_badges,
        &composer,
        &news_composer,
    );
    view.feeds_view.has_feeds = true;
    view.room_jump_active = true;

    let room_list_view = room_list_view_from_render_input(&view);
    let room_rows = build_cozy_room_rail_rows(&room_list_view, 40);
    let keyed_slots: Vec<_> = room_rows
        .lines
        .iter()
        .zip(room_rows.hit_slots.iter())
        .filter_map(|(line, slot)| slot.map(|slot| (slot, line_text(line))))
        .collect();

    assert_eq!(
        &keyed_slots[..6],
        &[
            (RoomSlot::Room(lounge.id), "a lounge".to_string()),
            (RoomSlot::News, "s news".to_string()),
            (RoomSlot::Feeds, "d rss".to_string()),
            (RoomSlot::Notifications, "f mentions".to_string()),
            // Discover ("+ browse rooms") is the last entry in Core, so the
            // topic rooms below it start one jump key later.
            (RoomSlot::Discover, "g + browse rooms".to_string()),
            (RoomSlot::Room(rust.id), "h rust".to_string()),
        ]
    );
}

#[test]
fn cozy_room_rail_shows_section_keys_when_fold_prefix_is_armed() {
    let lounge = ChatRoom {
        id: Uuid::from_u128(1),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Lounge,
        auto_join: true,
        slug: Some("lounge".to_string()),
        permanent: true,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    };
    let rust = ChatRoom {
        id: Uuid::from_u128(2),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Topic(RoomVisibility::Public),
        auto_join: false,
        slug: Some("rust".to_string()),
        permanent: false,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    };
    let dm = ChatRoom {
        id: Uuid::from_u128(3),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Dm,
        auto_join: false,
        slug: None,
        permanent: false,
        language_code: None,
        dm_user_a: Some(Uuid::nil()),
        dm_user_b: Some(Uuid::from_u128(4)),
        topic: None,
        rules: None,
        created_by: None,
    };
    let rooms = vec![
        (lounge.clone(), Vec::new()),
        (rust.clone(), Vec::new()),
        (dm, Vec::new()),
    ];
    let favorite_room_ids = vec![lounge.id];
    let mut rows_cache = ChatRowsCache::default();
    let usernames = HashMap::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let composer = TextArea::default();
    let profile_award_badges = HashMap::new();
    let news_composer = TextArea::default();
    let mut view = chat_view(
        &mut rows_cache,
        &rooms,
        None,
        &username_lookup,
        &countries,
        &message_reactions,
        &unread_counts,
        &bonsai_glyphs,
        &chat_badges,
        &profile_award_badges,
        &composer,
        &news_composer,
    );
    view.favorite_room_ids = &favorite_room_ids;
    view.room_section_prefix_armed = true;

    let room_list_view = room_list_view_from_render_input(&view);
    let room_rows = build_cozy_room_rail_rows(&room_list_view, 40);
    let rendered = room_rows.lines.iter().map(line_text).collect::<Vec<_>>();

    for expected in [
        "[f] - favorites",
        "[o] - core",
        "[c] - channels",
        "[d] - dms",
    ] {
        assert!(
            rendered.iter().any(|line| line == expected),
            "expected {expected:?} in {rendered:?}"
        );
    }
}

fn rail_dm(id: u128, peer: Uuid) -> ChatRoom {
    ChatRoom {
        id: Uuid::from_u128(id),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Dm,
        auto_join: false,
        slug: None,
        permanent: false,
        language_code: None,
        dm_user_a: Some(Uuid::nil()),
        dm_user_b: Some(peer),
        topic: None,
        rules: None,
        created_by: None,
    }
}

fn rail_channel(id: u128, slug: &str) -> ChatRoom {
    ChatRoom {
        id: Uuid::from_u128(id),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Topic(RoomVisibility::Public),
        auto_join: false,
        slug: Some(slug.to_string()),
        permanent: false,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    }
}

#[test]
fn cozy_room_rail_lifts_unread_dms_above_channels() {
    let alice = Uuid::from_u128(101);
    let bob = Uuid::from_u128(102);
    let dm_alice = rail_dm(1, alice);
    let dm_bob = rail_dm(2, bob);
    let rust = rail_channel(3, "rust");
    let rooms = vec![
        (dm_alice.clone(), Vec::new()),
        (dm_bob.clone(), Vec::new()),
        (rust.clone(), Vec::new()),
    ];

    let mut rows_cache = ChatRowsCache::default();
    let usernames = HashMap::from([(alice, "alice".to_string()), (bob, "bob".to_string())]);
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::from([(dm_bob.id, 2)]);
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let composer = TextArea::default();
    let profile_award_badges = HashMap::new();
    let news_composer = TextArea::default();
    let view = chat_view(
        &mut rows_cache,
        &rooms,
        None,
        &username_lookup,
        &countries,
        &message_reactions,
        &unread_counts,
        &bonsai_glyphs,
        &chat_badges,
        &profile_award_badges,
        &composer,
        &news_composer,
    );

    let room_list_view = room_list_view_from_render_input(&view);
    let room_rows = build_cozy_room_rail_rows(&room_list_view, 40);
    let rendered: Vec<String> = room_rows.lines.iter().map(line_text).collect();
    let row_of = |slot: RoomSlot| {
        room_rows
            .hit_slots
            .iter()
            .position(|hit| *hit == Some(slot))
            .unwrap_or_else(|| panic!("{slot:?} missing from {rendered:?}"))
    };
    let header_of = |label: &str| {
        rendered
            .iter()
            .position(|line| strip_room_section_header_prefix(line) == label)
            .unwrap_or_else(|| panic!("{label:?} header missing from {rendered:?}"))
    };

    // The unread DM sits in its own group between Core and Channels; the read
    // one keeps the bottom of the rail.
    assert!(header_of("unread dms") < row_of(RoomSlot::Room(dm_bob.id)));
    assert!(row_of(RoomSlot::Room(dm_bob.id)) < header_of("channels"));
    assert!(header_of("channels") < row_of(RoomSlot::Room(rust.id)));
    assert!(header_of("dms") < row_of(RoomSlot::Room(dm_alice.id)));
}

/// A bright row means something happened lately. A channel silent for a
/// week keeps its count and draws like a read room; a DM never fades,
/// since it was written to you.
#[test]
fn cozy_room_rail_fades_unread_in_a_channel_silent_for_a_week() {
    let bob = Uuid::from_u128(102);
    let dm_bob = rail_dm(1, bob);
    let stale = rail_channel(2, "books");
    let fresh = rail_channel(3, "rust");
    let read = rail_channel(4, "nix");
    let rooms = vec![
        (dm_bob.clone(), Vec::new()),
        (stale.clone(), Vec::new()),
        (fresh.clone(), Vec::new()),
        (read.clone(), Vec::new()),
    ];

    let mut rows_cache = ChatRowsCache::default();
    let usernames = HashMap::from([(bob, "bob".to_string())]);
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::from([(dm_bob.id, 1), (stale.id, 3), (fresh.id, 2)]);
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let composer = TextArea::default();
    let profile_award_badges = HashMap::new();
    let news_composer = TextArea::default();
    let view = chat_view(
        &mut rows_cache,
        &rooms,
        None,
        &username_lookup,
        &countries,
        &message_reactions,
        &unread_counts,
        &bonsai_glyphs,
        &chat_badges,
        &profile_award_badges,
        &composer,
        &news_composer,
    );

    let now = DateTime::<Utc>::from_timestamp(1_800_000_000, 0).expect("a valid moment");
    let week = chrono::Duration::days(7);
    let room_last_message_at = HashMap::from([
        (dm_bob.id, Some(now - chrono::Duration::days(30))),
        (stale.id, Some(now - week)),
        (fresh.id, Some(now - week + chrono::Duration::seconds(1))),
        (read.id, Some(now - chrono::Duration::days(30))),
    ]);
    let room_list_view = ChatRoomListView {
        now,
        room_last_message_at: &room_last_message_at,
        ..room_list_view_from_render_input(&view)
    };
    let room_rows = build_cozy_room_rail_rows(&room_list_view, 40);
    // Per row: the name's colour, then the badge's text and colour.
    let drawn = |room_id: Uuid| {
        let row = room_rows
            .hit_slots
            .iter()
            .position(|hit| *hit == Some(RoomSlot::Room(room_id)))
            .expect("the room has a rail row");
        let spans = &room_rows.lines[row].spans;
        let badge = match spans.len() {
            1 => None,
            _ => spans
                .last()
                .map(|span| (span.content.to_string(), span.style.fg)),
        };
        (spans[0].style.fg, badge)
    };
    let badge = |text: &str, color| Some((text.to_string(), Some(color)));

    assert_eq!(
        [
            drawn(dm_bob.id),
            drawn(stale.id),
            drawn(fresh.id),
            drawn(read.id)
        ],
        [
            (Some(theme::TEXT()), badge("1", theme::AMBER_DIM())),
            (Some(theme::TEXT_DIM()), badge("3", theme::TEXT_FAINT())),
            (Some(theme::TEXT()), badge("2", theme::AMBER_DIM())),
            (Some(theme::TEXT_DIM()), None),
        ]
    );
}

#[test]
fn cozy_room_rail_hides_dm_with_ignored_peer() {
    let bob = Uuid::from_u128(102);
    let dm_bob = rail_dm(2, bob);
    let rooms = vec![(dm_bob.clone(), Vec::new())];

    let mut rows_cache = ChatRowsCache::default();
    let usernames = HashMap::from([(bob, "bob".to_string())]);
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::from([(dm_bob.id, 4)]);
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let composer = TextArea::default();
    let profile_award_badges = HashMap::new();
    let news_composer = TextArea::default();
    let ignored = HashSet::from([bob]);
    let mut view = chat_view(
        &mut rows_cache,
        &rooms,
        None,
        &username_lookup,
        &countries,
        &message_reactions,
        &unread_counts,
        &bonsai_glyphs,
        &chat_badges,
        &profile_award_badges,
        &composer,
        &news_composer,
    );
    view.ignored_user_ids = &ignored;

    let room_list_view = room_list_view_from_render_input(&view);
    let room_rows = build_cozy_room_rail_rows(&room_list_view, 40);
    let rendered: Vec<String> = room_rows.lines.iter().map(line_text).collect();

    // An ignored peer must not be able to resurface the DM, or its unread
    // badge, in the rail. Navigation already hides it.
    assert!(
        !room_rows
            .hit_slots
            .contains(&Some(RoomSlot::Room(dm_bob.id))),
        "ignored peer's dm rendered in {rendered:?}"
    );
    assert!(
        !rendered.iter().any(|line| line.contains("bob")),
        "ignored peer's dm rendered in {rendered:?}"
    );
}

/// Mirrors `visual_order_lists_only_live_streams`: a pending stream gets no
/// rail row, and with no live stream there is no stream section at all.
#[test]
fn cozy_room_rail_lists_only_live_streams() {
    let bob = Uuid::from_u128(102);
    let dm_bob = rail_dm(2, bob);
    let rooms = vec![(dm_bob.clone(), Vec::new())];

    let mut rows_cache = ChatRowsCache::default();
    let usernames = HashMap::from([(bob, "bob".to_string())]);
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let composer = TextArea::default();
    let profile_award_badges = HashMap::new();
    let news_composer = TextArea::default();
    let live = live_stream("bug hunt", "https://late.sh/live/abc");
    let mut pending = live_stream("warming up", "https://late.sh/live/def");
    pending.user_id = Uuid::from_u128(40);
    pending.username = "zed".to_string();
    pending.room_id = Uuid::from_u128(41);
    pending.live = false;

    let pending_only = [pending.clone()];
    let mut view = chat_view(
        &mut rows_cache,
        &rooms,
        None,
        &username_lookup,
        &countries,
        &message_reactions,
        &unread_counts,
        &bonsai_glyphs,
        &chat_badges,
        &profile_award_badges,
        &composer,
        &news_composer,
    );
    view.live_streams = &pending_only;
    let room_rows = build_cozy_room_rail_rows(&room_list_view_from_render_input(&view), 40);
    let rendered: Vec<String> = room_rows.lines.iter().map(line_text).collect();
    assert!(
        !room_rows
            .hit_slots
            .contains(&Some(RoomSlot::Room(pending.room_id))),
        "pending stream rendered in {rendered:?}"
    );
    assert!(
        !rendered.iter().any(|line| line.contains("stream")),
        "stream section rendered with no live stream in {rendered:?}"
    );

    let both = [live.clone(), pending.clone()];
    view.live_streams = &both;
    let room_rows = build_cozy_room_rail_rows(&room_list_view_from_render_input(&view), 40);
    let rendered: Vec<String> = room_rows.lines.iter().map(line_text).collect();
    assert!(
        room_rows
            .hit_slots
            .contains(&Some(RoomSlot::Room(live.room_id))),
        "live stream missing from {rendered:?}"
    );
    assert!(
        !room_rows
            .hit_slots
            .contains(&Some(RoomSlot::Room(pending.room_id))),
        "pending stream rendered in {rendered:?}"
    );
}

#[test]
fn room_section_header_parser_ignores_fold_key_hints() {
    assert_eq!(strip_room_section_header_prefix("[o] - core"), "core");
    assert_eq!(strip_room_section_header_prefix("- [o] core"), "core");
    assert_eq!(strip_room_section_header_prefix("+ dms"), "dms");
}

#[test]
fn cozy_room_rail_skips_game_rooms() {
    let lounge = ChatRoom {
        id: Uuid::now_v7(),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Lounge,
        auto_join: true,
        slug: Some("lounge".to_string()),
        permanent: true,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    };
    let game = ChatRoom {
        id: Uuid::now_v7(),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Game(RoomVisibility::Public),
        auto_join: false,
        slug: Some("bj-abc123".to_string()),
        permanent: false,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    };
    let rooms = vec![(lounge.clone(), Vec::new()), (game.clone(), Vec::new())];
    let mut rows_cache = ChatRowsCache::default();
    let usernames = HashMap::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let composer = TextArea::default();
    let profile_award_badges = HashMap::new();
    let news_composer = TextArea::default();
    let view = chat_view(
        &mut rows_cache,
        &rooms,
        Some(lounge.id),
        &username_lookup,
        &countries,
        &message_reactions,
        &unread_counts,
        &bonsai_glyphs,
        &chat_badges,
        &profile_award_badges,
        &composer,
        &news_composer,
    );

    let room_list_view = room_list_view_from_render_input(&view);
    let room_rows = build_cozy_room_rail_rows(&room_list_view, 40);

    assert!(!room_rows.hit_slots.contains(&Some(RoomSlot::Room(game.id))));
}

#[test]
fn room_list_hit_test_maps_public_room_row_to_room_slot() {
    let lounge = ChatRoom {
        id: Uuid::now_v7(),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Lounge,
        auto_join: true,
        slug: Some("lounge".to_string()),
        permanent: true,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    };
    let rust = ChatRoom {
        id: Uuid::now_v7(),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Topic(RoomVisibility::Public),
        auto_join: false,
        slug: Some("rust".to_string()),
        permanent: false,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    };
    let rooms = vec![(lounge.clone(), Vec::new()), (rust.clone(), Vec::new())];
    let mut rows_cache = ChatRowsCache::default();
    let usernames = HashMap::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let composer = TextArea::default();
    let profile_award_badges = HashMap::new();
    let news_composer = TextArea::default();
    let view = chat_view(
        &mut rows_cache,
        &rooms,
        Some(lounge.id),
        &username_lookup,
        &countries,
        &message_reactions,
        &unread_counts,
        &bonsai_glyphs,
        &chat_badges,
        &profile_award_badges,
        &composer,
        &news_composer,
    );

    let area = Rect::new(1, 1, 74, 30);
    let rooms_area = room_list_area(area, chat_selection_mode(&view, area));
    let room_list_view = room_list_view_from_render_input(&view);
    let inner = room_rail_inner_area(rooms_area);
    let hint_rows = build_rail_nav_hint_lines().len() as u16;
    let footer_reserve = hint_rows + 2;
    let list_area = if inner.height > footer_reserve + 2 {
        Layout::vertical([Constraint::Fill(1), Constraint::Length(footer_reserve)]).split(inner)[0]
    } else {
        inner
    };
    let room_rows = build_cozy_room_rail_rows(&room_list_view, rooms_area.width.saturating_sub(2));
    let rust_row = room_rows
        .hit_slots
        .iter()
        .position(|slot| *slot == Some(RoomSlot::Room(rust.id)))
        .expect("rust room row");

    assert_eq!(
        room_list_hit_test(
            rooms_area,
            &room_list_view,
            list_area.x,
            list_area.y + rust_row as u16
        ),
        Some(RoomSlot::Room(rust.id))
    );
    assert_eq!(
        room_list_hit_test(rooms_area, &room_list_view, list_area.x, list_area.y),
        None
    );
    assert!(room_list_panel_contains(
        rooms_area,
        &room_list_view,
        rooms_area.x,
        rooms_area.y
    ));
    assert!(!room_list_panel_contains(
        rooms_area,
        &room_list_view,
        rooms_area.right(),
        rooms_area.y
    ));
}

/// A room in the rail's `bumped` section opens on a click, the same as
/// `/join #slug` (user feedback: the rows only advertised the room). The
/// rows around it stay what they were.
#[test]
fn room_list_bumped_hit_test_names_the_clicked_bumped_room() {
    let lounge = ChatRoom {
        id: Uuid::now_v7(),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Lounge,
        auto_join: true,
        slug: Some("lounge".to_string()),
        permanent: true,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    };
    let rooms = vec![(lounge.clone(), Vec::new())];
    let mut rows_cache = ChatRowsCache::default();
    let usernames = HashMap::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let composer = TextArea::default();
    let profile_award_badges = HashMap::new();
    let news_composer = TextArea::default();
    let view = chat_view(
        &mut rows_cache,
        &rooms,
        Some(lounge.id),
        &username_lookup,
        &countries,
        &message_reactions,
        &unread_counts,
        &bonsai_glyphs,
        &chat_badges,
        &profile_award_badges,
        &composer,
        &news_composer,
    );
    let effects = HashMap::from([(
        Uuid::now_v7(),
        vec![ActiveChatRoomEffect {
            effect_kind: "room_bump".to_string(),
            source_sku: "chat_room_bump".to_string(),
            room_kind: RoomKind::Topic(RoomVisibility::Public),
            room_permanent: false,
            room_slug: Some("party".to_string()),
            ends_at: Utc::now() + chrono::Duration::hours(1),
        }],
    )]);
    let room_list_view = ChatRoomListView {
        active_room_effects: &effects,
        ..room_list_view_from_render_input(&view)
    };

    let area = Rect::new(1, 1, 74, 30);
    let rooms_area = room_list_area(area, chat_selection_mode(&view, area));
    let (list_area, _) = room_rail_split(rooms_area);
    let room_rows = build_cozy_room_rail_rows(&room_list_view, rooms_area.width.saturating_sub(2));
    let row_of = |text: &str| {
        room_rows
            .lines
            .iter()
            .position(|line| line_text(line).trim() == text)
            .unwrap_or_else(|| panic!("no rail row {text}")) as u16
    };
    let at = |row: u16| {
        room_list_bumped_hit_test(rooms_area, &room_list_view, list_area.x, list_area.y + row)
    };

    assert_eq!(
        (at(row_of("#party")), at(row_of("bumped"))),
        (Some("party".to_string()), None)
    );
}

// ── Mouse hit-test (author header segments) ──────────────────

#[test]
fn header_segments_bare_username_only() {
    let (prefix, segs) =
        build_author_prefix_and_segments(false, "alice", &[], None, None, None, &[]);
    assert_eq!(prefix, "alice");
    assert_eq!(segs.len(), 1);
    assert_eq!(segs[0].target, HeaderTarget::Profile);
    // column 0 is pad, prefix begins at 1.
    assert_eq!(segs[0].start_col, 1);
    assert_eq!(segs[0].end_col, 1 + 5); // "alice"
}

/// The marks widen the name's own click target and nothing else: the
/// profile is where their numbers live.
#[test]
fn header_segments_cover_the_ladder_marks_with_the_name() {
    let built = build_author_prefix_and_segments_with_chat_badges(AuthorPrefixInput {
        is_friend: false,
        author: "alice",
        title: None,
        milestone: None,
        ladder_marks: Some("◑ ✦"),
        special_badges: &[],
        chat_badges: &[],
        bonsai_glyph: Some("🌱"),
        profile_award_badges: None,
        presence_badges: &[],
        runner_badge: None,
    });
    assert_eq!(built.prefix, "alice ◑ ✦ 🌱");
    assert_eq!(built.author_range, (0, 5));
    assert_eq!(
        built.marks_range,
        Some((5, 13)),
        "the leading space, two three-byte glyphs and the space between them"
    );
    assert_eq!(built.segments.len(), 2);
    assert_eq!(built.segments[0].target, HeaderTarget::Profile);
    assert_eq!(
        (built.segments[0].start_col, built.segments[0].end_col),
        (1, 10)
    );
    assert_eq!(
        built.segments[1].start_col, 11,
        "the bonsai follows the gap"
    );
}

#[test]
fn build_author_prefix_matches_legacy_formatter_across_combinations() {
    // The legacy `format_author_badge_suffix` is kept under #[cfg(test)]
    // precisely to pin this byte-identity invariant: whatever pieces
    // the production builder emits must concatenate to exactly the
    // same prefix string the legacy `format!(...)` block produced.
    let assert_matches =
        |is_friend: bool, author: &str, sp: &[&str], cb: Option<&str>, bg: Option<&str>| {
            let suffix = format_author_badge_suffix(sp, cb, bg);
            let legacy = if is_friend {
                format!("{FRIEND_BADGE} {author}{suffix}")
            } else {
                format!("{author}{suffix}")
            };
            let (built, _) =
                build_author_prefix_and_segments(is_friend, author, sp, cb, bg, None, &[]);
            assert_eq!(
                built, legacy,
                "case {is_friend} {author:?} {sp:?} {cb:?} {bg:?}"
            );
        };
    assert_matches(false, "alice", &[], None, None);
    assert_matches(true, "alice", &[], None, None);
    assert_matches(false, "alice", &["mod", "dev"], None, None);
    assert_matches(false, "alice", &[], Some("🐱"), None);
    assert_matches(false, "alice", &[], None, Some("🌱"));
    assert_matches(false, "alice", &[], Some("🐱"), Some("🌱"));
    assert_matches(true, "alice", &["mod"], Some("🐱"), Some("🌱"));
}

#[test]
fn header_segments_full_label_orders_special_bonsai_store() {
    // alice ★ + author + " mod bonsai 🐱"
    // (special "mod", bonsai "bonsai", store "🐱")
    let (prefix, segs) = build_author_prefix_and_segments(
        true,
        "alice",
        &["mod"],
        Some("🐱"),
        Some("bonsai"),
        None,
        &[],
    );
    // Sanity: the legacy formatter produces the same suffix shape.
    let legacy = format!(
        "{FRIEND_BADGE} alice{}",
        format_author_badge_suffix(&["mod"], Some("🐱"), Some("bonsai"))
    );
    assert_eq!(prefix, legacy);

    // Profile-classified segments: friend badge, author, "mod", "bonsai".
    let profiles: Vec<_> = segs
        .iter()
        .filter(|s| s.target == HeaderTarget::Profile)
        .collect();
    assert_eq!(profiles.len(), 4);

    // Exactly one StoreBadge segment, sitting after "bonsai".
    let stores: Vec<_> = segs
        .iter()
        .filter(|s| s.target == HeaderTarget::StoreBadge)
        .collect();
    assert_eq!(stores.len(), 1);
    let store = stores[0];
    // The store segment's start col must equal the prefix-relative
    // offset of the chat-badge emoji (column 0 is the pad cell).
    let expected_store_offset = 1
        + text_layout::width(FRIEND_BADGE) as u16
        + 1
        + text_layout::width("alice") as u16
        + 1
        + text_layout::width("mod") as u16
        + text_layout::width(AUTHOR_BADGE_SEPARATOR) as u16
        + text_layout::width("bonsai") as u16
        + text_layout::width(AUTHOR_BADGE_SEPARATOR) as u16;
    assert_eq!(store.start_col, expected_store_offset);
    assert_eq!(
        store.end_col,
        expected_store_offset + text_layout::width("🐱") as u16
    );
}

#[test]
fn header_segments_skip_empty_badges() {
    // Empty special/store/bonsai entries should be dropped — they
    // would render as zero-width but a hit-test range of (col, col)
    // would never match anything, so don't emit them.
    let (_prefix, segs) = build_author_prefix_and_segments(
        false,
        "alice",
        &["", "mod"],
        Some(""),
        Some(""),
        None,
        &[],
    );
    // 1 author + 1 special "mod" = 2 segments. No store, no bonsai.
    assert_eq!(segs.len(), 2);
    assert!(segs.iter().all(|s| s.target == HeaderTarget::Profile));
    assert!(segs.iter().any(|s| s.end_col - s.start_col == 3)); // "mod"
}

#[test]
fn header_segments_bonsai_then_store_without_specials() {
    let (_prefix, segs) =
        build_author_prefix_and_segments(false, "bob", &[], Some("🐱"), Some("🌱"), None, &[]);
    // author (Profile), bonsai (Profile), store (StoreBadge).
    assert_eq!(segs.len(), 3);
    assert_eq!(segs[0].target, HeaderTarget::Profile);
    assert_eq!(segs[1].target, HeaderTarget::Profile);
    assert_eq!(segs[2].target, HeaderTarget::StoreBadge);
    // Bonsai and store are separated by `AUTHOR_BADGE_SEPARATOR`, so their
    // ranges must not abut.
    assert!(segs[2].start_col > segs[1].end_col);
}

#[test]
fn header_segments_put_monthly_awards_after_author() {
    let (prefix, segs) = build_author_prefix_and_segments(
        false,
        "alice",
        &["mod"],
        Some("shop"),
        Some("bonsai"),
        Some("AW1 CHIP2 SN3"),
        &[],
    );

    assert_eq!(prefix, "alice [AW1 CHIP2 SN3] mod bonsai shop");
    assert_eq!(segs.len(), 5);
    assert_eq!(segs[0].target, HeaderTarget::Profile);
    assert_eq!(segs[1].target, HeaderTarget::Profile);
    assert_eq!(segs[2].target, HeaderTarget::Profile);
    assert_eq!(segs[3].target, HeaderTarget::Profile);
    assert_eq!(segs[4].target, HeaderTarget::StoreBadge);

    let expected_awards_offset = 1 + text_layout::width("alice ") as u16;
    assert_eq!(segs[1].start_col, expected_awards_offset);
    assert_eq!(
        segs[1].end_col,
        expected_awards_offset + text_layout::width("[AW1 CHIP2 SN3]") as u16
    );
}

#[test]
fn header_segments_split_chat_flag_from_regular_badge() {
    let chat_badges = [
        (HeaderTarget::StoreBadge, "🐱"),
        (HeaderTarget::StoreFlag, "US"),
    ];
    let AuthorPrefix {
        marks_range: _,
        prefix,
        segments: segs,
        author_range,
        title_range,
        runner_range: _,
    } = build_author_prefix_and_segments_with_chat_badges(AuthorPrefixInput {
        ladder_marks: None,
        is_friend: false,
        author: "bob",
        title: None,
        milestone: None,
        special_badges: &[],
        chat_badges: &chat_badges,
        bonsai_glyph: None,
        profile_award_badges: None,
        presence_badges: &[],
        runner_badge: None,
    });
    assert_eq!(prefix, "bob 🐱 US");
    assert_eq!(author_range, (0, 3));
    assert_eq!(title_range, None);
    assert_eq!(segs.len(), 3);
    assert_eq!(segs[0].target, HeaderTarget::Profile);
    assert_eq!(segs[1].target, HeaderTarget::StoreBadge);
    assert_eq!(segs[2].target, HeaderTarget::StoreFlag);
}

/// The whole point of a burn milestone: a hundred-chip rental cannot cover
/// it. Badge, flag, and milestone all show at once, in that order, and the
/// milestone clicks through to the tab that sells it rather than to Badges.
#[test]
fn header_segments_show_a_burn_milestone_on_top_of_a_rented_badge_and_flag() {
    let chat_badges = [
        (HeaderTarget::StoreBadge, "\u{1F431}"),
        (HeaderTarget::StoreFlag, "US"),
    ];
    let AuthorPrefix {
        marks_range: _,
        prefix,
        segments: segs,
        author_range: _,
        title_range: _,
        runner_range: _,
    } = build_author_prefix_and_segments_with_chat_badges(AuthorPrefixInput {
        ladder_marks: None,
        is_friend: false,
        author: "bob",
        title: None,
        milestone: Some("\u{1F30B}"),
        special_badges: &[],
        chat_badges: &chat_badges,
        bonsai_glyph: None,
        profile_award_badges: None,
        presence_badges: &[],
        runner_badge: None,
    });
    assert_eq!(prefix, "bob \u{1F431} US \u{1F30B}");
    assert_eq!(segs.len(), 4);
    assert_eq!(segs[0].target, HeaderTarget::Profile);
    assert_eq!(segs[1].target, HeaderTarget::StoreBadge);
    assert_eq!(segs[2].target, HeaderTarget::StoreFlag);
    assert_eq!(segs[3].target, HeaderTarget::StoreMilestone);
}

/// A milestone owner who rents nothing still wears it, and it never displaces
/// a title: that is a mark on the name, this is a badge.
#[test]
fn header_prefix_wears_a_milestone_with_no_rentals_at_all() {
    let AuthorPrefix {
        marks_range: _,
        prefix,
        segments: segs,
        author_range: _,
        title_range: _,
        runner_range: _,
    } = build_author_prefix_and_segments_with_chat_badges(AuthorPrefixInput {
        ladder_marks: None,
        is_friend: false,
        author: "bob",
        title: Some("the night clerk"),
        milestone: Some("\u{1F9E8}"),
        special_badges: &[],
        chat_badges: &[],
        bonsai_glyph: None,
        profile_award_badges: None,
        presence_badges: &[],
        runner_badge: None,
    });
    assert_eq!(prefix, "bob, the night clerk \u{1F9E8}");
    assert_eq!(segs.len(), 2);
    assert_eq!(segs[1].target, HeaderTarget::StoreMilestone);
}

#[test]
fn header_prefix_puts_a_rented_title_between_the_name_and_the_badges() {
    let chat_badges = [(HeaderTarget::StoreBadge, "🐱")];
    let AuthorPrefix {
        marks_range: _,
        prefix,
        segments: segs,
        author_range,
        title_range,
        runner_range: _,
    } = build_author_prefix_and_segments_with_chat_badges(AuthorPrefixInput {
        ladder_marks: None,
        is_friend: false,
        author: "bob",
        title: Some("the insufferable"),
        milestone: None,
        special_badges: &[],
        chat_badges: &chat_badges,
        bonsai_glyph: None,
        profile_award_badges: None,
        presence_badges: &[],
        runner_badge: None,
    });
    assert_eq!(prefix, "bob, the insufferable 🐱");
    assert_eq!(author_range, (0, 3));
    // The title starts where the name ends, so the two runs stay adjacent.
    assert_eq!(title_range, Some((3, 21)));
    assert_eq!(&prefix[3..21], ", the insufferable");
    // The title carries no clickable segment; the badge keeps its own, and
    // its column has moved past the title.
    assert_eq!(segs.len(), 2);
    assert_eq!(segs[0].target, HeaderTarget::Profile);
    assert_eq!(segs[1].target, HeaderTarget::StoreBadge);
    assert_eq!(segs[1].start_col, 23);

    // A blank title is not a title: nothing is printed and no range is set.
    let AuthorPrefix {
        marks_range: _,
        prefix,
        title_range,
        ..
    } = build_author_prefix_and_segments_with_chat_badges(AuthorPrefixInput {
        ladder_marks: None,
        is_friend: false,
        author: "bob",
        title: Some("   "),
        milestone: None,
        special_badges: &[],
        chat_badges: &[],
        bonsai_glyph: None,
        profile_award_badges: None,
        presence_badges: &[],
        runner_badge: None,
    });
    assert_eq!(prefix, "bob");
    assert_eq!(title_range, None);
}

#[test]
fn header_prefix_orders_all_badge_classes() {
    let chat_badges = [
        (HeaderTarget::StoreBadge, "badge"),
        (HeaderTarget::StoreFlag, "flag"),
    ];
    let prefix = build_author_prefix_and_segments_with_chat_badges(AuthorPrefixInput {
        ladder_marks: None,
        is_friend: false,
        author: "alice",
        title: None,
        milestone: None,
        special_badges: &["mod", "developer", "artist"],
        chat_badges: &chat_badges,
        bonsai_glyph: Some("bonsai"),
        profile_award_badges: Some("AW1 CHIP2"),
        presence_badges: &["brb"],
        runner_badge: None,
    })
    .prefix;

    assert_eq!(
        prefix,
        "alice [AW1 CHIP2] mod developer artist bonsai badge flag brb"
    );
}

/// On the wire the runner badge opens the badge stack, right after the
/// name's own decorations, and its range covers the space that opens the
/// stack so the painter finds it adjacent to the title.
#[test]
fn header_prefix_leads_the_badge_stack_with_the_runner_badge() {
    let AuthorPrefix {
        marks_range: _,
        prefix,
        segments,
        title_range,
        runner_range,
        ..
    } = build_author_prefix_and_segments_with_chat_badges(AuthorPrefixInput {
        ladder_marks: None,
        is_friend: false,
        author: "mira",
        title: Some("the night clerk"),
        milestone: None,
        special_badges: &["mod"],
        chat_badges: &[],
        bonsai_glyph: None,
        profile_award_badges: None,
        presence_badges: &[],
        runner_badge: Some("▚7"),
    });

    assert_eq!(prefix, "mira, the night clerk ▚7 mod");
    let (_, title_end) = title_range.expect("title range");
    assert_eq!(runner_range, Some((title_end, title_end + " ▚7".len())));
    assert_eq!(&prefix[title_end..title_end + " ▚7".len()], " ▚7");
    // The badge is clickable like every other badge: it opens the profile.
    assert_eq!(segments.len(), 3);
    assert_eq!(segments[1].target, HeaderTarget::Profile);
    assert_eq!(
        segments[1].start_col,
        1 + "mira, the night clerk ".len() as u16
    );
}

#[test]
fn chat_badge_display_parts_put_store_badge_before_flag() {
    let parts = chat_badge_display_parts("🇺🇸 🐱", false);
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].0, HeaderTarget::StoreBadge);
    assert_eq!(parts[0].1, "🐱");
    assert_eq!(parts[1].0, HeaderTarget::StoreFlag);
    assert_eq!(parts[1].1, "🇺🇸");

    let fallback_parts = chat_badge_display_parts("🇺🇸 🐱", true);
    assert_eq!(fallback_parts[0].0, HeaderTarget::StoreBadge);
    assert_eq!(fallback_parts[0].1, "🐱");
    assert_eq!(fallback_parts[1].0, HeaderTarget::StoreFlag);
    assert_eq!(fallback_parts[1].1, "US");
}

#[test]
fn rented_badges_use_emoji_presentation_before_header_measurement() {
    let parts = chat_badge_display_parts("🇺🇸 🌪", false);
    assert_eq!(parts[0].0, HeaderTarget::StoreBadge);
    assert_eq!(parts[0].1, "🌪️");
    assert_eq!(parts[1].0, HeaderTarget::StoreFlag);
    assert_eq!(parts[1].1, "🇺🇸");
    assert_eq!(chat_badge_display("🌨", false), "🌨️");
    let fallback = chat_badge_display_parts("🇺🇸 🌪", true);
    assert_eq!(fallback[0].1, "🌪️");
    assert_eq!(fallback[1].1, "US");
}

#[test]
fn visible_chat_rows_pads_top_with_none_hits() {
    // Three rows of content into a viewport of height 5 ⇒ two
    // leading padding rows whose hit kind must be `None`.
    let message_id = Uuid::now_v7();
    let cache = ChatRowsCache {
        all_rows: vec![
            Line::from(Span::raw("alice")),
            Line::from(Span::raw("hello")),
            Line::from(Span::raw("world")),
        ],
        row_message: vec![Some(message_id), Some(message_id), Some(message_id)],
        row_kind: vec![RowKindLite::Header, RowKindLite::Body, RowKindLite::Body],
        header_segments: {
            let mut m = HashMap::new();
            m.insert(
                message_id,
                vec![HeaderSegment {
                    start_col: 1,
                    end_col: 6,
                    target: HeaderTarget::Profile,
                }],
            );
            m
        },
        ..Default::default()
    };

    let visible = visible_chat_rows(&cache, None, None, 5, None);
    assert_eq!(visible.lines.len(), 5);
    assert_eq!(visible.hits.len(), 5);
    // Top two are padding.
    assert!(matches!(visible.hits[0].kind, ChatRowKind::None));
    assert!(visible.hits[0].message_id.is_none());
    assert!(matches!(visible.hits[1].kind, ChatRowKind::None));
    // Then header, body, body.
    assert!(matches!(visible.hits[2].kind, ChatRowKind::Header(_)));
    assert_eq!(visible.hits[2].message_id, Some(message_id));
    assert!(matches!(visible.hits[3].kind, ChatRowKind::Body));
    assert!(matches!(visible.hits[4].kind, ChatRowKind::Body));
}

fn room_with_info(topic: Option<&str>, rules: Option<&str>) -> ChatRoom {
    ChatRoom {
        id: Uuid::now_v7(),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Topic(RoomVisibility::Public),
        auto_join: false,
        slug: Some("book-club".to_string()),
        permanent: false,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: topic.map(str::to_string),
        rules: rules.map(str::to_string),
        created_by: None,
    }
}

fn row_text(buf: &ratatui::buffer::Buffer, y: u16, width: u16) -> String {
    (0..width)
        .map(|x| buf[(x, y)].symbol().to_string())
        .collect()
}

#[test]
fn room_header_puts_the_topic_left_and_the_rules_hint_right() {
    use ratatui::{Terminal, backend::TestBackend, layout::Rect};
    let room = room_with_info(Some("We read sci-fi"), Some("Be kind"));
    let mut terminal = Terminal::new(TestBackend::new(40, 20)).expect("term");
    let area = Rect::new(0, 0, 40, 20);
    let mut remaining = area;
    terminal
        .draw(|f| {
            remaining = super::draw_room_header(
                f,
                area,
                super::RoomHeader {
                    messages_in_use: false,
                    drawn: None,
                    video: None,
                    keys: crate::app::video::state::StreamKeys::Unavailable,
                    stream: None,
                    voice: None,
                    row: super::room_topic(&room).map(|text| super::TopicRow {
                        text,
                        has_rules: super::room_has_rules(&room),
                    }),
                },
            )
        })
        .unwrap();

    assert_eq!(remaining.y, 2, "the topic row plus the rule closing it off");
    assert_eq!(remaining.height, 18);

    // Header rows keep the messages' side padding: the text starts in the
    // column after the rows' pad cell, and the hint stops one short of the
    // edge.
    let buf = terminal.backend().buffer();
    assert_eq!(
        row_text(buf, 0, 40),
        format!(" We read sci-fi{}/rules ", " ".repeat(18))
    );
    assert!(
        row_text(buf, 1, 40).starts_with('\u{2500}'),
        "the block is closed off from the messages"
    );
}

#[test]
fn room_header_is_absent_without_a_topic_or_voice() {
    use ratatui::{Terminal, backend::TestBackend, layout::Rect};
    let room = room_with_info(None, Some("Be kind"));
    let mut terminal = Terminal::new(TestBackend::new(40, 20)).expect("term");
    let area = Rect::new(0, 0, 40, 20);
    let mut remaining = area;
    terminal
        .draw(|f| {
            remaining = super::draw_room_header(
                f,
                area,
                super::RoomHeader {
                    messages_in_use: false,
                    drawn: None,
                    video: None,
                    keys: crate::app::video::state::StreamKeys::Unavailable,
                    stream: None,
                    voice: None,
                    row: super::room_topic(&room).map(|text| super::TopicRow {
                        text,
                        has_rules: super::room_has_rules(&room),
                    }),
                },
            )
        })
        .unwrap();
    assert_eq!(remaining, area, "nothing to show, no rows taken");
}

/// A session watching the stream of `live_stream_view`'s room, inline.
fn watching_inline() -> crate::app::video::state::State {
    use crate::app::video::state::{LiveTicket, State, WatchRequest, WatchSource};
    let mut video = State::default();
    video.open_player(
        WatchRequest {
            source: WatchSource::LiveStream(LiveTicket {
                room_id: Uuid::from_u128(8),
                stream_id: "abc123".to_string(),
                watcher_id: "cli-1".to_string(),
                livekit_url: "wss://rtc.late.sh".to_string(),
                token: "jwt".to_string(),
                voices: true,
            }),
            url: "https://late.sh/live/abc123".to_string(),
            title: "hacking on late".to_string(),
            author: "mat".to_string(),
            shared_at: chrono::Utc::now(),
        },
        None,
        std::time::Instant::now(),
    );
    video.begin_frame();
    video
}

/// A stream playing inline takes its rows between the header and the
/// messages: a black rectangle as wide as the pane, the small strip a
/// stream opens at, a rule under it, and the chat keeps the rest. The
/// player hears exactly where the rectangle is (the CLI draws there), and
/// the frame records the live stream room it drew, which is what lets a
/// stream start by itself.
#[test]
fn room_header_seats_an_inline_stream_above_the_messages() {
    use ratatui::{Terminal, backend::TestBackend, layout::Rect};
    let video = watching_inline();
    let drawn = std::cell::Cell::new(None);
    let stream = live_stream_view("https://late.sh/live/abc123");
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).expect("term");
    let area = Rect::new(0, 0, 120, 40);
    let mut remaining = area;
    terminal
        .draw(|f| {
            remaining = super::draw_room_header(
                f,
                area,
                super::RoomHeader {
                    messages_in_use: false,
                    drawn: Some(&drawn),
                    video: video
                        .inline_slot()
                        .and_then(|slot| slot.in_room(stream.room_id)),
                    keys: crate::app::video::state::StreamKeys::Unavailable,
                    stream: Some(&stream),
                    voice: None,
                    row: None,
                },
            )
        })
        .unwrap();

    // Stream row, its closing rule, 10 picture rows, the rule under them.
    let slot = video.inline_slot().expect("inline");
    assert_eq!(slot.body(), Rect::new(0, 2, 120, 10));
    assert_eq!(remaining, Rect::new(0, 13, 120, 27));
    assert_eq!(
        drawn.get(),
        Some(stream.room_id),
        "where a stream may start"
    );

    let buf = terminal.backend().buffer();
    assert!(row_text(buf, 7, 120).contains("connecting…"));
    assert!(row_text(buf, 12, 120).starts_with('\u{2500}'));
}

/// F4 walks the picture through its four sizes, from small where it
/// opens: a ten-row strip; mid, 16:9 over the messages; full, every row
/// under the header, with no rule and no rows left for the messages; off,
/// none and no rule either. A frame that needs the messages' rows (an
/// overlay, the composer's suggestions, a selected message) gets them from
/// a full picture for as long as it does, while the header goes on saying
/// where F4 stands.
#[test]
fn f4_walks_an_inline_stream_through_its_sizes() {
    use ratatui::{Terminal, backend::TestBackend, layout::Rect};
    let mut video = watching_inline();
    let stream = live_stream_view("https://late.sh/live/abc123");
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).expect("term");
    let area = Rect::new(0, 0, 120, 40);
    // The picture's rectangle, the rows the messages keep, the stream row.
    let mut draw = |video: &crate::app::video::state::State, messages_in_use: bool| {
        video.begin_frame();
        let mut remaining = area;
        terminal
            .draw(|f| {
                remaining = super::draw_room_header(
                    f,
                    area,
                    super::RoomHeader {
                        drawn: None,
                        video: video
                            .inline_slot()
                            .and_then(|slot| slot.in_room(stream.room_id)),
                        messages_in_use,
                        keys: crate::app::video::state::StreamKeys::Playing(None),
                        stream: Some(&stream),
                        voice: None,
                        row: None,
                    },
                )
            })
            .unwrap();
        (
            video.inline_slot().expect("inline").body(),
            remaining,
            row_text(terminal.backend().buffer(), 0, 120),
        )
    };

    let small = (Rect::new(0, 2, 120, 10), Rect::new(0, 13, 120, 27));
    let (picture, messages, hint) = draw(&video, false);
    assert_eq!((picture, messages), small);
    assert!(hint.contains("F4 picture: small"), "{hint:?}");

    let mid = (Rect::new(0, 2, 120, 22), Rect::new(0, 25, 120, 15));
    assert!(video.cycle_picture().is_some());
    let (picture, messages, hint) = draw(&video, false);
    assert_eq!((picture, messages), mid);
    assert!(hint.contains("F4 picture: mid"), "{hint:?}");

    assert!(video.cycle_picture().is_some());
    let (picture, messages, hint) = draw(&video, false);
    assert_eq!(
        (picture, messages),
        (Rect::new(0, 2, 120, 38), Rect::new(0, 40, 120, 0)),
        "every row under the header, none for the messages"
    );
    assert!(hint.contains("F4 picture: full"), "{hint:?}");

    let (picture, messages, hint) = draw(&video, true);
    assert_eq!((picture, messages), mid, "the frame needs the rows");
    assert!(
        hint.contains("F4 picture: full"),
        "the choice stands: {hint:?}"
    );

    assert!(video.cycle_picture().is_some());
    let (picture, messages, hint) = draw(&video, false);
    assert_eq!(
        (picture, messages),
        (Rect::new(0, 2, 120, 0), Rect::new(0, 2, 120, 38)),
        "no picture and no rule: the messages start under the header"
    );
    assert!(hint.contains("F4 picture: off"), "{hint:?}");

    assert!(video.cycle_picture().is_some());
    let (picture, messages, _) = draw(&video, false);
    assert_eq!((picture, messages), small);
}

/// A pane with one row and no room for a picture keeps that row for its
/// messages: the followed stream's line does not take the last of them.
#[test]
fn a_followed_stream_leaves_a_one_row_pane_to_its_messages() {
    use crate::app::video::state::StreamKeys;
    use crate::paired_clients::StreamSound;
    use ratatui::{Terminal, backend::TestBackend, layout::Rect};
    let video = watching_inline();
    let mut terminal = Terminal::new(TestBackend::new(120, 4)).expect("term");
    let mut left_for_messages = |area: Rect| {
        video.begin_frame();
        let mut remaining = area;
        terminal
            .draw(|f| {
                remaining = super::draw_room_header(
                    f,
                    area,
                    super::RoomHeader {
                        drawn: None,
                        video: video
                            .inline_slot()
                            .and_then(|slot| slot.in_room(Uuid::from_u128(77))),
                        messages_in_use: true,
                        keys: StreamKeys::Playing(Some(StreamSound::Stream)),
                        stream: None,
                        voice: None,
                        row: None,
                    },
                )
            })
            .unwrap();
        remaining
    };
    let one_row = Rect::new(0, 0, 120, 1);
    assert_eq!(left_for_messages(one_row), one_row);
    // Two rows: the line, and a row of messages under it.
    assert_eq!(
        left_for_messages(Rect::new(0, 0, 120, 2)),
        Rect::new(0, 1, 120, 1)
    );
}

/// A stream follows the user into any other room's pane, where it opens
/// small. That room has no stream row, so one line under the picture says
/// whose stream it is and where the two keys stand, and it keeps its row
/// through every size, off included: nothing else there says a stream is
/// playing. A full picture stops one row short for it.
#[test]
fn a_stream_followed_into_another_room_sits_over_its_own_line() {
    use crate::app::video::state::StreamKeys;
    use crate::paired_clients::StreamSound;
    use ratatui::{Terminal, backend::TestBackend, layout::Rect};
    let mut video = watching_inline();
    let elsewhere = Uuid::from_u128(77);
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).expect("term");
    let area = Rect::new(0, 0, 120, 40);
    // The picture's rectangle, the rows the messages keep, the row under
    // the picture.
    let mut draw = |video: &crate::app::video::state::State, keys| {
        video.begin_frame();
        let mut remaining = area;
        terminal
            .draw(|f| {
                remaining = super::draw_room_header(
                    f,
                    area,
                    super::RoomHeader {
                        drawn: None,
                        video: video.inline_slot().and_then(|slot| slot.in_room(elsewhere)),
                        messages_in_use: false,
                        keys,
                        stream: None,
                        voice: None,
                        row: None,
                    },
                )
            })
            .unwrap();
        let picture = video.inline_slot().expect("inline").body();
        let under = row_text(terminal.backend().buffer(), picture.bottom(), 120);
        (picture, remaining, under)
    };
    let keys = StreamKeys::Playing(Some(StreamSound::Stream));

    let (picture, messages, under) = draw(&video, keys);
    assert_eq!(
        (picture, messages),
        (Rect::new(0, 0, 120, 10), Rect::new(0, 11, 120, 29))
    );
    assert!(
        under.starts_with("── ● @mat live · F4 picture: small · F5 sound: stream ─"),
        "{under:?}"
    );
    assert!(under.ends_with('─'), "the rule runs to the edge: {under:?}");

    // A CLI that cannot switch the sound: no F5 to offer.
    let (_, _, under) = draw(&video, StreamKeys::Playing(None));
    assert!(
        under.starts_with("── ● @mat live · F4 picture: small ─"),
        "{under:?}"
    );

    assert!(video.cycle_picture().is_some());
    let (picture, messages, under) = draw(&video, keys);
    assert_eq!(
        (picture, messages),
        (Rect::new(0, 0, 120, 24), Rect::new(0, 25, 120, 15))
    );
    assert!(under.contains("F4 picture: mid"), "{under:?}");

    assert!(video.cycle_picture().is_some());
    let (picture, messages, under) = draw(&video, keys);
    assert_eq!(
        (picture, messages),
        (Rect::new(0, 0, 120, 39), Rect::new(0, 40, 120, 0)),
        "full leaves the line its row"
    );
    assert!(under.contains("F4 picture: full"), "{under:?}");

    assert!(video.cycle_picture().is_some());
    let (picture, messages, under) = draw(&video, keys);
    assert_eq!(
        (picture, messages),
        (Rect::new(0, 0, 120, 0), Rect::new(0, 1, 120, 39)),
        "off keeps the line and gives the rest back"
    );
    assert!(under.contains("@mat live · F4 picture: off"), "{under:?}");
}

/// The line under a followed stream gives up F5's part first in a narrow
/// pane, then F4's, and is a plain rule where not even the name fits.
#[test]
fn a_followed_streams_line_sheds_its_keys_before_its_name() {
    use crate::app::video::state::StreamKeys;
    use crate::paired_clients::StreamSound;
    let video = watching_inline();
    let seat = video
        .inline_slot()
        .and_then(|slot| slot.in_room(Uuid::from_u128(77)))
        .expect("a playing stream is seated anywhere");
    let line = |width| {
        super::followed_stream_line(seat, StreamKeys::Playing(Some(StreamSound::Music)), width)
            .to_string()
    };
    let rule = |cells: usize| "─".repeat(cells);
    assert_eq!(
        line(56),
        format!(
            "── ● @mat live · F4 picture: small · F5 sound: music {}",
            rule(3)
        )
    );
    assert_eq!(
        line(40),
        format!("── ● @mat live · F4 picture: small {}", rule(5))
    );
    assert_eq!(line(30), format!("── ● @mat live {}", rule(15)));
    assert_eq!(line(10), rule(10));
}

/// A pane too short for a picture worth drawing gives the stream no rows
/// and the chat keeps them all: the stream plays on with nothing to show.
#[test]
fn room_header_gives_a_stream_no_rows_in_a_pane_too_short_for_it() {
    use ratatui::{Terminal, backend::TestBackend, layout::Rect};
    let video = watching_inline();
    let drawn = std::cell::Cell::new(None);
    let stream = live_stream_view("https://late.sh/live/abc123");
    let mut terminal = Terminal::new(TestBackend::new(80, 12)).expect("term");
    let area = Rect::new(0, 0, 80, 12);
    let mut remaining = area;
    terminal
        .draw(|f| {
            remaining = super::draw_room_header(
                f,
                area,
                super::RoomHeader {
                    messages_in_use: false,
                    drawn: Some(&drawn),
                    video: video
                        .inline_slot()
                        .and_then(|slot| slot.in_room(stream.room_id)),
                    keys: crate::app::video::state::StreamKeys::Unavailable,
                    stream: Some(&stream),
                    voice: None,
                    row: None,
                },
            )
        })
        .unwrap();

    assert_eq!(remaining, Rect::new(0, 2, 80, 10), "the header only");
    assert!(video.inline_slot().expect("inline").body().is_empty());
}

#[test]
fn room_header_omits_the_hint_when_there_are_no_rules() {
    use ratatui::{Terminal, backend::TestBackend, layout::Rect};
    let room = room_with_info(Some("A cozy corner"), None);
    let mut terminal = Terminal::new(TestBackend::new(40, 20)).expect("term");
    let area = Rect::new(0, 0, 40, 20);
    terminal
        .draw(|f| {
            super::draw_room_header(
                f,
                area,
                super::RoomHeader {
                    messages_in_use: false,
                    drawn: None,
                    video: None,
                    keys: crate::app::video::state::StreamKeys::Unavailable,
                    stream: None,
                    voice: None,
                    row: super::room_topic(&room).map(|text| super::TopicRow {
                        text,
                        has_rules: super::room_has_rules(&room),
                    }),
                },
            );
        })
        .unwrap();
    let row = row_text(terminal.backend().buffer(), 0, 40);
    assert!(row.contains("A cozy corner"));
    assert!(!row.contains("/rules"));
}

fn live_stream(title: &str, watch_url: &str) -> crate::app::stream::registry::LiveStreamView {
    crate::app::stream::registry::LiveStreamView {
        user_id: Uuid::from_u128(1),
        username: "mat".to_string(),
        title: title.to_string(),
        room_id: Uuid::from_u128(2),
        voice_channel_id: Uuid::from_u128(3),
        stream_id: "s1".to_string(),
        live: true,
        went_live_at: None,
        watching: 3,
        watch_url: watch_url.to_string(),
    }
}

/// The rail row carries only the streamer and the watcher count in brackets:
/// the unread badge already sits on the right as a bare number, so the count
/// must not read as a second one, and the title stays in the stream header.
#[test]
fn stream_rail_label_is_the_username_and_a_bracketed_watcher_count() {
    // The 24-column rail leaves a label 17 cells with jump keys hidden.
    const LABEL_MAX: usize = 17;
    let mut stream = live_stream("bug hunt", "https://late.sh/live/abc");
    assert_eq!(
        super::stream_rail_label(&stream, false, LABEL_MAX),
        "▶ mat [3]"
    );
    // The stream this session is playing says so: it may be heard from
    // another room, and this row is where it is named.
    assert_eq!(
        super::stream_rail_label(&stream, true, LABEL_MAX),
        "♪ mat [3]"
    );

    // Zero watchers still shows the bracket, so the slot never jumps around.
    stream.watching = 0;
    assert_eq!(
        super::stream_rail_label(&stream, false, LABEL_MAX),
        "▶ mat [0]"
    );

    // Pending: no media yet, so no count to stand behind. The marker keeps
    // the bracket so it cannot pass for a clipped row.
    stream.live = false;
    stream.watching = 2;
    assert_eq!(
        super::stream_rail_label(&stream, false, LABEL_MAX),
        "▶ mat […]"
    );
}

/// A username can run 32 characters against a 17-cell label budget. The
/// row renderer clips from the right, which would eat the count first and
/// leave a live stream ending in the pending `…`. So the name is what
/// shortens, and the bracket is always the last thing on the row.
#[test]
fn stream_rail_label_shortens_the_username_and_keeps_the_watcher_count() {
    const LABEL_MAX: usize = 17;
    let mut stream = live_stream("bug hunt", "https://late.sh/live/abc");
    stream.username = "averyverylongstreamername".to_string();
    stream.watching = 12;

    let label = super::stream_rail_label(&stream, false, LABEL_MAX);
    assert_eq!(label, "▶ averyvery… [12]");
    assert_eq!(text_layout::width(label.as_str()), LABEL_MAX);

    // Two cells fewer while jump keys are shown: still the whole bracket.
    let label = super::stream_rail_label(&stream, false, LABEL_MAX - 2);
    assert_eq!(label, "▶ averyve… [12]");

    // Pending with a long name still reads as pending, not as clipped.
    stream.live = false;
    assert_eq!(
        super::stream_rail_label(&stream, false, LABEL_MAX),
        "▶ averyveryl… […]"
    );
}

/// A real stream id is 16 random bytes in base64url (`registry::capability_id`),
/// so `watch: <url>` plus its trailing cell runs 51 columns, wider than the
/// slack an ordinary chat pane has left over. The link is the point of the
/// row, so the title and then the watcher count yield to it; a budget guessed
/// ahead of the hint used to push the URL off the row entirely.
const REAL_WATCH_URL: &str = "https://late.sh/live/HdRl3AJfRhWc7_BdvUEFrQ";

#[test]
fn stream_header_clips_the_title_rather_than_drop_the_watch_url() {
    const WIDTH: usize = 110;
    let stream = live_stream(
        "a stream title long enough to swallow the whole row on its own, and then some",
        REAL_WATCH_URL,
    );

    let line = super::stream_header_line(
        &stream,
        crate::app::video::state::StreamKeys::Unavailable,
        None,
        WIDTH,
    );
    let text = line.to_string();
    assert!(text.contains(REAL_WATCH_URL), "the link survives: {text:?}");
    assert!(text.starts_with("● LIVE "), "{text:?}");
    assert!(text.contains('…'), "the title is what gives way: {text:?}");
    assert!(
        text.contains("· 3 watching"),
        "there is room for the count here: {text:?}"
    );
    // The hint's own trailing cell is still the last thing on the row, so the
    // URL never ends flush against whatever the terminal paints next.
    assert!(
        text.ends_with(&format!("{REAL_WATCH_URL} ")),
        "the link keeps its blank cell: {text:?}"
    );
}

/// Below 73 columns the watcher count goes too: a link nobody can see is
/// worse than a count nobody misses. That floor was 83 while ids were hex.
#[test]
fn stream_header_drops_the_watcher_count_before_the_watch_url() {
    const WIDTH: usize = 70;
    let stream = live_stream("bug hunt", REAL_WATCH_URL);

    let line = super::stream_header_line(
        &stream,
        crate::app::video::state::StreamKeys::Unavailable,
        None,
        WIDTH,
    );
    let text = line.to_string();
    assert!(text.contains(REAL_WATCH_URL), "the link survives: {text:?}");
    assert!(!text.contains("watching"), "the count yielded: {text:?}");
    assert!(line.width() <= WIDTH, "{}", line.width());

    // One column higher than the floor the count needs, it comes back.
    let roomy = super::stream_header_line(
        &stream,
        crate::app::video::state::StreamKeys::Unavailable,
        None,
        73,
    )
    .to_string();
    assert!(roomy.contains("· 3 watching"), "{roomy:?}");
    assert!(roomy.contains(REAL_WATCH_URL), "{roomy:?}");
}

#[test]
fn stream_header_keeps_a_short_title_whole() {
    let stream = live_stream("bug hunt", "https://late.sh/live/abc");
    let text = super::stream_header_line(
        &stream,
        crate::app::video::state::StreamKeys::Unavailable,
        None,
        80,
    )
    .to_string();
    assert!(text.contains("bug hunt"), "{text:?}");
    assert!(!text.contains('…'), "nothing to clip: {text:?}");
    assert!(
        text.trim_end().ends_with("https://late.sh/live/abc"),
        "{text:?}"
    );
}

#[test]
fn unread_badge_shows_exact_counts_below_the_cap() {
    assert_eq!(format_unread_badge(1), "1");
    assert_eq!(format_unread_badge(42), "42");
    assert_eq!(
        format_unread_badge(ChatRoomMember::UNREAD_COUNT_CAP - 1),
        "99"
    );
}

#[test]
fn unread_badge_collapses_at_the_cap() {
    // SQL stops counting at the cap, so the exact total is unknown past it.
    // Rendering it as a precise number would be a lie.
    assert_eq!(format_unread_badge(ChatRoomMember::UNREAD_COUNT_CAP), "99+");
    assert_eq!(
        format_unread_badge(ChatRoomMember::UNREAD_COUNT_CAP + 500),
        "99+"
    );
}

/// The `you left` rule carries the `/summary` tip, because the rule and the
/// bare command read from the same mark. A room too narrow to hold both
/// keeps the stamp and drops the tip rather than squeezing the rule away.
#[test]
fn the_you_left_rule_offers_summary_and_drops_the_tip_when_narrow() {
    theme::set_current_by_id("late");

    let left_at = Utc::now() - chrono::Duration::hours(9);
    let text = |width: usize| -> String {
        left_app_divider_line(width, left_at)
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect()
    };

    let wide = text(80);
    assert!(wide.contains("you left 9 hrs ago"));
    assert!(wide.contains("· /summary to catch up"));
    assert_eq!(text_layout::width(wide.as_str()), 80);

    // 20 columns of stamp plus 23 of tip cannot leave 4 columns of rule at
    // this width, so only the stamp survives.
    let narrow = text(44);
    assert!(narrow.contains("you left 9 hrs ago"));
    assert!(!narrow.contains("/summary"));
    assert_eq!(text_layout::width(narrow.as_str()), 44);
}

/// The two marks draw as two rules. The `you left` rule sits above the first
/// message from someone else past the left-app mark, your own post after the
/// mark does not trip it, and when the AFK line lands on the same message the
/// `new messages` rule draws alone.
#[test]
fn the_you_left_rule_draws_above_the_first_message_past_the_left_app_mark() {
    theme::set_current_by_id("late");

    let room_id = Uuid::from_u128(1);
    let current_user_id = Uuid::from_u128(2);
    let other_id = Uuid::from_u128(3);
    let now = Utc::now();
    let message = |id: u128, user_id: Uuid, hours_ago: i64, body: &str| {
        let created = now - chrono::Duration::hours(hours_ago);
        ChatMessage {
            id: Uuid::from_u128(id),
            created,
            updated: created,
            reply_to_message_id: None,
            reply_to_user_id: None,
            is_activity: false,
            pinned_until: None,
            room_id,
            user_id,
            body: body.to_string(),
        }
    };
    // Newest first, the order the tail hands the cache.
    let messages = [
        message(14, other_id, 1, "and another"),
        message(13, other_id, 2, "first thing you missed"),
        message(12, current_user_id, 3, "posting from the phone"),
        message(11, other_id, 10, "before you left"),
    ];
    let left_at = now - chrono::Duration::hours(9);

    let usernames = HashMap::from([
        (current_user_id, "alice".to_string()),
        (other_id, "bob".to_string()),
    ]);
    let countries = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let ladder_marks: HashMap<Uuid, String> = HashMap::new();
    let chat_badges = HashMap::new();
    let friend_user_ids = HashSet::new();
    let live_user_ids = HashSet::new();
    let message_reactions = HashMap::new();
    let message_gilds = HashMap::new();
    let inline_images = HashMap::new();
    let profile_award_badges = HashMap::new();
    let drunk_levels = HashMap::new();
    let name_flair = HashMap::new();
    let away_user_ids = HashSet::new();
    let translations = HashMap::new();
    let translation_hidden = HashSet::new();
    let spoilers_revealed = HashSet::new();
    let username_lookup = UsernameLookup::new(&usernames, None);

    // One entry per painted row (a message is a header row plus a body
    // row): the rule's label, the message it belongs to, or a blank
    // separator.
    let rows_for = |dividers: ChatDividers| -> Vec<String> {
        let ctx = ChatRowsContext {
            versions: ChatRowsVersions::default(),
            current_user_id,
            live_user_ids: &live_user_ids,
            show_flag_fallback: false,
            usernames: &username_lookup,
            countries: &countries,
            friend_user_ids: &friend_user_ids,
            bonsai_glyphs: &bonsai_glyphs,
            ladder_marks: &ladder_marks,
            chat_badges: &chat_badges,
            profile_award_badges: &profile_award_badges,
            message_reactions: &message_reactions,
            message_gilds: &message_gilds,
            inline_images: &inline_images,
            news_cards: &HashMap::new(),
            news_pictures: &HashMap::new(),
            gallery_cards: &HashMap::new(),
            spar_cards: &HashMap::new(),
            artboard_gated: false,
            dividers,
            drunk_levels: &drunk_levels,
            name_flair: &name_flair,
            away_user_ids: &away_user_ids,
            name_flicker: None,
            translations: &translations,
            translation_hidden: &translation_hidden,
            spoilers_revealed: &spoilers_revealed,
            runner_looks: None,
        };
        let mut cache = ChatRowsCache::default();
        ensure_chat_rows_cache(&mut cache, messages.iter().collect(), 60, ctx);
        cache
            .all_rows
            .iter()
            .zip(&cache.row_message)
            .map(|(line, owner)| {
                let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
                match owner {
                    Some(id) => format!("msg {}", id.as_u128()),
                    None if text.contains("you left 9 hrs ago") => "you left".to_string(),
                    None if text.contains("new messages") => "new messages".to_string(),
                    None => "blank".to_string(),
                }
            })
            .collect()
    };

    // Only the left-app mark: the rule skips your own post and lands above
    // bob's first message after it.
    assert_eq!(
        rows_for(ChatDividers {
            afk_line: None,
            left_app: Some(left_at),
        }),
        [
            "msg 11", "msg 11", "blank", "msg 12", "msg 12", "blank", "you left", "msg 13",
            "msg 13", "blank", "msg 14", "msg 14",
        ]
    );

    // Both marks above the same message: one rule, the heavy one.
    assert_eq!(
        rows_for(ChatDividers {
            afk_line: Some(now - chrono::Duration::minutes(150)),
            left_app: Some(left_at),
        }),
        [
            "msg 11",
            "msg 11",
            "blank",
            "msg 12",
            "msg 12",
            "blank",
            "new messages",
            "msg 13",
            "msg 13",
            "blank",
            "msg 14",
            "msg 14",
        ]
    );

    // Marks on different messages: both rules, each above its own.
    assert_eq!(
        rows_for(ChatDividers {
            afk_line: Some(now - chrono::Duration::minutes(90)),
            left_app: Some(left_at),
        }),
        [
            "msg 11",
            "msg 11",
            "blank",
            "msg 12",
            "msg 12",
            "blank",
            "you left",
            "msg 13",
            "msg 13",
            "blank",
            "new messages",
            "msg 14",
            "msg 14",
        ]
    );

    // No mark, no rule.
    assert!(
        !rows_for(ChatDividers::default())
            .iter()
            .any(|row| row == "you left" || row == "new messages")
    );
}

/// The #deadchannel portrait gutter (`app/deadchannel/runner`): a runner's
/// face sits level with their header and wears what the block has rows
/// for (a lone one-liner the head only, a taller message or a one-liner
/// with a continuation under it the coat too), the blank separator above
/// the block stays blank so two faces never touch, the text wraps short
/// of the gutter for every entry in the room, and a continuation shares
/// the face above it. A mention's wash covers every face row: the face is
/// one block.
#[test]
fn the_wire_seats_a_runners_portrait_beside_their_message() {
    use crate::app::deadchannel::runner::state::Look;
    use crate::app::deadchannel::runner::svc::RunnerEntry;
    use crate::app::deadchannel::runner::ui::level_color;

    theme::set_current_by_id("late");

    let room_id = Uuid::from_u128(1);
    let current_user_id = Uuid::from_u128(2);
    let runner_id = Uuid::from_u128(3);
    let civilian_id = Uuid::from_u128(4);
    let elder_id = Uuid::from_u128(5);
    let created = Utc::now();
    let message = |id: u128, user_id: Uuid, body: &str| ChatMessage {
        id: Uuid::from_u128(id),
        created: created + chrono::Duration::seconds(id as i64),
        updated: created + chrono::Duration::seconds(id as i64),
        reply_to_message_id: None,
        reply_to_user_id: None,
        is_activity: false,
        pinned_until: None,
        room_id,
        user_id,
        body: body.to_string(),
    };
    // Newest first, the order the builder walks. Oldest is a runner's
    // one-liner and its continuation opening the list, then a civilian,
    // then mira's block.
    let messages = [
        message(14, runner_id, "gg"),
        message(
            13,
            runner_id,
            "dax get in here, the static is thick tonight and it is not waiting @alice",
        ),
        message(12, civilian_id, "who took the last hit"),
        message(11, elder_id, "brb"),
        message(10, elder_id, "o7"),
    ];

    let usernames = HashMap::from([
        (current_user_id, "alice".to_string()),
        (runner_id, "mira".to_string()),
        (civilian_id, "afterglow".to_string()),
        (elder_id, "dax".to_string()),
    ]);
    let look = Look::parse(&serde_json::json!({
        "hood": {"piece": "hood.cross", "tint": "amber"},
        "eyes": {"piece": "eyes.gem", "tint": "white"},
        "coat": {"piece": "coat.heavy", "tint": "static"},
        "mark": {"glyph": "▚"}
    }))
    .expect("parse look");
    let looks = HashMap::from([
        (
            runner_id,
            RunnerEntry {
                look,
                level: 7,
                peak_level: 7,
                marks: 0,
            },
        ),
        (
            elder_id,
            RunnerEntry {
                look,
                level: 15,
                peak_level: 15,
                marks: 0,
            },
        ),
    ]);
    let countries = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let ladder_marks: HashMap<Uuid, String> = HashMap::new();
    let chat_badges = HashMap::new();
    let friend_user_ids = HashSet::new();
    let live_user_ids = HashSet::new();
    let message_reactions = HashMap::new();
    let message_gilds = HashMap::new();
    let inline_images = HashMap::new();
    let profile_award_badges = HashMap::new();
    let drunk_levels = HashMap::new();
    let name_flair = HashMap::new();
    let away_user_ids = HashSet::new();
    let translations = HashMap::new();
    let translation_hidden = HashSet::new();
    let spoilers_revealed = HashSet::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let ctx = ChatRowsContext {
        versions: ChatRowsVersions::default(),
        current_user_id,
        live_user_ids: &live_user_ids,
        show_flag_fallback: false,
        usernames: &username_lookup,
        countries: &countries,
        friend_user_ids: &friend_user_ids,
        bonsai_glyphs: &bonsai_glyphs,
        ladder_marks: &ladder_marks,
        chat_badges: &chat_badges,
        profile_award_badges: &profile_award_badges,
        message_reactions: &message_reactions,
        message_gilds: &message_gilds,
        inline_images: &inline_images,
        news_cards: &HashMap::new(),
        news_pictures: &HashMap::new(),
        gallery_cards: &HashMap::new(),
        spar_cards: &HashMap::new(),
        artboard_gated: false,
        dividers: ChatDividers::default(),
        drunk_levels: &drunk_levels,
        name_flair: &name_flair,
        away_user_ids: &away_user_ids,
        name_flicker: None,
        translations: &translations,
        translation_hidden: &translation_hidden,
        spoilers_revealed: &spoilers_revealed,
        runner_looks: Some(&looks),
    };

    let width = 40;
    let mut cache = ChatRowsCache::default();
    ensure_chat_rows_cache(&mut cache, messages.iter().collect(), width, ctx);

    let rendered: Vec<String> = cache
        .all_rows
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect();

    // The list opens with dax's one-liner: two rows of its own, the hood
    // level with his name and the eyes on the body row. His next message
    // lands back to back as a continuation, so the block has a third row
    // and the coat sits on it, no row grown for it.
    assert!(rendered[0].contains("dax ▚15"), "{rendered:?}");
    assert!(rendered[0].ends_with(" ╬═╬ "), "{rendered:?}");
    assert!(rendered[1].contains("o7"), "{rendered:?}");
    assert!(rendered[1].ends_with("▐◈ ◈▌"), "{rendered:?}");
    assert!(rendered[2].contains("brb"), "{rendered:?}");
    assert!(rendered[2].ends_with(" ▟▓▙ "), "{rendered:?}");
    // Then the separator, blank all the way across: dax's face and the
    // next block's never touch.
    assert_eq!(rendered[3].trim(), "", "{rendered:?}");
    assert!(rendered[4].contains("afterglow"), "{rendered:?}");
    // Mira's message wraps, so her block wears the whole face: the
    // separator above her header stays blank, the hood sits level with
    // her name, the eyes and the coat on her first two body rows.
    let mira = rendered
        .iter()
        .position(|row| row.contains("mira"))
        .expect("mira's header");
    assert_eq!(rendered[mira - 1].trim(), "", "{rendered:?}");
    assert!(rendered[mira].ends_with(" ╬═╬ "), "{rendered:?}");
    // Her level badge leads her header's badge stack, in her band's color.
    assert!(rendered[mira].contains("mira ▚7"), "{rendered:?}");
    let badge = cache.all_rows[mira]
        .spans
        .iter()
        .find(|span| span.content.as_ref() == " ▚7")
        .expect("badge span");
    assert_eq!(badge.style.fg, Some(level_color(7)));
    // The civilian wears none: the wire only marks its own.
    assert!(!rendered[4].contains('▚'), "{rendered:?}");
    // The mention's margin bar is the row's first cell.
    assert!(
        rendered[mira + 1]
            .trim_start_matches(['│', ' '])
            .starts_with("dax get"),
        "{rendered:?}"
    );
    assert!(rendered[mira + 1].ends_with("▐◈ ◈▌"), "{rendered:?}");
    assert!(rendered[mira + 2].ends_with(" ▟▓▙ "), "{rendered:?}");
    // Mira mentioned alice, so her block washes, every face row included:
    // the face never tears between rows.
    let visible = visible_chat_rows(&cache, None, None, cache.all_rows.len(), None);
    for index in [mira, mira + 1, mira + 2] {
        assert_eq!(
            visible.lines[index].spans[0].style.bg,
            Some(theme::CHAT_MENTION_BG()),
            "row {index} of mira's block is not washed: {rendered:?}"
        );
    }
    // The separator above her is nobody's: unwashed, and a click there
    // selects nothing.
    assert!(
        visible.lines[mira - 1]
            .spans
            .iter()
            .all(|span| span.style.bg.is_none()),
        "{rendered:?}"
    );
    assert!(matches!(visible.hits[mira - 1].kind, ChatRowKind::None));
    for row in [
        &rendered[0],
        &rendered[1],
        &rendered[2],
        &rendered[mira],
        &rendered[mira + 1],
        &rendered[mira + 2],
    ] {
        assert_eq!(text_layout::width(row), width, "{row:?}");
    }
    // Every row in the room wraps short of the gutter: nothing but a face
    // ever reaches the last six cells.
    for row in &rendered {
        let text = row
            .trim_end_matches(" ╬═╬ ")
            .trim_end_matches("▐◈ ◈▌")
            .trim_end_matches(" ▟▓▙ ")
            .trim_end();
        assert!(
            text_layout::width(text) <= width - 6,
            "{row:?} runs into the gutter"
        );
    }
    // Mira's continuation ("gg") carries no face, her message already
    // wore the coat, and neither does the civilian's message.
    let gg = rendered
        .iter()
        .position(|row| row.contains("gg"))
        .expect("continuation row");
    assert!(!rendered[gg].contains('▟'), "{rendered:?}");
    let civilian = rendered
        .iter()
        .position(|row| row.contains("afterglow"))
        .expect("civilian header");
    assert!(!rendered[civilian].contains('◈'), "{rendered:?}");
    assert!(!rendered[civilian + 1].contains('◈'), "{rendered:?}");
}

/// An embedded chat's voice row belongs to the same pane as its messages:
/// inside the pane's inset it also skips the rows' pad cell, so its text
/// starts in the message text's column, with the same clearance on the right.
#[test]
fn embedded_chat_voice_strip_is_padded_like_its_messages() {
    let area = Rect::new(10, 5, 40, 12);
    let layout = embedded_chat_layout(area, 1, true);
    assert_eq!(
        layout,
        EmbeddedChatLayout {
            voice_strip: Some(Rect::new(12, 5, 36, 1)),
            messages: Rect::new(11, 6, 38, 11),
        }
    );
    assert_eq!(
        embedded_chat_layout(area, 1, false),
        EmbeddedChatLayout {
            voice_strip: None,
            messages: Rect::new(11, 5, 38, 12),
        }
    );
}

/// A YouTube thumbnail gets the video's title on a row above it, cut to
/// the picture's width, and the watch hint under it; without a title only
/// the hint is added.
#[test]
fn video_preview_puts_the_title_above_the_picture() {
    let picture: InlineImagePreview = vec![Line::from("x".repeat(48)); 2];
    let texts = |lines: InlineImagePreview| -> Vec<String> {
        lines.iter().map(|line| line.to_string()).collect()
    };
    let picture_row = "x".repeat(48);

    assert_eq!(
        texts(with_watch_hint(&picture, Some("Never Gonna Give You Up"))),
        vec![
            "Never Gonna Give You Up".to_string(),
            picture_row.clone(),
            picture_row.clone(),
            "▶ YouTube · Enter to watch".to_string(),
        ]
    );
    let cut = texts(with_watch_hint(
        &picture,
        Some("Keynote: After the AI Hype - What's Real, and What's Next - Richard Campbell - 2026"),
    ))
    .remove(0);
    assert_eq!(cut, "Keynote: After the AI Hype - What's Real, and W…");
    assert_eq!(text_layout::width(cut.as_str()), 48);
    assert_eq!(
        texts(with_watch_hint(&picture, None)),
        vec![
            picture_row.clone(),
            picture_row,
            "▶ YouTube · Enter to watch".to_string(),
        ]
    );
}

/// Discover's footer names what `s` does, the order it switches to, and the
/// frame title says how the list is ordered now (user feedback: the footer
/// used to show the current order, which read as the key's action).
#[test]
fn discover_footer_offers_the_other_sort_and_the_title_names_the_current_one() {
    use crate::app::chat::discover::state::SortMode;
    use crate::app::files::terminal_image::TerminalImageFrame;
    use ratatui::{Terminal, backend::TestBackend};

    theme::set_current_by_id("late");
    let room = ChatRoom {
        id: Uuid::now_v7(),
        created: Utc::now(),
        updated: Utc::now(),
        kind: RoomKind::Topic(RoomVisibility::Public),
        auto_join: false,
        slug: Some("lounge".to_string()),
        permanent: false,
        language_code: None,
        dm_user_a: None,
        dm_user_b: None,
        topic: None,
        rules: None,
        created_by: None,
    };
    let rooms = vec![(room, Vec::new())];
    let usernames = HashMap::new();
    let username_lookup = UsernameLookup::new(&usernames, None);
    let countries = HashMap::new();
    let message_reactions = HashMap::new();
    let unread_counts = HashMap::new();
    let bonsai_glyphs = HashMap::new();
    let chat_badges = HashMap::new();
    let profile_award_badges = HashMap::new();
    let composer = TextArea::default();
    let news_composer = TextArea::default();

    for (sort, title, offer) in [
        (
            SortMode::Activity,
            "Discover · by activity",
            "s sort by members",
        ),
        (
            SortMode::Members,
            "Discover · by members",
            "s sort by activity",
        ),
    ] {
        let mut rows_cache = ChatRowsCache::default();
        let mut view = chat_view(
            &mut rows_cache,
            &rooms,
            None,
            &username_lookup,
            &countries,
            &message_reactions,
            &unread_counts,
            &bonsai_glyphs,
            &chat_badges,
            &profile_award_badges,
            &composer,
            &news_composer,
        );
        view.discover_selected = true;
        view.discover_view.sort = sort;

        let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
        terminal
            .draw(|frame| {
                let mut images = TerminalImageFrame::default();
                draw_chat_center(frame, frame.area(), view, &mut images);
            })
            .unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(text.contains(title), "no {title:?} in {text}");
        assert!(text.contains(offer), "no {offer:?} in {text}");
    }
}
