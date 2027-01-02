use super::*;

fn key(item_id: &str, video_id: &str) -> ItemKey {
    ItemKey {
        item_id: item_id.to_string(),
        video_id: video_id.to_string(),
    }
}

/// A three-minute track the server started at `started_at_ms`.
fn snapshot(key: &ItemKey, started_at_ms: i64) -> Snapshot {
    Snapshot {
        key: key.clone(),
        started_at_ms: Some(started_at_ms),
        duration_ms: Some(180_000),
        is_stream: false,
    }
}

fn track(key: &ItemKey, start_s: u64) -> Option<Track> {
    Some(Track {
        key: key.clone(),
        start: Start::At(start_s),
    })
}

fn live_track(key: &ItemKey) -> Option<Track> {
    Some(Track {
        key: key.clone(),
        start: Start::Live,
    })
}

/// The catch-up burst a fresh socket gets while `key` plays, in the
/// server's order: mode, queue, then the load.
fn join(follower: &mut QueueFollower, key: &ItemKey, started_at_ms: i64, now: Instant) {
    follower.socket_up();
    follower.source_changed(QueueMode::Youtube);
    follower.queue_update(Some(snapshot(key, started_at_ms)));
    follower.load_video(key.clone(), false, now);
}

#[test]
fn a_track_found_playing_starts_where_the_wall_clocks_put_it() {
    let now = Instant::now();
    let a = key("item-a", "aaaaaaaaaaa");
    let mut follower = QueueFollower::default();
    join(&mut follower, &a, 1_000_000, now);

    assert_eq!(follower.wanted(now, 1_042_500), track(&a, 42));
    // Later by the monotonic clock changes nothing: a join reads the wall.
    assert_eq!(
        follower.wanted(now + Duration::from_secs(30), 1_042_500),
        track(&a, 42)
    );
}

#[test]
fn a_join_near_the_end_or_with_a_clock_far_off_starts_from_the_top() {
    let now = Instant::now();
    let a = key("item-a", "aaaaaaaaaaa");
    let mut follower = QueueFollower::default();
    join(&mut follower, &a, 1_000_000, now);

    // 174 s into 180 s is still a join; inside the last five it is not.
    assert_eq!(follower.wanted(now, 1_174_000), track(&a, 174));
    assert_eq!(follower.wanted(now, 1_175_000), track(&a, 0));
    // A wall clock an hour ahead, and one behind the server's start.
    assert_eq!(follower.wanted(now, 4_600_000), track(&a, 0));
    assert_eq!(follower.wanted(now, 990_000), track(&a, 0));
}

#[test]
fn a_track_watched_become_current_is_timed_by_the_local_clock() {
    let now = Instant::now();
    let a = key("item-a", "aaaaaaaaaaa");
    let b = key("item-b", "bbbbbbbbbbb");
    let mut follower = QueueFollower::default();
    join(&mut follower, &a, 1_000_000, now);

    // The server moves on. Its wall clock is ten minutes off this one's,
    // which a watched track never reads.
    let changed = now + Duration::from_secs(60);
    follower.load_video(b.clone(), false, changed);
    follower.queue_update(Some(snapshot(&b, 1_600_000)));

    assert_eq!(follower.wanted(changed, 1_060_000), track(&b, 0));
    assert_eq!(
        follower.wanted(changed + Duration::from_secs(7), 1_067_000),
        track(&b, 7)
    );
    // Held one second short of the end, however late the start is.
    assert_eq!(
        follower.wanted(changed + Duration::from_secs(600), 1_660_000),
        track(&b, 179)
    );
}

