use chrono::{DateTime, Datelike, Duration, Months, NaiveDate, Utc};

use crate::models::artboard_piece::{ApplauseOutcome, ArtboardPiece, HangOutcome, PieceListing};
use crate::models::artboard_piece_test::hang_params;
use crate::models::chips::{ChipMove, Difficulty, UserChips};
use crate::models::drink_round::Bar;
use crate::models::drinks::UserDrinks;
use crate::models::leaderboard::{OnlineTimeIncrement, apply_online_time_batch};
use crate::models::profile_award::{
    AwardRoll, AwardRollEntry, ChatBadgePicks, DARKROOM_BEACON_AWARD_CATEGORY,
    GALLERY_AWARD_CATEGORY, LATE_TIME_AWARD_CATEGORY, LATEANIA_ARCHDEMON_AWARD_CATEGORY,
    LATEANIA_FRONTIER_KING_AWARD_CATEGORY, LATEANIA_KAETHYR_ASCENDANT_AWARD_CATEGORY,
    LATEANIA_SUNDERING_DEEP_AWARD_CATEGORY, NETHACK_AMULET_AWARD_CATEGORY,
    NETHACK_ASCENSION_AWARD_CATEGORY, TOP_DRINKERS_AWARD_CATEGORY, award_badge,
    award_category_label, chat_label_badges, claim_previous_month_award_announcement,
    find_profile_awards_by_ids, format_score_value, is_milestone_award, is_rankless_award,
    list_profile_awards_for_user, snapshot_previous_month_profile_awards,
};
use crate::models::rubiks_cube::DailyWin as RubiksCubeDailyWin;
use crate::models::sliding_puzzle::DailyWin as SlidingPuzzleDailyWin;
use crate::models::sudoku::DailyWin as SudokuDailyWin;
use crate::models::tetris::HighScore as LaterisHighScore;
use crate::test_utils::{
    create_test_user, roll_artboard_pieces_back_a_month, roll_drink_pours_back_a_month,
    roll_high_scores_back_a_month, test_db,
};

/// Online time for a fixture: `milliseconds` of unbroken presence from
/// `start`. The month is the board's, whatever `start` says.
fn online(
    user_id: uuid::Uuid,
    month_start: NaiveDate,
    start: DateTime<Utc>,
    milliseconds: i64,
) -> OnlineTimeIncrement {
    OnlineTimeIncrement {
        user_id,
        month_start,
        span_start: start,
        span_end: start + Duration::milliseconds(milliseconds),
    }
}

#[test]
fn lateania_boss_awards_have_profile_badge_codes() {
    assert_eq!(award_badge(LATEANIA_ARCHDEMON_AWARD_CATEGORY, 1), "LMG");
    assert_eq!(award_badge(LATEANIA_FRONTIER_KING_AWARD_CATEGORY, 1), "LKN");
    assert_eq!(
        award_badge(LATEANIA_SUNDERING_DEEP_AWARD_CATEGORY, 1),
        "LYS"
    );
    assert_eq!(
        award_category_label(LATEANIA_ARCHDEMON_AWARD_CATEGORY),
        "Lateania Archdemon"
    );
    assert_eq!(
        award_category_label(LATEANIA_SUNDERING_DEEP_AWARD_CATEGORY),
        "Lateania Sundering Deep"
    );
    assert_eq!(
        format_score_value(LATEANIA_FRONTIER_KING_AWARD_CATEGORY, 20_000),
        "20000 chips"
    );
    assert_eq!(
        format_score_value(LATEANIA_SUNDERING_DEEP_AWARD_CATEGORY, 10_000),
        "10000 chips"
    );
    assert_eq!(
        award_badge(LATEANIA_KAETHYR_ASCENDANT_AWARD_CATEGORY, 1),
        "LKA"
    );
    assert_eq!(
        award_category_label(LATEANIA_KAETHYR_ASCENDANT_AWARD_CATEGORY),
        "Lateania Kaethyr Ascendant"
    );
    assert_eq!(
        format_score_value(LATEANIA_KAETHYR_ASCENDANT_AWARD_CATEGORY, 10_000),
        "10000 chips"
    );
}

