use crate::models::user::{User, UserParams};
use crate::test_utils::{TestDb, test_db};
use serde_json::json;
use tokio::time::{Duration, sleep};
use uuid::Uuid;

async fn setup_db() -> (deadpool_postgres::Client, TestDb) {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("failed to get connection");

    client
        .execute(
            "CREATE TEMP TABLE users (
            id uuid primary key default uuidv7(),
            created timestamptz not null default current_timestamp,
            updated timestamptz not null default current_timestamp,
            last_seen timestamptz not null default current_timestamp,
            login_count integer not null default 0,
            is_admin boolean not null default false,
            is_moderator boolean not null default false,
            fingerprint text not null,
            username text not null default '',
            settings jsonb not null default '{}',
            unique (fingerprint)
        )",
            &[],
        )
        .await
        .expect("failed to create temp users table");

    (client, test_db)
}

#[tokio::test]
async fn user_fingerprint_lookup() {
    let (client, _test_db) = setup_db().await;

    let fingerprint = "fp-test-123";

    let created = User::create(
        &client,
        UserParams {
            fingerprint: fingerprint.to_string(),
            username: "test_user".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .expect("failed to create user");

    let found = User::find_by_fingerprint(&client, fingerprint)
        .await
        .expect("lookup failed")
        .expect("user not found");

    assert_eq!(found.id, created.id);
    assert_eq!(found.fingerprint, fingerprint);
}

#[tokio::test]
async fn user_last_seen_updates_without_touching_updated() {
    let (client, _test_db) = setup_db().await;

    let mut user = User::create(
        &client,
        UserParams {
            fingerprint: "fp-presence".to_string(),
            username: "presence_user".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .expect("failed to create user");

    let initial_updated = user.updated;
    let initial_last_seen = user.last_seen;

    sleep(Duration::from_millis(50)).await;

    user.update_last_seen(&client)
        .await
        .expect("failed to update last_seen");

    let fresh = User::get(&client, user.id)
        .await
        .expect("get failed")
        .unwrap();

    assert!(
        fresh.last_seen > initial_last_seen,
        "last_seen should have increased"
    );
    assert_eq!(
        fresh.updated, initial_updated,
        "updated should NOT have changed when only updating presence"
    );
}

/// The comeback mark: none until stamped, then the step and the day the
/// stamp carried, and a later stamp replaces it.
#[tokio::test]
async fn the_comeback_mark_is_none_until_stamped_and_the_last_stamp_wins() {
    use crate::models::user::{ComebackMark, extract_comeback_mark};

    let (client, _test_db) = setup_db().await;
    let user = User::create(
        &client,
        UserParams {
            fingerprint: "fp-comeback".to_string(),
            username: "comeback_user".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .expect("failed to create user");
    assert_eq!(extract_comeback_mark(&user.settings), None);

    let first = ComebackMark {
        step: 1,
        day: chrono::NaiveDate::from_ymd_opt(2026, 11, 8).unwrap(),
    };
    User::set_comeback_mark(&client, user.id, first)
        .await
        .expect("first stamp");
    let stamped = User::get(&client, user.id)
        .await
        .expect("get failed")
        .expect("user");
    assert_eq!(extract_comeback_mark(&stamped.settings), Some(first));

    let second = ComebackMark {
        step: 2,
        day: chrono::NaiveDate::from_ymd_opt(2026, 11, 9).unwrap(),
    };
    User::set_comeback_mark(&client, user.id, second)
        .await
        .expect("second stamp");
    let stamped = User::get(&client, user.id)
        .await
        .expect("get failed")
        .expect("user");
    assert_eq!(extract_comeback_mark(&stamped.settings), Some(second));

    assert_eq!(
        extract_comeback_mark(&json!({"comeback_step": 1})),
        None,
        "half a mark is none"
    );
    assert_eq!(
        extract_comeback_mark(&json!({"comeback_step": 1, "comeback_day": "yesterday"})),
        None,
        "a malformed day is none"
    );
}

#[tokio::test]
async fn note_login_counts_from_the_first_and_lands_on_the_row() {
    let (client, _test_db) = setup_db().await;

    let user = User::create(
        &client,
        UserParams {
            fingerprint: "fp-logins".to_string(),
            username: "login_user".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .expect("failed to create user");
    assert_eq!(user.login_count, 0);

    let first = User::note_login(&client, user.id)
        .await
        .expect("first login");
    let second = User::note_login(&client, user.id)
        .await
        .expect("second login");
    assert_eq!((first, second), (1, 2));

    let fresh = User::get(&client, user.id)
        .await
        .expect("get failed")
        .unwrap();
    assert_eq!(fresh.login_count, 2);

    let missing = User::note_login(&client, Uuid::now_v7()).await;
    assert!(missing.is_err(), "an unknown account has no login to count");
}

#[tokio::test]
async fn user_update_modifies_updated_timestamp() {
    let (client, _test_db) = setup_db().await;

    let user = User::create(
        &client,
        UserParams {
            fingerprint: "fp-edit".to_string(),
            username: "edit_user".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .expect("failed to create user");

    let initial_updated = user.updated;

    sleep(Duration::from_millis(50)).await;

    let updated_user = User::update(
        &client,
        user.id,
        UserParams {
            fingerprint: "fp-edit".to_string(),
            username: "edited_user".to_string(),
            settings: serde_json::json!({"theme": "dark"}),
        },
    )
    .await
    .expect("failed to update user");

    assert!(
        updated_user.updated > initial_updated,
        "updated timestamp SHOULD have increased after profile edit"
    );
    assert_eq!(updated_user.username, "edited_user");
}

#[tokio::test]
async fn ignored_user_ids_are_parsed_sorted_and_deduped() {
    let (client, _test_db) = setup_db().await;

    let alice = Uuid::now_v7();
    let bob = Uuid::now_v7();
    let charlie = Uuid::now_v7();
    let user = User::create(
        &client,
        UserParams {
            fingerprint: "fp-ignore-read".to_string(),
            username: "ignore_read_user".to_string(),
            settings: json!({
                "ignored_user_ids": [
                    bob.to_string(),
                    alice.to_string(),
                    alice.to_string(),
                    "",
                    charlie.to_string(),
                    "not-a-uuid",
                ]
            }),
        },
    )
    .await
    .expect("failed to create user");

    let mut expected = vec![alice, bob, charlie];
    expected.sort();
    let ignored = User::ignored_user_ids(&client, user.id)
        .await
        .expect("read ignored user ids");
    assert_eq!(ignored, expected);
}

#[tokio::test]
async fn add_ignored_user_id_preserves_other_settings() {
    let (client, _test_db) = setup_db().await;

    let user = User::create(
        &client,
        UserParams {
            fingerprint: "fp-ignore-add".to_string(),
            username: "ignore_add_user".to_string(),
            settings: json!({"theme": "dark"}),
        },
    )
    .await
    .expect("failed to create user");

    let target = Uuid::now_v7();
    let (changed, ids) = User::add_ignored_user_id(&client, user.id, target)
        .await
        .expect("add ignored user id");
    assert!(changed);
    assert_eq!(ids, vec![target]);

    let refreshed = User::get(&client, user.id)
        .await
        .expect("get user")
        .expect("user");
    assert_eq!(refreshed.settings["theme"], json!("dark"));
    assert_eq!(
        refreshed.settings["ignored_user_ids"],
        json!([target.to_string()])
    );
}

#[tokio::test]
async fn add_ignored_user_id_reports_already_present_without_duplication() {
    let (client, _test_db) = setup_db().await;

    let target = Uuid::now_v7();
    let user = User::create(
        &client,
        UserParams {
            fingerprint: "fp-ignore-dup".to_string(),
            username: "ignore_dup_user".to_string(),
            settings: json!({"ignored_user_ids": [target.to_string()]}),
        },
    )
    .await
    .expect("failed to create user");

    let (changed, ids) = User::add_ignored_user_id(&client, user.id, target)
        .await
        .expect("re-add ignored user id");
    assert!(!changed);
    assert_eq!(ids, vec![target]);

    let ignored = User::ignored_user_ids(&client, user.id)
        .await
        .expect("read ignored user ids");
    assert_eq!(ignored, vec![target]);
}

#[tokio::test]
async fn remove_ignored_user_id_updates_settings() {
    let (client, _test_db) = setup_db().await;

    let alice = Uuid::now_v7();
    let bob = Uuid::now_v7();
    let user = User::create(
        &client,
        UserParams {
            fingerprint: "fp-ignore-remove".to_string(),
            username: "ignore_remove_user".to_string(),
            settings: json!({
                "ignored_user_ids": [alice.to_string(), bob.to_string()]
            }),
        },
    )
    .await
    .expect("failed to create user");

    let (changed, ids) = User::remove_ignored_user_id(&client, user.id, bob)
        .await
        .expect("remove ignored user id");
    assert!(changed);
    assert_eq!(ids, vec![alice]);

    let refreshed = User::get(&client, user.id)
        .await
        .expect("get user")
        .expect("user");
    assert_eq!(
        refreshed.settings["ignored_user_ids"],
        json!([alice.to_string()])
    );
}

#[tokio::test]
async fn remove_ignored_user_id_reports_missing_entry() {
    let (client, _test_db) = setup_db().await;

    let alice = Uuid::now_v7();
    let user = User::create(
        &client,
        UserParams {
            fingerprint: "fp-ignore-missing".to_string(),
            username: "ignore_missing_user".to_string(),
            settings: json!({"ignored_user_ids": [alice.to_string()]}),
        },
    )
    .await
    .expect("failed to create user");

    let absent = Uuid::now_v7();
    let (changed, ids) = User::remove_ignored_user_id(&client, user.id, absent)
        .await
        .expect("remove missing ignored user id");
    assert!(!changed);
    assert_eq!(ids, vec![alice]);
}

#[tokio::test]
async fn add_friend_user_id_preserves_other_settings() {
    let (client, _test_db) = setup_db().await;

    let user = User::create(
        &client,
        UserParams {
            fingerprint: "fp-friend-add".to_string(),
            username: "friend_add_user".to_string(),
            settings: json!({"theme": "late"}),
        },
    )
    .await
    .expect("failed to create user");

    let target = Uuid::now_v7();
    let (changed, ids) = User::add_friend_user_id(&client, user.id, target)
        .await
        .expect("add friend user id");
    assert!(changed);
    assert_eq!(ids, vec![target]);

    let refreshed = User::get(&client, user.id)
        .await
        .expect("get user")
        .expect("user");
    assert_eq!(refreshed.settings["theme"], json!("late"));
    assert_eq!(
        refreshed.settings["friend_user_ids"],
        json!([target.to_string()])
    );
}

#[tokio::test]
async fn friend_user_ids_are_private_and_removable() {
    let (client, _test_db) = setup_db().await;

    let alice = Uuid::now_v7();
    let bob = Uuid::now_v7();
    let user = User::create(
        &client,
        UserParams {
            fingerprint: "fp-friend-remove".to_string(),
            username: "friend_remove_user".to_string(),
            settings: json!({"friend_user_ids": [alice.to_string(), bob.to_string()]}),
        },
    )
    .await
    .expect("failed to create user");

    let (changed, ids) = User::remove_friend_user_id(&client, user.id, bob)
        .await
        .expect("remove friend user id");
    assert!(changed);
    assert_eq!(ids, vec![alice]);

    let friends = User::friend_user_ids(&client, user.id)
        .await
        .expect("read friend user ids");
    assert_eq!(friends, vec![alice]);
}

#[tokio::test]
async fn ignored_user_ids_require_existing_user() {
    let (client, _test_db) = setup_db().await;
    let missing_user_id = Uuid::now_v7();

    let err = User::ignored_user_ids(&client, missing_user_id)
        .await
        .expect_err("expected missing user error");
    assert!(err.to_string().to_ascii_lowercase().contains("not found"));
}

#[tokio::test]
async fn friend_and_ignored_user_ids_reads_both_lists_from_one_row() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");

    let make = async |fingerprint: &str, username: &str| {
        User::create(
            &client,
            UserParams {
                fingerprint: fingerprint.to_string(),
                username: username.to_string(),
                settings: json!({}),
            },
        )
        .await
        .expect("create user")
    };
    let owner = make("combined-lists-owner", "combined_owner").await;
    let friend = make("combined-lists-friend", "combined_friend").await;
    let ignored = make("combined-lists-ignored", "combined_ignored").await;

    User::add_friend_user_id(&client, owner.id, friend.id)
        .await
        .expect("add friend");
    User::add_ignored_user_id(&client, owner.id, ignored.id)
        .await
        .expect("add ignored");

    let (friends, ignores) = User::friend_and_ignored_user_ids(&client, owner.id)
        .await
        .expect("combined lists");

    assert_eq!(friends, vec![friend.id]);
    assert_eq!(ignores, vec![ignored.id]);
    assert_eq!(
        friends,
        User::friend_user_ids(&client, owner.id)
            .await
            .expect("friends"),
        "the combined read must agree with the single-list helper"
    );
    assert_eq!(
        ignores,
        User::ignored_user_ids(&client, owner.id)
            .await
            .expect("ignores"),
        "the combined read must agree with the single-list helper"
    );
}

async fn create_first_contact_user(
    client: &deadpool_postgres::Client,
    settings: serde_json::Value,
) -> User {
    User::create(
        client,
        UserParams {
            fingerprint: format!("fp-first-contact-{}", Uuid::now_v7()),
            username: "haunted".to_string(),
            settings,
        },
    )
    .await
    .expect("failed to create user")
}

#[tokio::test]
async fn first_contact_hit_claim_enforces_both_caps_in_the_row() {
    use crate::models::user::{FirstContactHitCaps, FirstContactHitClaim};
    let (client, _test_db) = setup_db().await;
    let user = create_first_contact_user(&client, json!({})).await;
    let caps = FirstContactHitCaps { daily: 2, total: 3 };
    let day1 = chrono::NaiveDate::from_ymd_opt(2026, 9, 2).unwrap();
    let day2 = day1.succ_opt().unwrap();

    // Two wins on day one, then the daily cap holds whatever the caller
    // believes about its own session.
    assert_eq!(
        User::claim_first_contact_glitch_burst(&client, user.id, day1, caps)
            .await
            .unwrap(),
        FirstContactHitClaim::Won { hits: 1 }
    );
    assert_eq!(
        User::claim_first_contact_glitch_burst(&client, user.id, day1, caps)
            .await
            .unwrap(),
        FirstContactHitClaim::Won { hits: 2 }
    );
    assert_eq!(
        User::claim_first_contact_glitch_burst(&client, user.id, day1, caps)
            .await
            .unwrap(),
        FirstContactHitClaim::Capped { hits: 2 }
    );

    // The day rolls inside the claim; the lifetime cap then closes it.
    assert_eq!(
        User::claim_first_contact_glitch_burst(&client, user.id, day2, caps)
            .await
            .unwrap(),
        FirstContactHitClaim::Won { hits: 3 }
    );
    assert_eq!(
        User::claim_first_contact_glitch_burst(&client, user.id, day2, caps)
            .await
            .unwrap(),
        FirstContactHitClaim::Capped { hits: 3 }
    );

    // The name counter is independent, and the mirror read matches.
    assert_eq!(
        User::claim_first_contact_name_hit(&client, user.id, day2, caps)
            .await
            .unwrap(),
        FirstContactHitClaim::Won { hits: 1 }
    );
    let settings = User::find_by_fingerprint(&client, &user.fingerprint)
        .await
        .unwrap()
        .unwrap()
        .settings;
    assert_eq!(
        crate::models::user::extract_first_contact_glitch_hits(&settings),
        3
    );
    assert_eq!(
        crate::models::user::extract_first_contact_name_hits(&settings),
        1
    );

    // Reset wipes the chain and the day counters, so the claim wins again.
    User::reset_first_contact(&client, user.id).await.unwrap();
    assert_eq!(
        User::claim_first_contact_glitch_burst(&client, user.id, day2, caps)
            .await
            .unwrap(),
        FirstContactHitClaim::Won { hits: 1 }
    );
}

#[tokio::test]
async fn first_contact_whisper_claim_wins_up_to_the_cap_a_gap_apart() {
    let (client, _test_db) = setup_db().await;
    let user = create_first_contact_user(&client, json!({})).await;
    let at = chrono::Utc::now();
    let gap = chrono::Duration::hours(24);
    let cap = 2;

    // The first delivery wins; a racing second device in the same window
    // loses, and so does the next evening's connect inside the gap.
    assert!(
        User::claim_first_contact_whisper(&client, user.id, at, gap, cap)
            .await
            .unwrap()
    );
    assert!(
        !User::claim_first_contact_whisper(&client, user.id, at, gap, cap)
            .await
            .unwrap()
    );
    assert!(
        !User::claim_first_contact_whisper(
            &client,
            user.id,
            at + chrono::Duration::hours(23),
            gap,
            cap
        )
        .await
        .unwrap()
    );

    // A day later the second one lands; the cap then closes the door.
    let later = at + chrono::Duration::hours(25);
    assert!(
        User::claim_first_contact_whisper(&client, user.id, later, gap, cap)
            .await
            .unwrap()
    );
    assert!(
        !User::claim_first_contact_whisper(
            &client,
            user.id,
            later + chrono::Duration::days(30),
            gap,
            cap
        )
        .await
        .unwrap()
    );
    let settings = User::find_by_fingerprint(&client, &user.fingerprint)
        .await
        .unwrap()
        .unwrap()
        .settings;
    assert_eq!(
        crate::models::user::extract_first_contact_whisper_hits(&settings),
        2
    );
    assert_eq!(
        crate::models::user::extract_first_contact_whisper_at(&settings)
            .map(|stamp| stamp.timestamp()),
        Some(later.timestamp())
    );

    // Reset wipes the counter and the stamp, so the door opens again.
    User::reset_first_contact(&client, user.id).await.unwrap();
    assert!(
        User::claim_first_contact_whisper(&client, user.id, at, gap, cap)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn first_contact_bio_screen_is_claimed_once_per_text_and_retried_when_stale() {
    use crate::models::user::{
        FirstContactBioScreen, FirstContactBioVerdict, extract_first_contact_bio_screen,
    };
    let (client, _test_db) = setup_db().await;
    let user = create_first_contact_user(&client, json!({})).await;
    let now = chrono::Utc::now();
    let retry_after = chrono::Duration::hours(24);

    // First claim on a text wins; a racing second claim on the same text
    // loses while the first is pending and fresh.
    assert!(
        User::claim_first_contact_bio_screen(&client, user.id, "h1", now, retry_after)
            .await
            .unwrap()
    );
    assert!(
        !User::claim_first_contact_bio_screen(&client, user.id, "h1", now, retry_after)
            .await
            .unwrap()
    );

    // A verdict lands only for the text on record.
    assert!(
        !User::set_first_contact_bio_verdict(
            &client,
            user.id,
            "h0",
            FirstContactBioVerdict::Passed,
            now
        )
        .await
        .unwrap()
    );
    assert!(
        User::set_first_contact_bio_verdict(
            &client,
            user.id,
            "h1",
            FirstContactBioVerdict::Failed,
            now
        )
        .await
        .unwrap()
    );
    let settings = User::find_by_fingerprint(&client, &user.fingerprint)
        .await
        .unwrap()
        .unwrap()
        .settings;
    assert_eq!(
        extract_first_contact_bio_screen(&settings),
        Some(FirstContactBioScreen {
            hash: "h1".to_string(),
            verdict: FirstContactBioVerdict::Failed,
            at: chrono::DateTime::parse_from_rfc3339(&now.to_rfc3339())
                .unwrap()
                .with_timezone(&chrono::Utc),
        })
    );

    // A fresh failure is not retried; a day later it is. A rewritten bio
    // (new hash) is screened at once.
    assert!(
        !User::claim_first_contact_bio_screen(&client, user.id, "h1", now, retry_after)
            .await
            .unwrap()
    );
    assert!(
        User::claim_first_contact_bio_screen(
            &client,
            user.id,
            "h1",
            now + chrono::Duration::hours(25),
            retry_after
        )
        .await
        .unwrap()
    );
    assert!(
        User::claim_first_contact_bio_screen(&client, user.id, "h2", now, retry_after)
            .await
            .unwrap()
    );

    // A pass is final for that text, however old.
    assert!(
        User::set_first_contact_bio_verdict(
            &client,
            user.id,
            "h2",
            FirstContactBioVerdict::Passed,
            now
        )
        .await
        .unwrap()
    );
    assert!(
        !User::claim_first_contact_bio_screen(
            &client,
            user.id,
            "h2",
            now + chrono::Duration::days(400),
            retry_after
        )
        .await
        .unwrap()
    );
}

#[test]
fn touched_settings_count_only_the_listed_keys() {
    use crate::models::user::count_touched_settings;
    assert_eq!(count_touched_settings(&json!({})), 0);
    // Keys every account gets written by default do not count.
    assert_eq!(
        count_touched_settings(&json!({
            "audio_source": "radio",
            "clubhouse_tutorial_done": true,
            "first_contact_glitch_hits": 3
        })),
        0
    );
    assert_eq!(
        count_touched_settings(&json!({
            "theme_id": "night",
            "country": "PL",
            "timezone": null
        })),
        2
    );
}

#[test]
fn landing_page_reads_the_choice_and_falls_back_to_the_clubhouse() {
    use crate::models::user::{LandingPage, extract_landing_page};
    assert_eq!(extract_landing_page(&json!({})), LandingPage::Clubhouse);
    assert_eq!(
        extract_landing_page(&json!({ "landing_page": "home" })),
        LandingPage::Home
    );
    // `zen` is a Home layout, not a page: a stored `zen` lands in the
    // Clubhouse, and never switches the device's Home layout.
    assert_eq!(
        extract_landing_page(&json!({ "landing_page": "zen" })),
        LandingPage::Clubhouse
    );
    assert_eq!(
        extract_landing_page(&json!({ "landing_page": "clubhouse" })),
        LandingPage::Clubhouse
    );
    // An unknown value (a rolled-back binary, a hand edit) is the default,
    // never a crash at login.
    assert_eq!(
        extract_landing_page(&json!({ "landing_page": "arcade" })),
        LandingPage::Clubhouse
    );
}

#[test]
fn screensaver_reads_the_choice_and_falls_back_to_earthrise() {
    use crate::models::user::{
        AsciiPiece, AsciiSelection, Scene, SceneStyle, Screensaver, extract_screensaver,
    };
    let earthrise = Screensaver::On(AsciiSelection::Piece(AsciiPiece {
        scene: Scene::Earthrise,
        style: SceneStyle::Dots,
    }));
    assert_eq!(extract_screensaver(&json!({})), earthrise);
    assert_eq!(
        extract_screensaver(&json!({ "screensaver": "off" })),
        Screensaver::Off
    );
    assert_eq!(
        extract_screensaver(&json!({ "screensaver": "aurora_fjord" })),
        Screensaver::On(AsciiSelection::Piece(AsciiPiece {
            scene: Scene::AuroraFjord,
            style: SceneStyle::Dots
        }))
    );
    assert_eq!(
        extract_screensaver(&json!({ "screensaver": "alpine_dawn_pixels" })),
        Screensaver::On(AsciiSelection::Piece(AsciiPiece {
            scene: Scene::AlpineDawn,
            style: SceneStyle::Pixels
        }))
    );
    // A piece this binary does not know (a rolled-back deploy, or one of the
    // text pieces that were dropped) plays the default rather than
    // switching the screensaver off.
    for gone in ["night_coast", "plasma", "lava_lamp", "donut"] {
        assert_eq!(
            extract_screensaver(&json!({ "screensaver": gone })),
            earthrise,
            "{gone}"
        );
    }
    // Every stored key reads back as itself.
    for saver in std::iter::once(Screensaver::Off)
        .chain(AsciiSelection::ALL.into_iter().map(Screensaver::On))
    {
        assert_eq!(Screensaver::from_key(saver.as_str()), Some(saver));
    }
}

#[test]
fn screensaver_cycle_walks_off_then_every_piece() {
    use crate::models::user::{AsciiPiece, AsciiSelection, Scene, SceneStyle, Screensaver};
    let mut seen = vec![Screensaver::Off];
    let mut at = Screensaver::Off.cycle(true);
    while at != Screensaver::Off {
        seen.push(at);
        at = at.cycle(true);
    }
    assert_eq!(
        seen,
        vec![
            Screensaver::Off,
            Screensaver::On(AsciiSelection::Piece(AsciiPiece {
                scene: Scene::Earthrise,
                style: SceneStyle::Dots
            })),
            Screensaver::On(AsciiSelection::Piece(AsciiPiece {
                scene: Scene::Earthrise,
                style: SceneStyle::Pixels
            })),
            Screensaver::On(AsciiSelection::Piece(AsciiPiece {
                scene: Scene::MistyForest,
                style: SceneStyle::Dots
            })),
            Screensaver::On(AsciiSelection::Piece(AsciiPiece {
                scene: Scene::MistyForest,
                style: SceneStyle::Pixels
            })),
            Screensaver::On(AsciiSelection::Piece(AsciiPiece {
                scene: Scene::AuroraFjord,
                style: SceneStyle::Dots
            })),
            Screensaver::On(AsciiSelection::Piece(AsciiPiece {
                scene: Scene::AuroraFjord,
                style: SceneStyle::Pixels
            })),
            Screensaver::On(AsciiSelection::Piece(AsciiPiece {
                scene: Scene::AlpineDawn,
                style: SceneStyle::Dots
            })),
            Screensaver::On(AsciiSelection::Piece(AsciiPiece {
                scene: Scene::AlpineDawn,
                style: SceneStyle::Pixels
            })),
            Screensaver::On(AsciiSelection::Random),
            Screensaver::On(AsciiSelection::Randomer),
        ]
    );
    for saver in seen {
        assert_eq!(saver.cycle(true).cycle(false), saver);
    }
}

#[tokio::test]
async fn paper_shown_claim_wins_once_per_edition_and_only_moves_forward() {
    let (client, _test_db) = setup_db().await;
    let user = create_first_contact_user(&client, json!({})).await;
    let today = chrono::NaiveDate::from_ymd_opt(2026, 9, 3).unwrap();
    let yesterday = today.pred_opt().unwrap();
    let tomorrow = today.succ_opt().unwrap();

    // The first login of the day wins the pop; a second device the same
    // day loses, and so does an older edition arriving late.
    assert!(
        User::claim_paper_shown(&client, user.id, today)
            .await
            .unwrap()
    );
    assert!(
        !User::claim_paper_shown(&client, user.id, today)
            .await
            .unwrap()
    );
    assert!(
        !User::claim_paper_shown(&client, user.id, yesterday)
            .await
            .unwrap()
    );
    // The next edition is a new claim.
    assert!(
        User::claim_paper_shown(&client, user.id, tomorrow)
            .await
            .unwrap()
    );
}

/// The bulletin mark only moves forward, whatever order the writes land
/// in, and the login path reads the same moment off the row's settings. An
/// account that never closed a bulletin has none.
#[tokio::test]
async fn the_bulletin_mark_only_moves_forward_and_reads_back_both_ways() {
    use crate::models::user::extract_bulletin_seen;
    let (client, _test_db) = setup_db().await;
    let user = create_first_contact_user(&client, json!({})).await;
    let noon = chrono::DateTime::parse_from_rfc3339("2026-09-03T12:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let evening = noon + chrono::Duration::hours(6);
    let seen = async || {
        let seen = User::bulletin_reader(&client, user.id).await.unwrap().seen;
        let settings = User::get(&client, user.id).await.unwrap().unwrap().settings;
        (seen, extract_bulletin_seen(&settings))
    };

    let reader = User::bulletin_reader(&client, user.id).await.unwrap();
    assert_eq!(
        (reader.created, reader.seen, reader.pop),
        (user.created, None, true),
        "a new account: no mark, and the pop on"
    );
    assert_eq!(extract_bulletin_seen(&json!({})), None);

    User::advance_bulletin_seen(&client, user.id, evening)
        .await
        .unwrap();
    assert_eq!(seen().await, (Some(evening), Some(evening)));
    // An older close arriving late changes nothing.
    User::advance_bulletin_seen(&client, user.id, noon)
        .await
        .unwrap();
    assert_eq!(seen().await, (Some(evening), Some(evening)));

    // Migration 312 stamps accounts with `to_jsonb(now())`: both readers
    // take that form too.
    client
        .execute(
            "UPDATE users
             SET settings = settings || jsonb_build_object('bulletin_seen', to_jsonb(now()))
             WHERE id = $1",
            &[&user.id],
        )
        .await
        .unwrap();
    let (by_sql, by_settings) = seen().await;
    assert!(by_sql.is_some_and(|stamp| stamp > evening));
    assert_eq!(by_sql, by_settings);
}

#[test]
fn terminal_images_tweak_reads_back_and_defaults_to_auto() {
    use crate::models::user::{TerminalImagesMode, extract_terminal_images};
    for mode in [
        TerminalImagesMode::Auto,
        TerminalImagesMode::Off,
        TerminalImagesMode::Sixel,
    ] {
        assert_eq!(
            extract_terminal_images(&json!({ "terminal_images": mode.as_str() })),
            mode
        );
        // Cycling forward then back lands where it started.
        assert_eq!(mode.cycle(true).cycle(false), mode);
    }
    assert_eq!(
        extract_terminal_images(&json!({})),
        TerminalImagesMode::Auto
    );
    assert_eq!(
        extract_terminal_images(&json!({ "terminal_images": "kitty" })),
        TerminalImagesMode::Auto
    );
}

#[test]
fn chat_badge_picks_keep_real_rows_in_order_up_to_three() {
    use crate::models::profile_award::ChatBadgePicks;
    use crate::models::user::extract_chat_badge_picks;
    // Unknown keys, non-strings, a ladder's upper rung (not a row key) and
    // repeats drop out; the order holds and the list stops at three.
    assert_eq!(
        extract_chat_badge_picks(&json!({
            "chat_badges": ["late_time", "not_a_badge", 7, "lateania_frontier_king",
                            "lateania_archdemon", "late_time", "snake", "tetris"]
        })),
        ChatBadgePicks::Picked(vec!["late_time", "lateania_archdemon", "snake"])
    );
    assert_eq!(
        extract_chat_badge_picks(&json!({ "chat_badges": [] })),
        ChatBadgePicks::Picked(Vec::new())
    );
    assert_eq!(extract_chat_badge_picks(&json!({})), ChatBadgePicks::Auto);
    assert_eq!(
        extract_chat_badge_picks(&json!({ "chat_badges": null })),
        ChatBadgePicks::Auto
    );
}

/// The map's three slices come from this one query: everybody who set a
/// country, or only those seen since a cutoff. What makes the cutoff worth
/// having is that it drops accounts that signed up once and never came back —
/// so it has to actually look at `last_seen`, and it has to leave the people
/// who *are* around alone.
#[tokio::test]
async fn country_counts_can_ignore_the_long_gone() {
    let (client, _guard) = setup_db().await;

    let make = |fingerprint: &'static str, country: Option<&'static str>, days_ago: i64| {
        let client = &client;
        async move {
            let settings = match country {
                Some(code) => json!({ "country": code }),
                None => json!({}),
            };
            let user = User::create(
                client,
                UserParams {
                    fingerprint: fingerprint.to_string(),
                    username: fingerprint.to_string(),
                    settings,
                },
            )
            .await
            .expect("create user");
            client
                .execute(
                    "UPDATE users SET last_seen = current_timestamp - ($1 || ' days')::interval
                     WHERE id = $2",
                    &[&days_ago.to_string(), &user.id],
                )
                .await
                .expect("backdate");
        }
    };

    make("fp-here-1", Some("PL"), 0).await;
    make("fp-here-2", Some("PL"), 10).await;
    make("fp-here-3", Some("RO"), 29).await;
    make("fp-gone-1", Some("PL"), 200).await;
    make("fp-gone-2", Some("JP"), 400).await;
    // No country at all: absent from both slices, because the map is of
    // people who said where they are.
    make("fp-nowhere", None, 1).await;
    // An empty string is what a cleared field leaves behind; it is not a
    // country and must not become one.
    make("fp-blank", Some(""), 1).await;

    let sorted = |mut counts: Vec<(String, usize)>| {
        counts.sort();
        counts
    };

    let everyone = sorted(
        User::country_counts_since(&client, None)
            .await
            .expect("count everyone"),
    );
    assert_eq!(
        everyone,
        vec![
            ("JP".to_string(), 1),
            ("PL".to_string(), 3),
            ("RO".to_string(), 1)
        ]
    );

    let cutoff = chrono::Utc::now() - chrono::Duration::days(30);
    let recent = sorted(
        User::country_counts_since(&client, Some(cutoff))
            .await
            .expect("count the recent"),
    );
    assert_eq!(
        recent,
        vec![("PL".to_string(), 2), ("RO".to_string(), 1)],
        "the long-dormant drop out, the rest stay"
    );
}

/// Seeds users in the pre-migration shape, runs migration 220 over them,
/// then drives the ordinary writes a listener makes afterwards.
#[tokio::test]
async fn migration_220_moves_icecast_users_to_radio_on_their_mount() {
    use crate::models::user::{AudioSource, RadioSlots, RadioStation};
    let (client, _test_db) = setup_db().await;
    let station = |key: &str| RadioStation::from_key(key).expect("catalogue station");

    let mut ids = Vec::new();
    for (name, settings) in [
        // On the classical mount, with a Nightride pick left over from
        // before they moved to icecast.
        (
            "mig220_classical",
            json!({"audio_source": "icecast", "icecast_stream": "classical", "radio_station": "datawave"}),
        ),
        // Never picked a mount: was on chill.
        ("mig220_chill", json!({"audio_source": "icecast"})),
        // A radio listener tuned outside the default slots.
        ("mig220_ambient", json!({"radio_station": "rektify"})),
        // Nothing to migrate.
        ("mig220_fresh", json!({})),
    ] {
        let user = User::create(
            &client,
            UserParams {
                fingerprint: format!("fp-{name}"),
                username: name.to_string(),
                settings,
            },
        )
        .await
        .expect("failed to create user");
        ids.push(user.id);
    }
    let [classical, chill, ambient, fresh] = ids[..] else {
        panic!("four users");
    };

    client
        .batch_execute(include_str!(
            "../../migrations/220_retire_icecast_audio_source.sql"
        ))
        .await
        .expect("migration 220");

    let source = User::audio_source(&client, classical).await.unwrap();
    assert_eq!(source, AudioSource::Radio);
    let tuned = User::radio_station(&client, classical).await.unwrap();
    assert_eq!(tuned, station("classical"));
    let slots = User::radio_slots(&client, classical).await.unwrap();
    assert_eq!(slots.get(0), Some(station("classical")));
    assert_eq!(slots.get(1), Some(station("nightride")));

    let tuned = User::radio_station(&client, chill).await.unwrap();
    assert_eq!(tuned.label(), "lofi");
    let slots = User::radio_slots(&client, chill).await.unwrap();
    assert_eq!(slots.get(0), Some(station("chill")));

    let slots = User::radio_slots(&client, ambient).await.unwrap();
    assert_eq!(slots.get(0), Some(station("rektify")));

    let slots = User::radio_slots(&client, fresh).await.unwrap();
    assert_eq!(slots, RadioSlots::default());

    // Switching source and back keeps the mount.
    User::set_audio_source(&client, classical, AudioSource::Youtube)
        .await
        .unwrap();
    let tuned = User::radio_station(&client, classical).await.unwrap();
    assert_eq!(tuned, station("classical"));

    // A station pick sticks, and retuning does not move the slots.
    User::set_radio_station(&client, classical, station("plaza"))
        .await
        .unwrap();
    let tuned = User::radio_station(&client, classical).await.unwrap();
    assert_eq!(tuned, station("plaza"));
    let slots = User::radio_slots(&client, classical).await.unwrap();
    assert_eq!(slots.get(0), Some(station("classical")));
}

#[tokio::test]
async fn set_radio_slot_changes_one_stored_slot() {
    use crate::models::user::RadioStation;
    let (client, _test_db) = setup_db().await;
    let station = |key: &str| RadioStation::from_key(key).expect("catalogue station");

    let user = User::create(
        &client,
        UserParams {
            fingerprint: "fp-radio-slot".to_string(),
            username: "radio_slot_user".to_string(),
            settings: json!({"theme": "dark"}),
        },
    )
    .await
    .expect("failed to create user");
    let slots = || async { User::radio_slots(&client, user.id).await.unwrap() };

    // Nothing saved yet: the write lands on the defaults.
    User::set_radio_slot(&client, user.id, 2, Some(station("plaza")))
        .await
        .unwrap();
    // A second writer that never saw the first pin does not undo it.
    User::set_radio_slot(&client, user.id, 0, Some(station("mellow")))
        .await
        .unwrap();
    let stored = slots().await;
    assert_eq!(stored.get(0), Some(station("mellow")));
    assert_eq!(stored.get(1), Some(station("nightride")));
    assert_eq!(stored.get(2), Some(station("plaza")));

    // Pinning a station that already holds a slot moves it.
    User::set_radio_slot(&client, user.id, 1, Some(station("plaza")))
        .await
        .unwrap();
    let stored = slots().await;
    assert_eq!(stored.get(1), Some(station("plaza")));
    assert_eq!(stored.get(2), None);

    User::set_radio_slot(&client, user.id, 0, None)
        .await
        .unwrap();
    let stored = slots().await;
    assert_eq!(stored.get(0), None);
    assert_eq!(stored.get(1), Some(station("plaza")));

    assert!(
        User::set_radio_slot(&client, user.id, crate::radio::RADIO_SLOTS, None)
            .await
            .is_err()
    );
    let refreshed = User::get(&client, user.id).await.unwrap().unwrap();
    assert_eq!(refreshed.settings["theme"], json!("dark"));
}

#[test]
fn radio_settings_read_the_station_and_pinned_slots() {
    use crate::models::user::{extract_radio_slots, extract_radio_station};
    let settings = json!({
        "audio_source": "radio",
        "radio_station": "rektify",
        "radio_slots": ["spacesynth", null, "rektify", "nope"]
    });
    assert_eq!(extract_radio_station(&settings).as_str(), "rektify");
    let slots = extract_radio_slots(&settings);
    assert_eq!(slots.get(0).map(|s| s.as_str()), Some("spacesynth"));
    assert_eq!(slots.get(1), None);
    assert_eq!(slots.get(2).map(|s| s.as_str()), Some("rektify"));
    assert_eq!(slots.get(3), None);
    // No slots saved: the defaults, whatever station is current.
    let settings = json!({ "radio_station": "spacesynth" });
    assert_eq!(
        extract_radio_slots(&settings),
        crate::models::user::RadioSlots::default()
    );
}
#[test]
fn artboard_disclaimer_defaults_on_and_reads_explicit_choices() {
    use super::user::extract_artboard_disclaimer;
    for settings in [
        json!({}),
        json!({"artboard_disclaimer": null}),
        json!({"artboard_disclaimer": "off"}),
    ] {
        assert!(extract_artboard_disclaimer(&settings));
    }
    assert!(!extract_artboard_disclaimer(
        &json!({"artboard_disclaimer": false})
    ));
    assert!(extract_artboard_disclaimer(
        &json!({"artboard_disclaimer": true})
    ));
}

#[test]
fn an_ascii_piece_serialises_as_its_key() {
    use crate::models::user::{AsciiPiece, Scene, SceneStyle};
    let piece = AsciiPiece {
        scene: Scene::AlpineDawn,
        style: SceneStyle::Pixels,
    };
    assert_eq!(
        serde_json::to_string(&piece).unwrap(),
        "\"alpine_dawn_pixels\""
    );
    assert_eq!(
        serde_json::from_str::<AsciiPiece>("\"alpine_dawn_pixels\"").unwrap(),
        piece
    );
    assert!(serde_json::from_str::<AsciiPiece>("\"night_coast\"").is_err());
    for piece in AsciiPiece::ALL {
        assert_eq!(AsciiPiece::from_key(piece.as_str()), Some(piece));
    }
}

#[test]
fn ascii_selections_round_trip_and_cycle_through_random_modes() {
    use crate::models::user::{AsciiSelection, Screensaver, extract_screensaver};
    for selection in AsciiSelection::ALL {
        let json = serde_json::to_value(selection).unwrap();
        assert_eq!(json, serde_json::json!(selection.as_str()));
        assert_eq!(
            serde_json::from_value::<AsciiSelection>(json).unwrap(),
            selection
        );
        assert_eq!(selection.cycle(true).cycle(false), selection);
        assert_eq!(
            extract_screensaver(&serde_json::json!({"screensaver": selection.as_str()})),
            Screensaver::On(selection)
        );
    }
    assert_eq!(AsciiSelection::Random.cycle(true), AsciiSelection::Randomer);
    assert_eq!(
        AsciiSelection::Randomer.cycle(true),
        AsciiSelection::DEFAULT
    );
}