#[test]
fn the_first_track_after_an_empty_queue_is_timed_locally_too() {
    let now = Instant::now();
    let a = key("item-a", "aaaaaaaaaaa");
    let mut follower = QueueFollower::default();
    follower.socket_up();
    follower.source_changed(QueueMode::Icecast);
    follower.queue_update(None);
    assert_eq!(follower.wanted(now, 1_000_000), None);

    let queued = now + Duration::from_secs(20);
    follower.source_changed(QueueMode::Youtube);
    follower.load_video(a.clone(), false, queued);
    follower.queue_update(Some(snapshot(&a, 9_000_000)));

    assert_eq!(
        follower.wanted(queued + Duration::from_secs(3), 1_023_000),
        track(&a, 3)
    );
}

#[test]
fn a_repeat_load_and_a_reconnect_burst_keep_the_tracks_timing() {
    let now = Instant::now();
    let a = key("item-a", "aaaaaaaaaaa");
    let b = key("item-b", "bbbbbbbbbbb");
    let mut follower = QueueFollower::default();
    join(&mut follower, &a, 1_000_000, now);
    let changed = now + Duration::from_secs(60);
    follower.load_video(b.clone(), false, changed);
    follower.queue_update(Some(snapshot(&b, 1_600_000)));

    // The server's ten-second heartbeat.
    follower.load_video(b.clone(), false, changed + Duration::from_secs(10));
    assert_eq!(
        follower.wanted(changed + Duration::from_secs(12), 0),
        track(&b, 12)
    );

    // The socket drops: nothing is wanted until the burst confirms it.
    follower.socket_up();
    assert_eq!(follower.wanted(changed + Duration::from_secs(20), 0), None);
    follower.source_changed(QueueMode::Youtube);
    follower.queue_update(Some(snapshot(&b, 1_600_000)));
    follower.load_video(b.clone(), false, changed + Duration::from_secs(21));
    assert_eq!(
        follower.wanted(changed + Duration::from_secs(22), 0),
        track(&b, 22)
    );
}

#[test]
fn a_stream_and_the_fallback_start_from_the_top_and_restart() {
    let now = Instant::now();
    let live = key("item-live", "lllllllllll");
    let mut follower = QueueFollower::default();
    follower.socket_up();
    follower.source_changed(QueueMode::Youtube);
    follower.queue_update(Some(Snapshot {
        is_stream: true,
        duration_ms: None,
        ..snapshot(&live, 1_000_000)
    }));
    follower.load_video(live.clone(), true, now);
    assert_eq!(follower.wanted(now, 1_500_000), live_track(&live));
    assert!(follower.restarts(&live));

    // The queue empties and the fallback source is loaded, with no queue
    // item behind it.
    let fallback = key("source-1", "fffffffffff");
    follower.load_video(fallback.clone(), false, now);
    follower.queue_update(None);
    assert_eq!(
        follower.wanted(now + Duration::from_secs(90), 1_590_000),
        track(&fallback, 0)
    );
    assert!(follower.restarts(&fallback));
    assert!(!follower.restarts(&live));

    // Staff point the fallback at another video: same id, another item.
    let repointed = key("source-1", "ggggggggggg");
    follower.load_video(repointed.clone(), false, now);
    assert_eq!(follower.wanted(now, 0), track(&repointed, 0));
}

/// The last track is skipped with nothing behind it and no fallback set:
/// the server empties the queue and loads nothing for ten seconds. The
/// skipped track is not the fallback, and is not played on or again.
#[test]
fn a_queue_that_empties_with_nothing_loaded_wants_nothing() {
    let now = Instant::now();
    let a = key("item-a", "aaaaaaaaaaa");
    let mut follower = QueueFollower::default();
    join(&mut follower, &a, 1_000_000, now);
    assert_eq!(follower.wanted(now, 1_010_000), track(&a, 10));

    follower.queue_update(None);
    assert_eq!(follower.wanted(now, 1_011_000), None);
    assert!(!follower.restarts(&a));

    // Its heartbeat, still on the wire, changes nothing.
    follower.load_video(a.clone(), false, now);
    assert_eq!(follower.wanted(now, 1_012_000), None);
}