#[test]
fn nethack_milestone_awards_have_profile_badge_codes() {
    // Rankless like the Lateania bosses: bare code, no rank suffix.
    assert_eq!(award_badge(NETHACK_AMULET_AWARD_CATEGORY, 1), "NHA");
    assert_eq!(award_badge(NETHACK_ASCENSION_AWARD_CATEGORY, 1), "NHY");
    assert_eq!(
        award_category_label(NETHACK_ASCENSION_AWARD_CATEGORY),
        "NetHack Ascension"
    );
    assert_eq!(
        format_score_value(NETHACK_AMULET_AWARD_CATEGORY, 10_000),
        "10000 chips"
    );
}

#[test]
fn the_beacon_ending_has_its_own_badge_above_the_plain_escape() {
    assert_eq!(award_badge(DARKROOM_BEACON_AWARD_CATEGORY, 1), "ADB");
    assert_eq!(
        award_category_label(DARKROOM_BEACON_AWARD_CATEGORY),
        "A Dark Room Homefleet"
    );
    assert_eq!(
        format_score_value(DARKROOM_BEACON_AWARD_CATEGORY, 10_000),
        "10000 chips"
    );
}

fn label(held: &[(&str, i32)], picks: &ChatBadgePicks) -> Vec<String> {
    let held: Vec<(String, i32)> = held
        .iter()
        .map(|(category, rank)| (category.to_string(), *rank))
        .collect();
    chat_label_badges(&held, picks)
}

#[test]
fn chat_labels_keep_only_the_top_badge_of_each_game() {
    let auto = ChatBadgePicks::Auto;
    // Everything a player could hold on three ladders folds to three badges.
    let held = [
        ("lateania_archdemon", 1),
        ("lateania_frontier_king", 1),
        ("lateania_sundering_deep", 1),
        ("lateania_kaethyr_ascendant", 1),
        ("nethack_amulet", 1),
        ("nethack_ascension", 1),
        ("dcss_orb", 1),
        ("dcss_win", 1),
    ];
    assert_eq!(label(&held, &auto), ["LKA", "NHY", "DCW"]);

    // A partial ladder collapses to the highest rung actually held, not to
    // the ladder's top rung.
    let partial = [("lateania_archdemon", 1), ("lateania_frontier_king", 1)];
    assert_eq!(label(&partial, &auto), ["LKN"]);
    assert_eq!(label(&[("brogue_escape", 1)], &auto), ["BRE"]);
    let brogue = [("brogue_escape", 1), ("brogue_mastery", 1)];
    assert_eq!(label(&brogue, &auto), ["BRM"]);

    // A Dark Room: flying out holding the fleet beacon supersedes the plain
    // escape, which is what the second ending needed a ladder for.
    let darkroom = [("darkroom_escape", 1), ("darkroom_beacon", 1)];
    assert_eq!(label(&darkroom, &auto), ["ADB"]);
}

/// Auto shows the first three in label order (rank, then category
/// priority); picks show exactly the picked rows held, in the picked order.
#[test]
fn chat_labels_show_three_badges_in_auto_or_picked_order() {
    let held = [
        ("top_drinkers", 1),
        ("snake", 3),
        ("greendragon_dragon", 1),
        ("lateania_archdemon", 1),
        ("lateania_frontier_king", 1),
        ("twenty_forty_eight", 1),
        ("top_chips", 1),
        ("arcade_wins", 1),
    ];
    assert_eq!(
        label(&held, &ChatBadgePicks::Auto),
        ["AW1", "CHIP1", "24#1"]
    );

    // A ladder is picked by its row key and shows its top rung held; a pick
    // not held right now (Lateris) leaves its slot empty, it is not filled.
    let picks = ChatBadgePicks::Picked(vec!["snake", "tetris", "lateania_archdemon"]);
    assert_eq!(label(&held, &picks), ["SN3", "LKN"]);

    assert!(label(&held, &ChatBadgePicks::Picked(Vec::new())).is_empty());
    assert!(label(&[], &ChatBadgePicks::Auto).is_empty());
}