#[test]
fn a_queued_track_does_not_restart_and_icecast_wants_nothing() {
    let now = Instant::now();
    let a = key("item-a", "aaaaaaaaaaa");
    let b = key("item-b", "bbbbbbbbbbb");
    let mut follower = QueueFollower::default();
    join(&mut follower, &a, 1_000_000, now);
    assert!(!follower.restarts(&a));

    // The queue update for the next track lands before its load: the track
    // that just ended is still not the fallback.
    follower.queue_update(Some(snapshot(&b, 1_180_000)));
    assert!(!follower.restarts(&a));

    follower.source_changed(QueueMode::Icecast);
    assert_eq!(follower.wanted(now, 1_010_000), None);
}

#[test]
fn the_player_follows_the_choice_then_the_tools_then_the_latch() {
    let fresh = Latch::default();
    let mut failed = Latch::default();
    failed.spawn_failed();
    let auto = YoutubePlayerChoice::Auto;

    assert_eq!(choose_player(auto, true, &fresh), YoutubePlayer::Mpv);
    assert_eq!(
        choose_player(auto, false, &fresh),
        YoutubePlayer::Webview(WebviewReason::NoTools)
    );
    assert_eq!(
        choose_player(auto, true, &failed),
        YoutubePlayer::Webview(WebviewReason::AfterFailure)
    );
    // Forcing mpv skips the fallback, and forcing the webview the tools.
    assert_eq!(
        choose_player(YoutubePlayerChoice::Mpv, false, &failed),
        YoutubePlayer::Mpv
    );
    assert_eq!(
        choose_player(YoutubePlayerChoice::Webview, true, &fresh),
        YoutubePlayer::Webview(WebviewReason::Forced)
    );
}

#[test]
fn every_player_has_its_wire_name() {
    let names = [
        YoutubePlayer::Mpv,
        YoutubePlayer::Webview(WebviewReason::NoTools),
        YoutubePlayer::Webview(WebviewReason::AfterFailure),
        YoutubePlayer::Webview(WebviewReason::Forced),
    ]
    .map(YoutubePlayer::wire_name);
    assert_eq!(
        names,
        [
            "mpv",
            "webview_no_tools",
            "webview_after_failure",
            "webview_forced"
        ]
    );
}

#[test]
fn a_setup_that_never_played_falls_back_on_its_first_failed_track() {
    let mut latch = Latch::default();
    assert_eq!(
        latch.track_failed(&key("item-a", "aaaaaaaaaaa")),
        TrackFate::Demoted
    );
    assert_eq!(
        choose_player(YoutubePlayerChoice::Auto, true, &latch),
        YoutubePlayer::Webview(WebviewReason::AfterFailure)
    );
}

#[test]
fn one_bad_track_among_good_ones_is_skipped_and_two_in_a_row_fall_back() {
    let (a, b, c) = (
        key("item-a", "aaaaaaaaaaa"),
        key("item-b", "bbbbbbbbbbb"),
        key("item-c", "ccccccccccc"),
    );
    let mut latch = Latch::default();
    latch.played(Rung::Audio);
    assert_eq!(latch.track_failed(&a), TrackFate::Skipped);
    // A good track in between clears the count.
    latch.played(Rung::Audio);
    assert_eq!(latch.track_failed(&b), TrackFate::Skipped);
    assert_eq!(latch.track_failed(&c), TrackFate::Demoted);
}

/// A drain handoff builds a new pairing, which meets the track that just
/// failed all over again: that is still one bad track, not two.
#[test]
fn the_same_track_failing_again_is_one_bad_track() {
    let a = key("item-a", "aaaaaaaaaaa");
    let mut latch = Latch::default();
    latch.played(Rung::Audio);
    assert_eq!(latch.track_failed(&a), TrackFate::Skipped);
    assert_eq!(latch.track_failed(&a), TrackFate::Skipped);
    assert_eq!(
        choose_player(YoutubePlayerChoice::Auto, true, &latch),
        YoutubePlayer::Mpv
    );
}