/// The #lounge roll is posted by whichever replica claims the month first,
/// and never again. A month whose snapshot wrote nothing stays unclaimed, so
/// the announcement is not spent on an empty roll.
#[tokio::test]
async fn the_award_announcement_is_claimed_once_per_month() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let holder = create_test_user(&test_db.db, "award-roll-holder").await;
    let last_month = (Utc::now().date_naive().with_day(1).expect("day 1"))
        .checked_sub_months(Months::new(1))
        .expect("last month");

    assert_eq!(
        claim_previous_month_award_announcement(&client)
            .await
            .expect("claim before the snapshot"),
        None,
        "a month with no awards must not spend the claim"
    );

    apply_online_time_batch(
        &mut client,
        uuid::Uuid::now_v7(),
        Utc::now(),
        &[online(
            holder.id,
            last_month,
            Utc::now() - Duration::days(40),
            7_500,
        )],
    )
    .await
    .expect("online time");
    snapshot_previous_month_profile_awards(&mut client)
        .await
        .expect("snapshot");

    assert_eq!(
        claim_previous_month_award_announcement(&client)
            .await
            .expect("first claim"),
        Some(AwardRoll {
            period_month: last_month,
            entries: vec![AwardRollEntry {
                username: holder.username.clone(),
                category: LATE_TIME_AWARD_CATEGORY.to_string(),
                rank: 1,
                score_value: 7_500,
            }],
        })
    );
    assert_eq!(
        claim_previous_month_award_announcement(&client)
            .await
            .expect("second claim"),
        None,
        "the roll must be announced once"
    );
}

#[test]
fn the_late_time_badge_carries_no_rank_digit_and_is_not_a_milestone() {
    assert_eq!(award_badge(LATE_TIME_AWARD_CATEGORY, 1), "LATE");
    assert_eq!(award_category_label(LATE_TIME_AWARD_CATEGORY), "Late Time");
    // 37h 12m 59s: minutes are floored, never rounded up.
    assert_eq!(
        format_score_value(LATE_TIME_AWARD_CATEGORY, 133_979_000),
        "37h 12m online"
    );
    assert!(is_rankless_award(LATE_TIME_AWARD_CATEGORY));
    assert!(!is_milestone_award(LATE_TIME_AWARD_CATEGORY));
}

/// Only last month's first place gets the badge, and the month settles on
/// the first pass: time that spills into last month after the rollover
/// cannot crown a second player on a later pass.
#[tokio::test]
async fn late_time_first_place_gets_the_badge_once_per_month() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let leader = create_test_user(&test_db.db, "late-time-leader").await;
    let runner_up = create_test_user(&test_db.db, "late-time-runner-up").await;

    let this_month = Utc::now().date_naive().with_day(1).expect("first of month");
    let last_month = this_month
        .checked_sub_months(Months::new(1))
        .expect("previous month");
    let hours = |count: i64| count * 3_600_000;
    let at = |hour: i64| Utc::now() - Duration::days(60) + Duration::hours(hour);
    apply_online_time_batch(
        &mut client,
        uuid::Uuid::now_v7(),
        Utc::now(),
        &[
            online(leader.id, last_month, at(0), hours(40)),
            online(runner_up.id, last_month, at(0), hours(30)),
            // This month's time is not last month's standings.
            online(runner_up.id, this_month, at(31), hours(100)),
        ],
    )
    .await
    .expect("online time");

    snapshot_previous_month_profile_awards(&mut client)
        .await
        .expect("snapshot");
    // The runner-up overtakes in last month's post-rollover spill.
    apply_online_time_batch(
        &mut client,
        uuid::Uuid::now_v7(),
        Utc::now(),
        &[online(runner_up.id, last_month, at(140), hours(20))],
    )
    .await
    .expect("spill");
    snapshot_previous_month_profile_awards(&mut client)
        .await
        .expect("snapshot again");

    let won: Vec<_> = list_profile_awards_for_user(&client, leader.id)
        .await
        .expect("awards")
        .into_iter()
        .filter(|award| award.category == LATE_TIME_AWARD_CATEGORY)
        .collect();
    assert_eq!(won.len(), 1, "the daily snapshot must grant once");
    assert_eq!(won[0].rank, 1);
    assert_eq!(won[0].period_month, last_month);
    assert_eq!(won[0].score_value, hours(40));
    assert_eq!(won[0].badge(), "LATE");

    let lost: Vec<_> = list_profile_awards_for_user(&client, runner_up.id)
        .await
        .expect("awards")
        .into_iter()
        .filter(|award| award.category == LATE_TIME_AWARD_CATEGORY)
        .collect();
    assert!(lost.is_empty(), "only first place gets the badge: {lost:?}");
}

/// Top Drinkers is retired: last month's biggest drinker gets no new `DRNK`
/// from the snapshot, while a `DRNK` granted before the retirement still
/// lists on the profile, bare like Late Time's.
#[tokio::test]
async fn top_drinkers_grants_no_new_badge_and_keeps_the_old_ones() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let barfly = create_test_user(&test_db.db, "drnk-barfly").await;
    UserDrinks::record_purchase(&client, barfly.id, Bar::Tavern, 1_000, true)
        .await
        .expect("pour");
    roll_drink_pours_back_a_month(&client).await;
    // A badge from before the retirement, the row the snapshot used to write.
    let held_month = NaiveDate::from_ymd_opt(2026, 1, 1).expect("month");
    client
        .execute(
            "INSERT INTO profile_awards (user_id, category, period_month, rank, score_value)
             VALUES ($1, $2, $3, 1, 1400)",
            &[&barfly.id, &TOP_DRINKERS_AWARD_CATEGORY, &held_month],
        )
        .await
        .expect("historical award");

    snapshot_previous_month_profile_awards(&mut client)
        .await
        .expect("snapshot");

    let held: Vec<_> = list_profile_awards_for_user(&client, barfly.id)
        .await
        .expect("awards")
        .into_iter()
        .filter(|award| award.category == TOP_DRINKERS_AWARD_CATEGORY)
        .collect();
    assert_eq!(held.len(), 1, "the snapshot grants no new DRNK: {held:?}");
    assert_eq!(held[0].period_month, held_month);
    assert_eq!(held[0].badge(), "DRNK");
    assert!(is_rankless_award(TOP_DRINKERS_AWARD_CATEGORY));
    assert!(!is_milestone_award(TOP_DRINKERS_AWARD_CATEGORY));
    assert_eq!(
        format_score_value(TOP_DRINKERS_AWARD_CATEGORY, 1_400),
        "1400 buzz"
    );
}

/// Every board settles on the first pass that writes it. A placed player
/// who beats their own best this month takes that best out of last month's
/// window, and a later pass (a restart, the 24h fallback) would rank the
/// month again without them: the conflict key includes the user, so the next
/// player down would get a fresh medal beside the three already handed out.
#[tokio::test]
async fn a_score_board_settles_on_the_first_snapshot_pass() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let mut players = Vec::new();
    for (name, best) in [
        ("lateris-first", 400),
        ("lateris-second", 300),
        ("lateris-third", 200),
        ("lateris-fourth", 100),
    ] {
        let player = create_test_user(&test_db.db, name).await;
        LaterisHighScore::update_score_if_higher(&client, player.id, best)
            .await
            .expect("best");
        players.push(player);
    }
    roll_high_scores_back_a_month(&client, "tetris_high_scores").await;

    snapshot_previous_month_profile_awards(&mut client)
        .await
        .expect("snapshot");
    // Third place beats their best this month; last month no longer sees it.
    LaterisHighScore::update_score_if_higher(&client, players[2].id, 500)
        .await
        .expect("new best");
    snapshot_previous_month_profile_awards(&mut client)
        .await
        .expect("snapshot again");

    let mut placements = Vec::new();
    for player in &players {
        let awards = list_profile_awards_for_user(&client, player.id)
            .await
            .expect("awards");
        for award in awards {
            placements.push((player.username.clone(), award.category, award.rank));
        }
    }
    assert_eq!(
        placements,
        vec![
            (players[0].username.clone(), "tetris".to_string(), 1),
            (players[1].username.clone(), "tetris".to_string(), 2),
            (players[2].username.clone(), "tetris".to_string(), 3),
        ]
    );
}