/// The fallback source comes back under the same key after every queue: a
/// failure it had before the last queue does not keep it silent.
#[test]
fn what_was_learned_about_an_item_goes_when_another_is_wanted() {
    let now = Instant::now();
    let fallback = key("source-1", "fffffffffff");
    let queued = key("item-a", "aaaaaaaaaaa");
    let mut notes = None;

    notes_on(&mut notes, &fallback).over = true;
    notes_on(&mut notes, &fallback).no_picture = true;
    // The same item, asked about again (a tick, a reconnect): kept.
    assert!(!notes_on(&mut notes, &fallback).may_start(now));

    assert!(notes_on(&mut notes, &queued).may_start(now));
    let again = notes_on(&mut notes, &fallback);
    assert!(again.may_start(now));
    assert!(!again.no_picture);
}

#[test]
fn a_restarted_item_waits_out_the_pause_and_counts_its_restarts() {
    let now = Instant::now();
    let live = key("item-live", "lllllllllll");
    let mut notes = None;
    let held = notes_on(&mut notes, &live);
    held.note_restart(now);
    assert!(!held.may_start(now + Duration::from_secs(4)));
    assert!(held.may_start(now + RESTART_PAUSE));
    held.note_restart(now + Duration::from_secs(10));
    assert_eq!(held.recent_restarts(now + Duration::from_secs(20)), 2);
    // The first one has left the window.
    assert_eq!(held.recent_restarts(now + Duration::from_secs(65)), 1);
}

/// An mpv killed in the middle of a move may have drawn in either place.
#[test]
fn a_picture_names_every_rectangle_it_may_have_left_a_frame_in() {
    let (old, new) = (
        VideoRect {
            left: 3,
            top: 10,
            cols: 18,
            rows: 5,
        },
        VideoRect {
            left: 40,
            top: 10,
            cols: 18,
            rows: 5,
        },
    );
    assert_eq!(Picture::Down.left_in(), [None, None]);
    assert_eq!(Picture::Up(old).left_in(), [Some(old), None]);
    assert_eq!(
        Picture::Moving {
            from: Some(old),
            to: new
        }
        .left_in(),
        [Some(old), Some(new)]
    );
    assert_eq!(
        Picture::Moving {
            from: None,
            to: new
        }
        .left_in(),
        [None, Some(new)]
    );
}

#[test]
fn the_format_that_played_is_kept() {
    let mut latch = Latch::default();
    assert_eq!(latch.first_rung(), Rung::Audio);
    latch.played(Rung::Audio);
    assert_eq!(latch.first_rung(), Rung::Audio);
    // The audio format failed here and the muxed one played.
    latch.played(Rung::Muxed);
    assert_eq!(latch.first_rung(), Rung::Muxed);
}

#[test]
fn what_follows_an_exit() {
    // (exit, played, restarts, rung, recent restarts) -> what follows.
    let cases = [
        // A queued track that reached its end is over.
        ((Exit::Clean, true, false, Rung::Muxed, 0), AfterExit::Done),
        // A live item or the fallback that stopped starts again.
        (
            (Exit::Clean, true, true, Rung::Muxed, 0),
            AfterExit::RestartLater,
        ),
        // So does a play that broke after it had started.
        (
            (Exit::Broken, true, false, Rung::Audio, 1),
            AfterExit::RestartLater,
        ),
        // The third stop inside the window gives the item up.
        (
            (Exit::Clean, true, true, Rung::Muxed, 2),
            AfterExit::TrackFailed,
        ),
        // A start that failed climbs the ladder once.
        (
            (Exit::Broken, false, false, Rung::Audio, 0),
            AfterExit::RetryMuxed,
        ),
        (
            (Exit::Broken, false, true, Rung::Muxed, 0),
            AfterExit::TrackFailed,
        ),
    ];
    for ((exit, played, restarts, rung, recent), expected) in cases {
        assert_eq!(
            after_exit(exit, played, restarts, rung, recent),
            expected,
            "{exit:?} played={played} restarts={restarts} {rung:?} recent={recent}"
        );
    }
}