/// The persisted Arcade Wins award must score the same roster as the live
/// board: every `DailyPuzzle`, at `Difficulty::points` weights. A player
/// whose month came from Sliding Puzzle and Rubik's Cube outranks one easy
/// Sudoku, exactly as the leaderboard page shows it.
#[tokio::test]
async fn arcade_wins_snapshot_scores_every_daily_puzzle_in_the_roster() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let roster = create_test_user(&test_db.db, "arcade-award-roster").await;
    let classic = create_test_user(&test_db.db, "arcade-award-classic").await;

    let this_month = Utc::now().date_naive().with_day(1).expect("first of month");
    let last_month = this_month
        .checked_sub_months(Months::new(1))
        .expect("previous month");
    let played_on = last_month + Duration::days(3);

    SlidingPuzzleDailyWin::record_win(&client, roster.id, Difficulty::Hard, played_on, 90)
        .await
        .expect("sliding puzzle win");
    RubiksCubeDailyWin::record_win(&client, roster.id, played_on)
        .await
        .expect("rubik's cube win");
    SudokuDailyWin::record_win(&client, classic.id, "easy".to_string(), played_on, 1)
        .await
        .expect("sudoku win");

    snapshot_previous_month_profile_awards(&mut client)
        .await
        .expect("snapshot");

    let arcade_award = |awards: Vec<crate::models::profile_award::ProfileAward>| {
        awards
            .into_iter()
            .find(|award| award.category == "arcade_wins")
            .map(|award| (award.rank, award.score_value))
    };
    let roster_award = arcade_award(
        list_profile_awards_for_user(&client, roster.id)
            .await
            .expect("roster awards"),
    );
    let classic_award = arcade_award(
        list_profile_awards_for_user(&client, classic.id)
            .await
            .expect("classic awards"),
    );
    assert_eq!(
        roster_award,
        Some((1, Difficulty::Hard.points() + Difficulty::Medium.points())),
        "hard Sliding Puzzle plus Rubik's Cube leads the month"
    );
    assert_eq!(classic_award, Some((2, Difficulty::Easy.points())));
}

/// The gallery award ranks hangers by their best piece's applause, breaks a
/// tie toward the earlier hang so a tie never doubles the prize, needs the
/// applause floor to rank at all, and pays its chips exactly once: however
/// many replicas run the snapshot, and however the applause moves after the
/// month is settled.
#[tokio::test]
async fn the_gallery_award_ranks_best_pieces_and_pays_once() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let winner = create_test_user(&test_db.db, "gallery-award-winner").await;
    let runner_up = create_test_user(&test_db.db, "gallery-award-second").await;
    let unranked = create_test_user(&test_db.db, "gallery-award-quiet").await;
    let fans: Vec<_> = {
        let mut fans = Vec::new();
        for n in 0..4 {
            fans.push(create_test_user(&test_db.db, &format!("gallery-award-fan-{n}")).await);
        }
        fans
    };

    let hang = |user_id, title: &str, hash: &str| {
        let params = hang_params(user_id, title, hash);
        async {
            match ArtboardPiece::hang(&client, params).await.expect("hang") {
                HangOutcome::Hung(piece) => piece,
                other => panic!("expected a hang, got {other:?}"),
            }
        }
    };
    // The winner's best piece has four hands; a weaker second piece must not
    // add to the score. The runner-up ties at four but hung later, which
    // is what decides second place: with RANK both would be paid first.
    let best = hang(winner.id, "best", "hash-best").await;
    let lesser = hang(winner.id, "lesser", "hash-lesser").await;
    let second = hang(runner_up.id, "second", "hash-second").await;
    let quiet = hang(unranked.id, "quiet", "hash-quiet").await;
    for fan in &fans {
        ArtboardPiece::toggle_applause(&client, best.id, fan.id)
            .await
            .expect("applaud");
    }
    ArtboardPiece::toggle_applause(&client, lesser.id, fans[0].id)
        .await
        .expect("applaud");
    for fan in &fans {
        ArtboardPiece::toggle_applause(&client, second.id, fan.id)
            .await
            .expect("applaud");
    }
    for fan in &fans[..2] {
        ArtboardPiece::toggle_applause(&client, quiet.id, fan.id)
            .await
            .expect("applaud");
    }
    roll_artboard_pieces_back_a_month(&client).await;

    let first_pass = snapshot_previous_month_profile_awards(&mut client)
        .await
        .expect("snapshot");
    assert_eq!(
        first_pass.gallery_prizes_paid,
        vec![(winner.id, 1, 40_000), (runner_up.id, 2, 15_000)]
    );

    // The month is closed at the rollover: late applause is refused, and
    // the re-run (a restart, the 24h fallback, another replica) pays
    // nobody because the month already has its rows.
    assert_eq!(
        ArtboardPiece::toggle_applause(&client, quiet.id, fans[2].id)
            .await
            .expect("late applause"),
        ApplauseOutcome::Closed
    );
    let second_pass = snapshot_previous_month_profile_awards(&mut client)
        .await
        .expect("snapshot again");
    assert!(
        second_pass.gallery_prizes_paid.is_empty(),
        "a re-run pays nothing"
    );

    let gallery_award = |awards: Vec<crate::models::profile_award::ProfileAward>| {
        awards
            .into_iter()
            .find(|award| award.category == GALLERY_AWARD_CATEGORY)
            .map(|award| (award.badge(), award.score_value))
    };
    let awards = list_profile_awards_for_user(&client, winner.id)
        .await
        .expect("awards");
    assert_eq!(gallery_award(awards), Some(("ART1".to_string(), 4)));
    let awards = list_profile_awards_for_user(&client, runner_up.id)
        .await
        .expect("awards");
    assert_eq!(gallery_award(awards), Some(("ART2".to_string(), 4)));
    let awards = list_profile_awards_for_user(&client, unranked.id)
        .await
        .expect("awards");
    assert_eq!(
        gallery_award(awards),
        None,
        "two hands were under the floor when the month settled; the third came too late"
    );

    let balance = UserChips::find(&client, winner.id)
        .await
        .expect("chips")
        .expect("the prize opened a balance");
    assert_eq!(balance.balance, 40_000);
    let ledger = client
        .query(
            "SELECT delta, source_ref FROM chip_ledger WHERE user_id = $1 AND reason = $2",
            &[&winner.id, &ChipMove::ArtboardPrize.reason()],
        )
        .await
        .expect("ledger");
    assert_eq!(ledger.len(), 1, "one prize row, however many passes ran");
    // The prize row points at its award, so a ledger reader can say which
    // month and which place it was for.
    let award_id: uuid::Uuid = ledger[0]
        .get::<_, String>("source_ref")
        .parse()
        .expect("the ref is the award id");
    let awards = find_profile_awards_by_ids(&client, &[award_id])
        .await
        .expect("awards by id");
    let award = awards.get(&award_id).expect("the award behind the prize");
    assert_eq!(
        (award.category.as_str(), award.rank),
        (GALLERY_AWARD_CATEGORY, 1)
    );

    // The hall of fame shows the winner first.
    let hall = ArtboardPiece::list(&client, winner.id, PieceListing::HallOfFame)
        .await
        .expect("hall of fame");
    assert_eq!(hall.first().map(|piece| piece.id), Some(best.id));
}