#[test]
fn the_house_decides_whether_the_queue_plays_and_whether_it_is_seen() {
    let seat = VideoRect {
        left: 3,
        top: 10,
        cols: 18,
        rows: 5,
    };
    let playing = House {
        on_youtube: true,
        muted: false,
        silenced: false,
        video_up: false,
        seat: Some(seat),
    };
    assert_eq!(
        run(&playing),
        Run::Playing {
            picture: Some(seat)
        }
    );
    assert_eq!(
        run(&House {
            seat: None,
            ..playing
        }),
        Run::Playing { picture: None }
    );
    // A stream switched to the music (F5): heard, and the stream is seen.
    assert_eq!(
        run(&House {
            video_up: true,
            ..playing
        }),
        Run::Playing { picture: None }
    );
    // A video, or a stream with its own sound.
    assert_eq!(
        run(&House {
            silenced: true,
            video_up: true,
            ..playing
        }),
        Run::Silent
    );
    assert_eq!(
        run(&House {
            muted: true,
            ..playing
        }),
        Run::Silent
    );
    assert_eq!(
        run(&House {
            on_youtube: false,
            ..playing
        }),
        Run::Silent
    );
}

/// mpv takes seconds to start: a track that comes up behind the queue is
/// moved up to it, and one that is close enough is left alone.
#[test]
fn a_late_start_catches_up_with_the_queue() {
    assert_eq!(catch_up_target(30.0, 38), Some(38));
    assert_eq!(catch_up_target(0.0, 8), Some(8));
    assert_eq!(catch_up_target(30.0, 33), None);
    // A stream or the fallback wants the top, and is never moved.
    assert_eq!(catch_up_target(12.5, 0), None);
}

#[test]
fn only_a_video_id_becomes_a_url() {
    assert_eq!(
        watch_url("r6L-GUOA_Go").as_deref(),
        Some("https://www.youtube.com/watch?v=r6L-GUOA_Go")
    );
    for refused in [
        "",
        "short",
        "twelve_chars",
        "--script=x1",
        "aaaaaaaa aa",
        "aaaaaaaa&aa",
    ] {
        assert_eq!(watch_url(refused), None, "{refused:?}");
    }
}

/// mpv cubes its volume where the native output squares the percentage:
/// the queue is as loud as the radio at the same setting.
#[test]
fn the_house_volume_maps_onto_mpvs_curve() {
    assert_eq!(mpv_volume(0), 0);
    assert_eq!(mpv_volume(30), 45);
    assert_eq!(mpv_volume(100), 100);
    for percent in [5_u8, 30, 50, 80] {
        let native = (f64::from(percent) / 100.0).powi(2);
        let mpv = (f64::from(mpv_volume(percent)) / 100.0).powi(3);
        assert!((native - mpv).abs() < 0.01, "{percent}: {native} vs {mpv}");
    }
}