/// The badge rows cover every badge a label can show, each category exactly
/// once, with every game ladder folded into a single row.
#[test]
fn chat_badge_rows_cover_every_category_once_with_one_row_per_ladder() {
    use crate::models::profile_award::{BADGE_LADDERS, all_award_categories, chat_badge_rows};

    let rows = chat_badge_rows();
    let mut covered: Vec<&str> = rows
        .iter()
        .flat_map(|row| row.categories.iter().copied())
        .collect();
    covered.sort_unstable();
    let mut on_chat = all_award_categories();
    on_chat.sort_unstable();
    assert_eq!(covered, on_chat);

    for ladder in BADGE_LADDERS {
        let owning: Vec<_> = rows
            .iter()
            .filter(|row| ladder.iter().any(|rung| row.categories.contains(rung)))
            .collect();
        assert_eq!(owning.len(), 1, "one row per ladder");
        assert_eq!(owning[0].categories, ladder.to_vec());
    }
    let lateania = rows
        .iter()
        .find(|row| row.label == "Lateania bosses")
        .expect("lateania row");
    assert_eq!(lateania.codes, "LMG LKN LYS LKA");
}

/// The picker offers only what the user holds, each row showing the one
/// badge the label would print: a ladder's top rung, a monthly award's rank.
#[test]
fn held_chat_badge_rows_list_only_what_the_user_holds() {
    use crate::models::profile_award::held_chat_badge_rows;

    let held = vec![
        (LATEANIA_ARCHDEMON_AWARD_CATEGORY.to_string(), 1),
        (LATEANIA_FRONTIER_KING_AWARD_CATEGORY.to_string(), 1),
        ("arcade_wins".to_string(), 2),
    ];

    let rows: Vec<(&str, String)> = held_chat_badge_rows(&held)
        .into_iter()
        .map(|row| (row.label, row.codes))
        .collect();

    assert_eq!(
        rows,
        vec![
            ("Arcade Wins", "AW2".to_string()),
            ("Lateania bosses", "LKN".to_string()),
        ]
    );
    assert!(held_chat_badge_rows(&[]).is_empty());
}

/// The label query reads the author's picks from `users.settings`: auto
/// shows the first three held, picks choose and order them.
#[tokio::test]
async fn chat_label_query_follows_the_authors_picks() {
    use crate::models::profile_award::grant_unique_milestone_award;
    use crate::models::user::User;

    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let user = create_test_user(&test_db.db, "pick-badges").await;
    for category in [
        LATEANIA_ARCHDEMON_AWARD_CATEGORY,
        LATEANIA_FRONTIER_KING_AWARD_CATEGORY,
        NETHACK_AMULET_AWARD_CATEGORY,
        "greendragon_dragon",
        "brogue_escape",
    ] {
        grant_unique_milestone_award(&client, user.id, category, 1)
            .await
            .expect("grant");
    }
    let shown = || async {
        User::list_chat_author_metadata(&client, &[user.id])
            .await
            .expect("metadata")
            .into_iter()
            .next()
            .expect("author row")
            .profile_award_badges
    };

    assert_eq!(
        shown().await.as_deref(),
        Some("LKN NHA GDS"),
        "auto, top rung"
    );

    client
        .execute(
            "UPDATE users SET settings = settings || jsonb_build_object('chat_badges', $2::jsonb)
             WHERE id = $1",
            &[
                &user.id,
                &serde_json::json!(["brogue_escape", LATEANIA_ARCHDEMON_AWARD_CATEGORY]),
            ],
        )
        .await
        .expect("pick badges");
    assert_eq!(shown().await.as_deref(), Some("BRE LKN"));

    client
        .execute(
            "UPDATE users SET settings = settings || jsonb_build_object('chat_badges', '[]'::jsonb)
             WHERE id = $1",
            &[&user.id],
        )
        .await
        .expect("pick none");
    assert_eq!(shown().await, None);
}