fn os_args(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

#[test]
fn queue_mpv_args_start_heard_and_unseen() {
    let args = queue_mpv_args(&QueueLaunch {
        url: "https://www.youtube.com/watch?v=r6L-GUOAhGo",
        rung: Rung::Muxed,
        start_s: 42,
        volume_percent: 30,
        ytdlp_override: None,
        ipc_path: Path::new("/run/user/1000/late-queue-42.sock"),
        log_path: Path::new("/home/a/.local/state/late/queue.log"),
    });
    assert_eq!(
        args,
        os_args(&[
            "--no-config",
            "--really-quiet",
            "--terminal=no",
            "--log-file=/home/a/.local/state/late/queue.log",
            "--vo=null",
            "--vid=no",
            "--ytdl=yes",
            "--ytdl-format=best[height<=360]/bestvideo[height<=360]+bestaudio/best",
            "--start=42",
            "--volume=45",
            "--keep-open=no",
            "--input-ipc-server=/run/user/1000/late-queue-42.sock",
            "--",
            "https://www.youtube.com/watch?v=r6L-GUOAhGo",
        ])
    );
}

#[test]
fn queue_mpv_args_for_sound_only_from_the_top_with_a_ytdlp_override() {
    let args = queue_mpv_args(&QueueLaunch {
        url: "https://www.youtube.com/watch?v=r6L-GUOAhGo",
        rung: Rung::Audio,
        start_s: 0,
        volume_percent: 100,
        ytdlp_override: Some(Path::new("/opt/yt-dlp")),
        ipc_path: Path::new("/tmp/late-queue-7.sock"),
        log_path: Path::new("/tmp/queue.log"),
    });
    assert_eq!(
        args,
        os_args(&[
            "--no-config",
            "--really-quiet",
            "--terminal=no",
            "--log-file=/tmp/queue.log",
            "--vo=null",
            "--vid=no",
            "--ytdl=yes",
            "--ytdl-format=bestaudio/best",
            "--script-opts=ytdl_hook-ytdl_path=/opt/yt-dlp",
            "--volume=100",
            "--keep-open=no",
            "--input-ipc-server=/tmp/late-queue-7.sock",
            "--",
            "https://www.youtube.com/watch?v=r6L-GUOAhGo",
        ])
    );
}

/// The picture is a second mpv: no sound, its video track on from the
/// start (mpv ends a file with no track at all), drawing nowhere until it
/// is placed, and holding its last frame so only the sound ends a track.
#[test]
fn picture_mpv_args_start_silent_and_unseen_where_the_sound_is() {
    let args = picture_mpv_args(&PictureLaunch {
        url: "https://www.youtube.com/watch?v=r6L-GUOAhGo",
        start_s: 42,
        use_shm: true,
        ytdlp_override: Some(Path::new("/opt/yt-dlp")),
        ipc_path: Path::new("/run/user/1000/late-queue-picture-42.sock"),
        log_path: Path::new("/home/a/.local/state/late/queue-picture.log"),
    });
    assert_eq!(
        args,
        os_args(&[
            "--no-config",
            "--really-quiet",
            "--terminal=no",
            "--log-file=/home/a/.local/state/late/queue-picture.log",
            "--vo=null",
            "--aid=no",
            "--vo-kitty-use-shm=yes",
            "--vo-kitty-alt-screen=no",
            "--vo-kitty-config-clear=no",
            "--ytdl=yes",
            "--ytdl-format=best[height<=360]/bestvideo[height<=360]",
            "--start=42",
            "--script-opts=ytdl_hook-ytdl_path=/opt/yt-dlp",
            "--keep-open=yes",
            // Without it a picture that reached its end stays paused when
            // it is moved back to the sound.
            "--keep-open-pause=no",
            "--input-ipc-server=/run/user/1000/late-queue-picture-42.sock",
            "--",
            "https://www.youtube.com/watch?v=r6L-GUOAhGo",
        ])
    );
}

/// The sound's mpv is never told anything about video, so a picture that
/// comes and goes cannot make it seek: hiding only swaps the picture's
/// own output, and its video track stays on.
#[test]
fn the_picture_is_hidden_by_its_output_alone() {
    let hidden: Vec<String> = hide_commands().iter().map(Value::to_string).collect();
    assert_eq!(hidden, [r#"{"command":["set_property","vo","null"]}"#]);
}

/// The picture runs on its own clock: it is moved up to the sound when the
/// two are apart, a little ahead for the seek's own cost, and left alone
/// when they are close.
#[test]
fn a_picture_that_drifted_is_moved_up_to_the_sound() {
    // It starts seconds behind.
    assert_eq!(picture_sync_target(64.0, 60.0), Some(64.5));
    // The sound waited for the network and the picture ran ahead.
    assert_eq!(picture_sync_target(60.0, 63.5), Some(60.5));
    assert_eq!(picture_sync_target(60.0, 58.5), None);
    assert_eq!(picture_sync_target(60.0, 61.0), None);
}
