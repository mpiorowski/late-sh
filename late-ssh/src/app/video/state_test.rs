use std::time::{Duration, Instant};

use chrono::Utc;
use late_core::models::article_read::WatchPosition;
use ratatui::layout::Rect;
use uuid::Uuid;

use super::*;
use crate::app::audio::client_state::{ClientKind, VideoBlocker};
use crate::paired_clients::StreamSound;

const URL: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

fn video() -> WatchRequest {
    WatchRequest {
        source: WatchSource::NewsArticle(Uuid::now_v7()),
        url: URL.to_string(),
        title: "Never gonna".to_string(),
        author: "mat".to_string(),
        shared_at: Utc::now(),
    }
}

/// A fresh player drawn over a 200x50 terminal, as `ui::draw` leaves it.
fn drawn_player(now: Instant) -> Player {
    drawn_resuming_player(now, None)
}

/// A player drawn over a 200x50 terminal, resuming from `resume_from`.
fn drawn_resuming_player(now: Instant, resume_from: Option<WatchPosition>) -> Player {
    let player = Player::new(video(), 7, now, resume_from);
    player.set_drawn(Player::layout(player.size(), Rect::new(0, 0, 200, 50)));
    player
}

fn at(position_s: u64, duration_s: Option<u64>) -> WatchPosition {
    WatchPosition {
        position_s,
        duration_s,
    }
}

#[test]
fn window_layout_is_a_capped_centered_box_at_two_sizes() {
    assert_eq!(
        Player::layout(WatchSize::Small, Rect::new(0, 0, 200, 50)),
        WatchLayout {
            // 90 percent of 200 is 180, capped at 160; 90 percent of 50 is 45.
            // The 5 spare rows split 3 above, 2 below.
            popup: Rect::new(20, 3, 160, 45),
            header: Rect::new(21, 4, 158, 2),
            body: Rect::new(21, 6, 158, 40),
            footer: Rect::new(21, 46, 158, 1),
            close: Rect::new(176, 3, 3, 1),
        }
    );
    assert_eq!(
        Player::layout(WatchSize::Small, Rect::new(0, 0, 100, 30)),
        WatchLayout {
            popup: Rect::new(5, 2, 90, 27),
            header: Rect::new(6, 3, 88, 2),
            body: Rect::new(6, 5, 88, 22),
            footer: Rect::new(6, 27, 88, 1),
            close: Rect::new(91, 2, 3, 1),
        }
    );
}

#[test]
fn full_layout_is_every_row_but_the_footer() {
    assert_eq!(
        Player::layout(WatchSize::Full, Rect::new(0, 0, 200, 50)),
        WatchLayout {
            popup: Rect::new(0, 0, 200, 50),
            header: Rect::default(),
            body: Rect::new(0, 0, 200, 49),
            footer: Rect::new(0, 49, 200, 1),
            close: Rect::default(),
        }
    );
    assert_eq!(
        Player::layout(WatchSize::Full, Rect::new(0, 0, 80, 24)),
        WatchLayout {
            popup: Rect::new(0, 0, 80, 24),
            header: Rect::default(),
            body: Rect::new(0, 0, 80, 23),
            footer: Rect::new(0, 23, 80, 1),
            close: Rect::default(),
        }
    );
}

/// A terminal too small for a body reserves nothing, so nothing plays.
#[test]
fn a_tiny_terminal_has_no_body_and_wants_no_play() {
    let player = Player::new(video(), 1, Instant::now(), None);
    player.set_drawn(Player::layout(WatchSize::Small, Rect::new(0, 0, 10, 6)));
    assert!(player.drawn().body.is_empty());
    assert_eq!(player.wanted(StreamSound::Stream), None);
}

/// Open, `f`, close: the CLI hears a play with the window's body, a place
/// with the full-screen body, then a stop, and nothing in between.
#[test]
fn sync_plays_places_and_stops_from_what_was_drawn() {
    let area = Rect::new(0, 0, 200, 50);
    let mut player = drawn_player(Instant::now());
    let mut live = None;

    assert_eq!(
        sync(&mut live, player.wanted(StreamSound::Stream)),
        vec![PairControlMessage::VideoPlay {
            play_id: 7,
            url: URL.to_string(),
            left: 21,
            top: 6,
            cols: 158,
            rows: 40,
            start_s: 0,
        }]
    );
    assert_eq!(
        sync(&mut live, player.wanted(StreamSound::Stream)),
        Vec::new(),
        "an unchanged draw sends nothing"
    );

    player.toggle_size();
    assert_eq!(player.size(), WatchSize::Full);
    player.set_drawn(Player::layout(player.size(), area));
    assert_eq!(
        sync(&mut live, player.wanted(StreamSound::Stream)),
        vec![PairControlMessage::VideoPlace {
            play_id: 7,
            left: 0,
            top: 0,
            cols: 200,
            rows: 49,
        }]
    );

    assert_eq!(
        sync(&mut live, None),
        vec![PairControlMessage::VideoStop { play_id: 7 }]
    );
    assert_eq!(live, None);
    assert_eq!(sync(&mut live, None), Vec::new());
}

/// A new play while the CLI still holds an older one stops the old first.
#[test]
fn sync_replaces_an_older_play() {
    let rect = Rect::new(1, 1, 10, 5);
    let mut live = Some(LivePlay {
        play_id: 3,
        seat: Seat::At(rect),
    });
    assert_eq!(
        sync(
            &mut live,
            Some(WantedPlay {
                play_id: 4,
                media: WantedMedia::Url {
                    url: URL,
                    start_s: 1391,
                    rect,
                },
            })
        ),
        vec![
            PairControlMessage::VideoStop { play_id: 3 },
            PairControlMessage::VideoPlay {
                play_id: 4,
                url: URL.to_string(),
                left: 1,
                top: 1,
                cols: 10,
                rows: 5,
                start_s: 1391,
            },
        ]
    );
    assert_eq!(
        live,
        Some(LivePlay {
            play_id: 4,
            seat: Seat::At(rect)
        })
    );
}

/// The reports a play goes through, each one's status and outcome, and the
/// footer's status text for it.
#[test]
fn reports_drive_the_status_and_report_each_outcome_once() {
    let now = Instant::now();
    let mut player = drawn_player(now);
    assert_eq!(player.status_text(now), "starting…");

    let steps = [
        (
            VideoReport::Starting,
            None,
            WatchStatus::Starting,
            "starting…",
        ),
        (
            VideoReport::Playing {
                position_s: 83,
                duration_s: Some(724),
            },
            Some(WatchOutcome::Played),
            WatchStatus::Playing(at(83, Some(724))),
            "▶ 1:23 / 12:04",
        ),
        (
            VideoReport::Paused {
                position_s: 84,
                duration_s: Some(724),
            },
            None,
            WatchStatus::Paused(at(84, Some(724))),
            "⏸ 1:24 / 12:04",
        ),
        (
            VideoReport::Playing {
                position_s: 3725,
                duration_s: None,
            },
            None,
            WatchStatus::Playing(at(3725, None)),
            "▶ 1:02:05",
        ),
        (
            VideoReport::Ended,
            Some(WatchOutcome::Ended),
            WatchStatus::Ended,
            "ended",
        ),
        // Final: a late report after the end changes nothing.
        (
            VideoReport::Playing {
                position_s: 1,
                duration_s: None,
            },
            None,
            WatchStatus::Ended,
            "ended",
        ),
    ];
    for (report, outcome, status, text) in steps {
        assert_eq!(player.apply(&report, now), outcome, "{report:?}");
        assert_eq!(player.status(), status, "{report:?}");
        assert_eq!(player.status_text(now), text, "{report:?}");
    }
    assert_eq!(
        player.wanted(StreamSound::Stream),
        None,
        "an ended play wants nothing from the CLI"
    );
    assert_eq!(player.control(VideoControl::TogglePause), None);
}

#[test]
fn a_failed_play_shows_the_web_line_and_stops_relaying_keys() {
    let now = Instant::now();
    let mut player = drawn_player(now);
    assert_eq!(
        player.control(VideoControl::SeekForward),
        Some(PairControlMessage::VideoControl {
            play_id: 7,
            control: VideoControl::SeekForward,
        })
    );
    assert_eq!(player.fallback_line(), None);
    assert_eq!(
        player.apply(
            &VideoReport::Failed {
                message: "mpv exited with status 2".to_string()
            },
            now
        ),
        Some(WatchOutcome::Failed)
    );
    assert_eq!(player.status_text(now), "couldn't play");
    assert_eq!(
        player.fallback_line(),
        Some(format!("Watch on the web: {URL}"))
    );
    assert_eq!(player.control(VideoControl::SeekForward), None);
}

/// A play that is still starting is never lost on silence: the CLI says
/// nothing between its one `starting` and mpv's first position, and a
/// yt-dlp resolve can take longer than the timeout. Once a position came
/// in, ten seconds with no report loses the play, once; a report after
/// that is late (the stop already went out) and changes nothing.
#[test]
fn a_silent_cli_is_lost_after_ten_seconds_only_once_it_played() {
    let start = Instant::now();
    let mut player = drawn_player(start);
    assert_eq!(player.expire(start + Duration::from_secs(9)), None);
    assert_eq!(player.expire(start + Duration::from_secs(60)), None);
    assert_eq!(player.status_text(start), "starting…");
    assert!(
        player.wanted(StreamSound::Stream).is_some(),
        "a slow start is still wanted"
    );

    let played = start + Duration::from_secs(61);
    player.apply(
        &VideoReport::Playing {
            position_s: 1,
            duration_s: Some(10),
        },
        played,
    );
    assert_eq!(player.expire(played + Duration::from_secs(9)), None);
    assert_eq!(
        player.expire(played + WATCH_LOST_AFTER),
        Some(WatchOutcome::Lost)
    );
    assert_eq!(player.status_text(played), "lost the CLI");
    assert_eq!(
        player.fallback_line(),
        Some(format!("Watch on the web: {URL}"))
    );
    assert_eq!(player.expire(played + Duration::from_secs(60)), None);
    assert_eq!(player.wanted(StreamSound::Stream), None);

    let later = played + Duration::from_secs(61);
    assert_eq!(
        player.apply(
            &VideoReport::Paused {
                position_s: 5,
                duration_s: Some(10),
            },
            later,
        ),
        None
    );
    assert_eq!(player.status(), WatchStatus::Lost);
    assert_eq!(
        player.wanted(StreamSound::Stream),
        None,
        "a lost play never asks for a replay"
    );
}

#[test]
fn footer_names_the_size_f_goes_to() {
    let mut player = drawn_player(Instant::now());
    let keys = |player: &Player| {
        player
            .footer_hints(None)
            .into_iter()
            .map(|(key, hint)| format!("{key} {hint}"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        keys(&player),
        [
            "Space pause",
            "←/→ seek 10s",
            "⇧←/→ 60s",
            "0 restart",
            "m mute",
            "f full"
        ]
    );
    player.toggle_size();
    assert_eq!(
        keys(&player),
        [
            "Space pause",
            "←/→ seek 10s",
            "⇧←/→ 60s",
            "0 restart",
            "m mute",
            "f window"
        ]
    );
}

/// A video left at 23:14 resumes three seconds before it: the play asks
/// the CLI for that start, the footer says so while it starts and for four
/// seconds once it plays, and then reads as any play.
#[test]
fn a_resumed_play_starts_before_the_saved_position_and_says_so() {
    let opened = Instant::now();
    let mut player = drawn_resuming_player(opened, Some(at(1394, Some(2910))));
    assert_eq!(player.status_text(opened), "resuming from 23:14…");
    assert_eq!(
        player
            .wanted(StreamSound::Stream)
            .map(|wanted| wanted.media),
        Some(WantedMedia::Url {
            url: URL,
            start_s: 1391,
            rect: player.drawn().body,
        }),
        "the rewind lands on the sentence that was playing"
    );

    let played = opened + Duration::from_secs(2);
    assert_eq!(
        player.apply(
            &VideoReport::Playing {
                position_s: 1391,
                duration_s: Some(2910),
            },
            played
        ),
        Some(WatchOutcome::Played)
    );
    assert_eq!(player.status_text(played), "▶ 23:11 / 48:30 · resumed");
    assert_eq!(
        player.status_text(played + WATCH_RESUME_NOTE_FOR),
        "▶ 23:11 / 48:30"
    );

    let tiny = Player::new(video(), 2, opened, Some(at(2, Some(90))));
    assert_eq!(tiny.start_s(), 0, "a position inside the rewind is the top");
}

/// What a closing player leaves for the next watch, from every state it
/// can close in.
#[test]
fn closing_saves_partway_clears_at_the_end_and_skips_the_first_seconds() {
    let now = Instant::now();
    let playing = |position_s, duration_s| VideoReport::Playing {
        position_s,
        duration_s,
    };
    let cases: Vec<(&str, Option<WatchPosition>, Vec<VideoReport>, WatchMemory)> = vec![
        ("nothing came in", None, vec![], WatchMemory::Nothing),
        (
            "a fresh play stopped at once",
            None,
            vec![playing(9, Some(2910))],
            WatchMemory::Nothing,
        ),
        (
            "a resumed play taken back to the top and stopped",
            Some(at(1394, Some(2910))),
            vec![playing(4, Some(2910))],
            WatchMemory::Clear,
        ),
        (
            "partway through",
            None,
            vec![playing(10, Some(2910)), playing(1394, Some(2910))],
            WatchMemory::Save(at(1394, Some(2910))),
        ),
        (
            "paused partway through",
            None,
            vec![
                playing(500, Some(2910)),
                VideoReport::Paused {
                    position_s: 501,
                    duration_s: Some(2910),
                },
            ],
            WatchMemory::Save(at(501, Some(2910))),
        ),
        (
            "a live stream, no duration",
            None,
            vec![playing(700, None)],
            WatchMemory::Save(at(700, None)),
        ),
        (
            "the last half minute",
            None,
            vec![playing(2880, Some(2910))],
            WatchMemory::Clear,
        ),
        (
            "watched to the end",
            None,
            vec![playing(2900, Some(2910)), VideoReport::Ended],
            WatchMemory::Clear,
        ),
        (
            "the CLI failed mid-play",
            None,
            vec![
                playing(1394, Some(2910)),
                VideoReport::Failed {
                    message: "mpv exited".to_string(),
                },
            ],
            WatchMemory::Save(at(1394, Some(2910))),
        ),
    ];
    for (name, resume_from, reports, expected) in cases {
        let mut player = drawn_resuming_player(now, resume_from);
        for report in &reports {
            player.apply(report, now);
        }
        assert_eq!(player.memory(), expected, "{name}");
    }

    let mut lost = drawn_player(now);
    lost.apply(&playing(1394, Some(2910)), now);
    lost.expire(now + WATCH_LOST_AFTER);
    assert_eq!(
        lost.memory(),
        WatchMemory::Save(at(1394, Some(2910))),
        "a lost CLI keeps the last position"
    );
}

/// The position is saved every fifteen seconds of play, never inside the
/// first ten seconds, and opening counts as the first save.
#[test]
fn the_playing_position_is_checkpointed_every_fifteen_seconds() {
    let opened = Instant::now();
    let mut player = drawn_player(opened);
    assert_eq!(player.checkpoint(opened), None, "nothing reported yet");

    let mut saved = Vec::new();
    for second in 1..=40u64 {
        let now = opened + Duration::from_secs(second);
        player.apply(
            &VideoReport::Playing {
                position_s: second,
                duration_s: Some(2910),
            },
            now,
        );
        if let Some(position) = player.checkpoint(now) {
            saved.push((second, position));
        }
    }
    assert_eq!(
        saved,
        vec![(15, at(15, Some(2910))), (30, at(30, Some(2910))),]
    );

    let mut early = drawn_player(opened);
    let later = opened + Duration::from_secs(60);
    early.apply(
        &VideoReport::Playing {
            position_s: 5,
            duration_s: Some(2910),
        },
        later,
    );
    assert_eq!(
        early.checkpoint(later),
        None,
        "a position inside the first ten seconds is never saved"
    );
}

/// A fresh play that a checkpoint already saved has a position stored, so
/// taken back to the top and stopped it clears that position as a resumed
/// play would, and the next watch starts over rather than jumping back.
#[test]
fn a_checkpointed_play_taken_back_to_the_top_clears() {
    let opened = Instant::now();
    let later = opened + WATCH_SAVE_EVERY;
    let mut player = drawn_player(opened);
    player.apply(
        &VideoReport::Playing {
            position_s: 40,
            duration_s: Some(2910),
        },
        later,
    );
    assert_eq!(player.checkpoint(later), Some(at(40, Some(2910))));

    player.apply(
        &VideoReport::Playing {
            position_s: 2,
            duration_s: Some(2910),
        },
        later,
    );
    assert_eq!(player.memory(), WatchMemory::Clear);
}

/// Once the play is over, what it leaves is the close's to decide: a final
/// report past the save interval checkpoints nothing, so no near-end
/// position is written for the close to clear.
#[test]
fn a_finished_play_is_never_checkpointed() {
    let opened = Instant::now();
    let later = opened + WATCH_SAVE_EVERY;
    let near_the_end = VideoReport::Playing {
        position_s: 2900,
        duration_s: Some(2910),
    };
    let finals = [
        ("ended", VideoReport::Ended),
        (
            "failed",
            VideoReport::Failed {
                message: "mpv exited".to_string(),
            },
        ),
    ];
    for (name, report) in finals {
        let mut player = drawn_player(opened);
        player.apply(&near_the_end, opened);
        player.apply(&report, later);
        assert_eq!(player.checkpoint(later), None, "{name}");
    }

    let mut lost = drawn_player(opened);
    lost.apply(&near_the_end, opened);
    lost.expire(opened + WATCH_LOST_AFTER);
    assert_eq!(lost.checkpoint(later), None, "lost");
}

/// A chat link has no row to keep its position on: the session's `State`
/// keeps where a closed play left it, the next open resumes there under a
/// fresh play id, and a play watched to the end forgets it.
#[test]
fn a_chat_link_resumes_within_the_session() {
    let now = Instant::now();
    let link = WatchRequest {
        source: WatchSource::ChatLink,
        ..video()
    };
    let mut state = State::default();

    let first = state.open_player(link.clone(), state.link_position(URL), now);
    let player = state.player_mut().expect("player");
    player.set_drawn(Player::layout(player.size(), Rect::new(0, 0, 200, 50)));
    player.apply(
        &VideoReport::Playing {
            position_s: 600,
            duration_s: Some(2910),
        },
        now,
    );
    match state.cli_messages().as_slice() {
        [
            PairControlMessage::VideoPlay {
                play_id,
                start_s: 0,
                ..
            },
        ] => assert_eq!(*play_id, first),
        other => panic!("expected one fresh video_play, got {other:?}"),
    }

    let closed = state.close().expect("a player closed");
    assert_eq!(
        closed,
        ClosedPlayer {
            source: WatchSource::ChatLink,
            url: URL.to_string(),
            memory: WatchMemory::Save(at(600, Some(2910))),
        }
    );
    assert_eq!(
        state.cli_messages(),
        vec![PairControlMessage::VideoStop { play_id: first }]
    );
    state.remember_link(closed.url, closed.memory);
    assert_eq!(state.link_position(URL), Some(at(600, Some(2910))));

    let second = state.open_player(link, state.link_position(URL), now);
    assert_ne!(second, first, "a fresh play id");
    let player = state.player_mut().expect("player");
    assert_eq!(player.start_s(), 597, "three seconds before where it was");
    player.apply(&VideoReport::Ended, now);
    let closed = state.close().expect("a player closed");
    state.remember_link(closed.url, closed.memory);
    assert_eq!(state.link_position(URL), None, "watched to the end");
}

fn cli(capabilities: &[&str], blockers: &[VideoBlocker]) -> ClientAudioState {
    ClientAudioState {
        client_kind: ClientKind::Cli,
        ssh_mode: ClientSshMode::Native,
        platform: ClientPlatform::Linux,
        capabilities: capabilities
            .iter()
            .map(|name| {
                crate::app::audio::client_state::Capability::parse(name)
                    .expect("a capability this server knows")
            })
            .collect(),
        video_blockers: blockers.to_vec(),
        muted: false,
        volume_percent: 30,
    }
}

fn inputs(cli: Option<ClientAudioState>) -> SetupInputs {
    SetupInputs {
        cli,
        protocol: Some(TerminalImageProtocol::Kitty),
        multiplexer_term: false,
        windows_terminal: false,
        images_off: false,
    }
}

fn rows(setup: &SetupBox) -> Vec<(Requirement, Mark)> {
    setup
        .rows()
        .iter()
        .map(|row| (row.requirement, row.mark))
        .collect()
}

/// Plain SSH, the common case: the CLI is the first miss, the tools
/// cannot be known, and the line is the real installer.
#[test]
fn setup_without_a_paired_cli_points_at_the_installer() {
    let setup = SetupBox::decide(URL, &inputs(None));
    assert_eq!(
        rows(&setup),
        vec![
            (Requirement::Cli, Mark::Fails),
            (Requirement::KittyTerminal, Mark::Holds),
            (Requirement::NoMultiplexer, Mark::Holds),
            (Requirement::Mpv, Mark::Unknown),
            (Requirement::YtDlp, Mark::Unknown),
        ]
    );
    assert_eq!(setup.install(), Some(InstallHint::CliInstaller));

    let windows = SetupBox::decide(
        URL,
        &SetupInputs {
            windows_terminal: true,
            protocol: Some(TerminalImageProtocol::Sixel),
            ..inputs(None)
        },
    );
    assert_eq!(windows.install(), Some(InstallHint::CliInstallerWindows));
    assert_eq!(
        windows.rows()[1].mark,
        Mark::Unknown,
        "without a CLI the server's detection only confirms, never rules out"
    );
}

/// Once a CLI reports, its word on the terminal is the one that counts:
/// WezTerm reads as iTerm2 to the server's image detection and still
/// plays, and a CLI in a terminal it cannot draw in fails the row under a
/// server that saw Kitty. A CLI not running natively fails its own row.
#[test]
fn a_reporting_cli_decides_the_terminal_row() {
    let wezterm = SetupBox::decide(
        URL,
        &SetupInputs {
            protocol: Some(TerminalImageProtocol::Iterm2),
            ..inputs(Some(cli(&["voice"], &[VideoBlocker::NoYtDlp])))
        },
    );
    assert_eq!(rows(&wezterm)[1], (Requirement::KittyTerminal, Mark::Holds));

    let not_kitty = SetupBox::decide(
        URL,
        &inputs(Some(cli(&["voice"], &[VideoBlocker::NotKitty]))),
    );
    assert_eq!(
        rows(&not_kitty)[1],
        (Requirement::KittyTerminal, Mark::Fails)
    );

    let openssh = SetupBox::decide(
        URL,
        &inputs(Some(ClientAudioState {
            ssh_mode: ClientSshMode::OpenSsh,
            ..cli(&["voice"], &[VideoBlocker::NotNative])
        })),
    );
    assert_eq!(rows(&openssh)[0], (Requirement::CliNative, Mark::Fails));
    assert_eq!(openssh.install(), None);
}

#[test]
fn setup_in_tmux_with_everything_installed_fails_only_the_multiplexer() {
    let setup = SetupBox::decide(
        URL,
        &SetupInputs {
            multiplexer_term: true,
            protocol: None,
            ..inputs(Some(cli(&["voice"], &[VideoBlocker::Multiplexer])))
        },
    );
    assert_eq!(
        rows(&setup),
        vec![
            (Requirement::Cli, Mark::Holds),
            // tmux hides the terminal from the server, and the CLI's word
            // on it is the one that counts.
            (Requirement::KittyTerminal, Mark::Holds),
            (Requirement::NoMultiplexer, Mark::Fails),
            (Requirement::Mpv, Mark::Holds),
            (Requirement::YtDlp, Mark::Holds),
        ]
    );
    assert_eq!(setup.install(), None);
}

#[test]
fn setup_on_kitty_missing_ytdlp_fails_one_row() {
    let setup = SetupBox::decide(
        URL,
        &inputs(Some(cli(&["voice"], &[VideoBlocker::NoYtDlp]))),
    );
    assert_eq!(
        rows(&setup),
        vec![
            (Requirement::Cli, Mark::Holds),
            (Requirement::KittyTerminal, Mark::Holds),
            (Requirement::NoMultiplexer, Mark::Holds),
            (Requirement::Mpv, Mark::Holds),
            (Requirement::YtDlp, Mark::Fails),
        ]
    );
    assert_eq!(setup.install(), Some(InstallHint::LinuxPackages));

    let mac = SetupBox::decide(
        URL,
        &inputs(Some(ClientAudioState {
            platform: ClientPlatform::Macos,
            ..cli(&[], &[VideoBlocker::MpvTooOld])
        })),
    );
    assert_eq!(rows(&mac)[3], (Requirement::MpvTooOld, Mark::Fails));
    assert_eq!(mac.install(), Some(InstallHint::Brew));
}

/// Everything holds but the Tweaks row is Off: the one case the box can be
/// green otherwise, so that row leads.
#[test]
fn setup_with_images_off_leads_with_the_tweak() {
    let setup = SetupBox::decide(
        URL,
        &SetupInputs {
            images_off: true,
            ..inputs(Some(cli(&["voice", "video"], &[])))
        },
    );
    assert_eq!(
        rows(&setup),
        vec![
            (Requirement::ImagesOn, Mark::Fails),
            (Requirement::Cli, Mark::Holds),
            (Requirement::KittyTerminal, Mark::Holds),
            (Requirement::NoMultiplexer, Mark::Holds),
            (Requirement::Mpv, Mark::Holds),
            (Requirement::YtDlp, Mark::Holds),
        ]
    );
    assert_eq!(setup.install(), None);
}

/// A CLI from before `video` reports neither the capability nor blockers:
/// it needs updating, and its tools cannot be known.
#[test]
fn setup_with_a_cli_that_predates_video_asks_for_an_update() {
    let setup = SetupBox::decide(URL, &inputs(Some(cli(&["voice"], &[]))));
    assert_eq!(
        rows(&setup),
        vec![
            (Requirement::CliUpdate, Mark::Fails),
            (Requirement::KittyTerminal, Mark::Holds),
            (Requirement::NoMultiplexer, Mark::Holds),
            (Requirement::Mpv, Mark::Unknown),
            (Requirement::YtDlp, Mark::Unknown),
        ]
    );
    assert_eq!(setup.install(), Some(InstallHint::CliInstaller));
}

#[test]
fn setup_box_renders_its_rows_and_lines() {
    let setup = SetupBox::decide(URL, &inputs(Some(cli(&["voice"], &[VideoBlocker::NoMpv]))));
    let text: Vec<String> = super::super::ui::setup_lines(&setup)
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect();
    assert_eq!(
        text,
        vec![
            "Videos play right here when your setup has:".to_string(),
            String::new(),
            "✓ the late CLI               run late.sh through `late`, not plain ssh".to_string(),
            "✓ a Kitty-graphics terminal  kitty, Ghostty, WezTerm, Konsole, Rio".to_string(),
            "✓ no tmux or screen          the video is drawn straight to the terminal".to_string(),
            "✗ mpv 0.36 or newer          plays the video".to_string(),
            "✓ yt-dlp                     fetches it for mpv".to_string(),
            String::new(),
            "Install mpv and yt-dlp with your package manager (apt, dnf, pacman, nix)".to_string(),
            format!("Watch on the web: {URL}"),
            String::new(),
            "c copy link  Esc".to_string(),
        ]
    );
}

const WATCH_PAGE: &str = "https://late.sh/live/abc_-1";
const STREAM_ROOM: Uuid = Uuid::from_u128(0x0192_0000_0000_7000_8000_0000_0000_0001);

fn ticket() -> LiveTicket {
    LiveTicket {
        room_id: STREAM_ROOM,
        stream_id: "abc_-1".to_string(),
        watcher_id: "cli-0192".to_string(),
        livekit_url: "wss://rtc.late.sh".to_string(),
        token: "secret-jwt".to_string(),
        voices: false,
    }
}

fn stream_request() -> WatchRequest {
    WatchRequest {
        source: WatchSource::LiveStream(ticket()),
        url: WATCH_PAGE.to_string(),
        title: "late night rust".to_string(),
        author: "mat".to_string(),
        shared_at: Utc::now(),
    }
}

/// Where the room's pane seats the stream in these tests.
const STREAM_SEAT: Rect = Rect::new(31, 4, 120, 33);
/// A room the stream does not belong to.
const OTHER_ROOM: Uuid = Uuid::from_u128(2);

/// `room_id`'s pane seats the stream this frame, its picture at `body`.
fn seat(state: &State, room_id: Uuid, body: Rect) {
    state
        .inline_slot()
        .expect("a stream opens inline")
        .in_room(room_id)
        .expect("the pane seats a playing stream")
        .drawn_at(body);
}

/// The picture F4 has for the stream in `room_id`'s pane.
fn picture_in(state: &State, room_id: Uuid) -> StreamPicture {
    state
        .inline_slot()
        .expect("inline")
        .in_room(room_id)
        .expect("seated")
        .picture()
}

/// A session watching a stream (play 1), drawn once by its room's pane.
fn watching_stream(now: Instant) -> State {
    let mut state = State::default();
    state.open_player(stream_request(), None, now);
    state.begin_frame();
    seat(&state, STREAM_ROOM, STREAM_SEAT);
    state
}

/// A live stream opens in its room's pane, not over the page: nothing
/// takes the keys, and the pane says where the picture goes. `f` takes it
/// full screen, a modal like any video, and Esc brings it back instead of
/// closing it.
#[test]
fn a_live_stream_sits_in_its_room_until_taken_full_screen() {
    let mut state = State::default();
    state.open_player(stream_request(), None, Instant::now());
    assert!(state.is_open());
    assert!(state.modal().is_none(), "inline is not a modal");
    assert_eq!(state.stream_room(), Some(STREAM_ROOM));

    state.begin_frame();
    assert!(!state.on_screen(), "no pane drew it: only heard");
    let slot = state.inline_slot().expect("a stream opens inline");
    let own = slot.in_room(STREAM_ROOM).expect("its room seats it");
    assert_eq!(own.place(), StreamPlace::OwnRoom);
    assert_eq!(own.streamer(), "mat");
    assert_eq!(own.caption(), Some("connecting…".to_string()));
    own.drawn_at(STREAM_SEAT);
    assert_eq!(slot.body(), STREAM_SEAT);
    assert!(state.on_screen());

    state.player_mut().expect("player").toggle_size();
    assert!(state.modal().is_some(), "full screen takes the keys");
    assert!(state.inline_slot().is_none());
    assert!(state.on_screen());

    assert!(state.player_mut().expect("player").back_inline());
    assert!(state.modal().is_none());
    assert!(
        !state.player_mut().expect("player").back_inline(),
        "already in the room: Esc is not ours"
    );
}

/// A stream no pane seats (another page, a modal over the chat) is not
/// stopped: its picture is hidden and it plays on, and a pane seating it
/// again is a move like any other. One that opens with nowhere to draw
/// starts heard and unseen: the CLI has no such start, so the play goes
/// out for the terminal's corner with the hide right behind it. Once it
/// has stopped playing, unseen, nothing is left to keep.
#[test]
fn a_stream_no_pane_seats_hides_its_picture_and_plays_on() {
    let now = Instant::now();
    let mut state = State::default();
    state.open_player(stream_request(), None, now);
    state.begin_frame();
    assert_eq!(
        state.cli_messages(),
        vec![
            PairControlMessage::VideoPlayStream {
                play_id: 1,
                livekit_url: "wss://rtc.late.sh".to_string(),
                token: "secret-jwt".to_string(),
                voices: false,
                sound: StreamSound::Stream,
                left: 0,
                top: 0,
                cols: 32,
                rows: 9,
            },
            PairControlMessage::VideoHide { play_id: 1 },
        ],
        "nowhere to draw it: heard, not seen"
    );
    assert_eq!(state.playing_stream_room(), Some(STREAM_ROOM));

    state.begin_frame();
    seat(&state, STREAM_ROOM, STREAM_SEAT);
    assert_eq!(
        state.cli_messages(),
        vec![PairControlMessage::VideoPlace {
            play_id: 1,
            left: 31,
            top: 4,
            cols: 120,
            rows: 33,
        }]
    );

    // A frame that draws no chat pane.
    state.begin_frame();
    assert_eq!(
        state.cli_messages(),
        vec![PairControlMessage::VideoHide { play_id: 1 }]
    );
    assert!(!state.unseen_dead_stream(), "it is playing");
    state.begin_frame();
    assert_eq!(state.cli_messages(), Vec::new(), "hidden once");
    assert_eq!(state.playing_stream_room(), Some(STREAM_ROOM));

    // Seated again, in a pane that moved.
    state.begin_frame();
    seat(&state, STREAM_ROOM, Rect::new(31, 6, 100, 28));
    assert_eq!(
        state.cli_messages(),
        vec![PairControlMessage::VideoPlace {
            play_id: 1,
            left: 31,
            top: 6,
            cols: 100,
            rows: 28,
        }]
    );

    state.player_mut().expect("player").apply(
        &VideoReport::Failed {
            message: "stream viewer failed".to_string(),
        },
        now,
    );
    assert_eq!(state.playing_stream_room(), None);
    assert!(!state.unseen_dead_stream(), "on screen, saying why");
    state.begin_frame();
    assert!(state.unseen_dead_stream());
    // Seated with no rectangle (its picture off): nobody can read why.
    seat(&state, STREAM_ROOM, Rect::default());
    assert!(state.unseen_dead_stream());
}

/// The stream follows the user: any room's pane seats it while it plays,
/// its own room as `OwnRoom` and every other as `Elsewhere`. Once it is
/// over only its own room does, so it is closed when that room leaves the
/// screen instead of trailing its last line through every room.
#[test]
fn a_playing_stream_is_seated_in_any_room_and_a_dead_one_only_in_its_own() {
    let now = Instant::now();
    let mut state = watching_stream(now);
    let place = |state: &State, room_id: Uuid| {
        state
            .inline_slot()
            .expect("inline")
            .in_room(room_id)
            .map(|seat| seat.place())
    };
    assert_eq!(place(&state, STREAM_ROOM), Some(StreamPlace::OwnRoom));
    assert_eq!(place(&state, OTHER_ROOM), Some(StreamPlace::Elsewhere));

    state.begin_frame();
    seat(&state, OTHER_ROOM, STREAM_SEAT);
    assert!(state.on_screen(), "seen in the other room");

    state.player_mut().expect("player").apply(
        &VideoReport::Failed {
            message: "stream viewer failed".to_string(),
        },
        now,
    );
    assert_eq!(place(&state, STREAM_ROOM), Some(StreamPlace::OwnRoom));
    assert_eq!(place(&state, OTHER_ROOM), None);
}

/// F4 walks a stream's picture small, mid, full, off and round again,
/// from whichever pane seats it. The picture starts small and is one
/// choice for the session: every room's pane shows the same step, and the
/// next stream opens the same way. Where no pane seats one (nothing
/// playing, no chat on screen, full screen) the key is not ours. A picture
/// that is off is hidden on the CLI and takes the screen from nobody.
#[test]
fn f4_walks_the_one_picture_every_pane_shows() {
    let now = Instant::now();
    let mut state = State::default();
    assert_eq!(state.cycle_picture(), None, "nothing is playing");

    state.open_player(stream_request(), None, now);
    state.begin_frame();
    assert_eq!(state.cycle_picture(), None, "no pane seats it");

    seat(&state, STREAM_ROOM, STREAM_SEAT);
    state.cli_messages();
    let mut walked = vec![picture_in(&state, STREAM_ROOM)];
    for _ in 0..4 {
        assert!(state.cycle_picture().is_some());
        walked.push(picture_in(&state, STREAM_ROOM));
    }
    assert_eq!(
        walked,
        vec![
            StreamPicture::Small,
            StreamPicture::Mid,
            StreamPicture::Full,
            StreamPicture::Off,
            StreamPicture::Small,
        ]
    );

    // Off: the pane seats it with no picture, and the CLI hides it.
    for _ in 0..3 {
        state.cycle_picture();
    }
    assert_eq!(picture_in(&state, STREAM_ROOM), StreamPicture::Off);
    assert_eq!(
        picture_in(&state, OTHER_ROOM),
        StreamPicture::Off,
        "off here is off everywhere"
    );
    state.begin_frame();
    seat(&state, STREAM_ROOM, Rect::default());
    assert_eq!(
        state.cli_messages(),
        vec![PairControlMessage::VideoHide { play_id: 1 }]
    );
    assert!(!state.on_screen(), "nothing to look at");

    // Pressed in another room, it is the same picture that steps.
    state.begin_frame();
    seat(&state, OTHER_ROOM, STREAM_SEAT);
    assert_eq!(
        state.cycle_picture(),
        Some((StreamPlace::Elsewhere, StreamPicture::Small))
    );
    assert_eq!(picture_in(&state, OTHER_ROOM), StreamPicture::Small);
    assert_eq!(picture_in(&state, STREAM_ROOM), StreamPicture::Small);

    // Full screen is no pane: the key waits for one.
    state.player_mut().expect("player").toggle_size();
    assert_eq!(state.cycle_picture(), None);
    state.player_mut().expect("player").toggle_size();

    state.begin_frame();
    seat(&state, OTHER_ROOM, STREAM_SEAT);
    state.cycle_picture();
    state.open_player(stream_request(), None, now);
    assert_eq!(
        picture_in(&state, STREAM_ROOM),
        StreamPicture::Mid,
        "the session's choice outlives the play"
    );
}

/// A stream with its picture off and the house music for sound reaches
/// the user neither way: it is unreached, which is what stops it, in any
/// room and on any page, since both choices are the session's. While they
/// stand, no stream room plays by itself.
#[test]
fn a_stream_neither_seen_nor_heard_is_unreached_wherever_the_user_is() {
    let now = Instant::now();
    let mut state = watching_stream(now);
    state.cli_messages();
    assert!(!state.unreached_stream());

    // Mid, full, off: heard and not seen.
    for _ in 0..3 {
        state.cycle_picture();
    }
    assert_eq!(picture_in(&state, STREAM_ROOM), StreamPicture::Off);
    assert!(!state.unreached_stream(), "its sound still plays");
    state.toggle_sound();
    assert_eq!(state.sound(), StreamSound::Music);
    assert!(state.unreached_stream());

    state.begin_frame();
    assert!(state.unreached_stream(), "on a page with no chat pane");
    seat(&state, OTHER_ROOM, STREAM_SEAT);
    assert!(state.unreached_stream(), "in another room");

    // Nothing of it would reach the user: it does not start by itself
    // either, and with nothing open there is nothing to stop.
    state.close();
    assert!(!state.unreached_stream());
    assert_eq!(state.may_auto_start(Some(STREAM_ROOM)), None);
}

/// Asking for a stream again brings back what was asked for, so the play
/// it starts reaches the user: a bare `/watch` and F4 a picture that was
/// off, F5 the stream's own sound. Each turns the session's switch back
/// on.
#[test]
fn a_stream_asked_for_again_is_not_left_unseen_and_unheard() {
    let now = Instant::now();
    // Stopped by the two keys: the picture off, the house music on.
    let stopped = || {
        let mut state = watching_stream(now);
        for _ in 0..3 {
            state.cycle_picture();
        }
        state.toggle_sound();
        assert!(state.unreached_stream());
        state.close();
        state.set_streams(StreamSwitch::Off);
        state
    };

    for ask in [StreamAsk::Command, StreamAsk::Picture] {
        let mut state = stopped();
        state.asked(ask);
        assert_eq!(
            state.may_auto_start(Some(STREAM_ROOM)),
            Some(STREAM_ROOM),
            "{ask:?}"
        );
        state.open_player(stream_request(), None, now);
        assert_eq!(
            picture_in(&state, STREAM_ROOM),
            StreamPicture::Small,
            "{ask:?}: off comes back small"
        );
        assert_eq!(state.sound(), StreamSound::Music, "{ask:?}");
        state.asked(ask);
        assert_eq!(
            picture_in(&state, STREAM_ROOM),
            StreamPicture::Small,
            "{ask:?}: a picture that is on stays as it is"
        );
    }

    let mut state = stopped();
    state.asked(StreamAsk::Sound);
    assert_eq!(state.sound(), StreamSound::Stream);
    assert_eq!(state.may_auto_start(Some(STREAM_ROOM)), Some(STREAM_ROOM));
    state.open_player(stream_request(), None, now);
    assert_eq!(picture_in(&state, STREAM_ROOM), StreamPicture::Off);
}

/// A viewer who joins the stream's voice channel mid-play already hears
/// the room there, so the CLI is told to drop the voices, and told again
/// when they leave. Nothing goes out for the flag it already has, and a
/// play the CLI was never sent carries the new flag in its own message.
#[test]
fn a_playing_stream_follows_the_viewer_into_and_out_of_voice() {
    let now = Instant::now();
    let mut state = watching_stream(now);
    state.cli_messages();
    let player = state.player_mut().expect("player");

    assert_eq!(player.set_voices(false), None, "the flag it started with");
    assert_eq!(
        player.set_voices(true),
        Some(PairControlMessage::VideoVoices {
            play_id: 1,
            voices: true,
        })
    );
    assert_eq!(player.set_voices(true), None);
    assert_eq!(
        player.set_voices(false),
        Some(PairControlMessage::VideoVoices {
            play_id: 1,
            voices: false,
        })
    );

    let mut unsent = State::default();
    unsent.open_player(stream_request(), None, now);
    unsent.player_mut().expect("player").set_voices(true);
    unsent.begin_frame();
    seat(&unsent, STREAM_ROOM, STREAM_SEAT);
    assert!(matches!(
        unsent.cli_messages().as_slice(),
        [PairControlMessage::VideoPlayStream {
            play_id: 1,
            voices: true,
            ..
        }]
    ));
}

/// F5 switches a stream between its own audio and the house music. A play
/// the CLI has gets the switch at once; one it was never sent gets no
/// message and carries the choice in its own play. The choice is the
/// session's: the next stream plays the same way. A video has no sound to
/// switch, and F5 over one changes nothing for the stream after it.
#[test]
fn f5_switches_a_streams_sound_for_the_session() {
    let now = Instant::now();
    let mut unsent = State::default();
    unsent.open_player(stream_request(), None, now);
    assert_eq!(unsent.toggle_sound(), None, "the CLI has no play yet");
    unsent.begin_frame();
    seat(&unsent, STREAM_ROOM, STREAM_SEAT);
    assert!(matches!(
        unsent.cli_messages().as_slice(),
        [PairControlMessage::VideoPlayStream {
            play_id: 1,
            sound: StreamSound::Music,
            ..
        }]
    ));

    let mut state = watching_stream(now);
    state.cli_messages();
    assert_eq!(
        state.toggle_sound(),
        Some(PairControlMessage::VideoSound {
            play_id: 1,
            sound: StreamSound::Music,
        })
    );
    assert_eq!(state.sound(), StreamSound::Music);

    state.open_player(stream_request(), None, now);
    state.begin_frame();
    seat(&state, STREAM_ROOM, STREAM_SEAT);
    assert!(matches!(
        state.cli_messages().as_slice(),
        [
            PairControlMessage::VideoStop { play_id: 1 },
            PairControlMessage::VideoPlayStream {
                play_id: 2,
                sound: StreamSound::Music,
                ..
            }
        ]
    ));
    assert_eq!(
        state.toggle_sound(),
        Some(PairControlMessage::VideoSound {
            play_id: 2,
            sound: StreamSound::Stream,
        })
    );

    let mut video_state = State::default();
    video_state.open_player(video(), None, now);
    assert_eq!(
        video_state.toggle_sound(),
        None,
        "a video has no stream sound"
    );
    assert_eq!(
        video_state.sound(),
        StreamSound::Stream,
        "and the next stream's is left alone"
    );
}

/// The session's stream switch is on until a stream is stopped. A room whose
/// stream would not start by itself is left alone while it stays on
/// screen, and asked again the next time it is entered.
#[test]
fn a_stream_room_starts_by_itself_while_the_switch_is_on() {
    let other_room = OTHER_ROOM;
    let mut state = State::default();
    assert_eq!(state.may_auto_start(Some(STREAM_ROOM)), Some(STREAM_ROOM));
    assert_eq!(state.may_auto_start(None), None, "no stream room on screen");

    state.decline_auto(STREAM_ROOM);
    assert_eq!(state.may_auto_start(Some(STREAM_ROOM)), None);
    assert_eq!(state.may_auto_start(Some(other_room)), Some(other_room));
    assert_eq!(
        state.may_auto_start(Some(STREAM_ROOM)),
        Some(STREAM_ROOM),
        "entered again"
    );

    state.set_streams(StreamSwitch::Off);
    assert_eq!(state.may_auto_start(Some(STREAM_ROOM)), None);
    state.set_streams(StreamSwitch::On);
    assert_eq!(state.may_auto_start(Some(STREAM_ROOM)), Some(STREAM_ROOM));
}

/// A live stream's play carries its ticket to the CLI, not a URL: the CLI
/// joins the room itself. Moving and stopping it are a video's messages.
#[test]
fn a_live_stream_plays_from_its_ticket() {
    let mut state = watching_stream(Instant::now());
    assert_eq!(
        state.cli_messages(),
        vec![PairControlMessage::VideoPlayStream {
            play_id: 1,
            livekit_url: "wss://rtc.late.sh".to_string(),
            token: "secret-jwt".to_string(),
            voices: false,
            sound: StreamSound::Stream,
            left: 31,
            top: 4,
            cols: 120,
            rows: 33,
        }]
    );
    state.close();
    assert_eq!(
        state.cli_messages(),
        vec![PairControlMessage::VideoStop { play_id: 1 }]
    );
}

/// Live means no pause, no seek and nothing to resume: only mute reaches
/// the CLI, the footer offers only what works, the status never shows the
/// CLI's frame-counted position, and closing leaves nothing behind.
#[test]
fn a_live_stream_has_no_pause_seek_or_position() {
    let opened = Instant::now();
    let mut state = watching_stream(opened);
    let player = state.player_mut().expect("player");
    assert_eq!(player.status_text(opened), "connecting…");
    assert_eq!(
        player.footer_hints(None),
        vec![("m", "mute"), ("f", "back to chat")]
    );
    assert_eq!(
        player.footer_hints(Some(StreamSound::Stream)),
        vec![
            ("m", "mute"),
            ("f", "back to chat"),
            ("F5", "sound: stream")
        ]
    );
    assert_eq!(
        player.footer_hints(Some(StreamSound::Music)),
        vec![("m", "mute"), ("f", "back to chat"), ("F5", "sound: music")]
    );

    assert_eq!(
        player.apply(
            &VideoReport::Playing {
                position_s: 75,
                duration_s: None
            },
            opened
        ),
        Some(WatchOutcome::Played)
    );
    assert_eq!(player.status_text(opened), "● live");

    assert_eq!(
        player.control(VideoControl::ToggleMute),
        Some(PairControlMessage::VideoControl {
            play_id: 1,
            control: VideoControl::ToggleMute
        })
    );
    for control in [
        VideoControl::TogglePause,
        VideoControl::SeekBack,
        VideoControl::SeekForward,
        VideoControl::SeekBackFar,
        VideoControl::SeekForwardFar,
        VideoControl::Restart,
    ] {
        assert_eq!(player.control(control), None, "{control:?}");
    }
    assert_eq!(player.memory(), WatchMemory::Nothing);
}

/// The stream leaving the registry ends the play at once: the status and
/// the body say so, the CLI is told to stop, and a late report changes
/// nothing.
#[test]
fn a_stream_that_ends_settles_its_player() {
    let now = Instant::now();
    let mut state = watching_stream(now);
    let player = state.player_mut().expect("player");
    assert_eq!(player.end(), Some(WatchOutcome::Ended));
    assert_eq!(player.status_text(now), "stream ended");
    assert_eq!(
        player.fallback_line(),
        Some("The stream ended.".to_string())
    );
    assert_eq!(player.wanted(StreamSound::Stream), None);
    assert_eq!(player.end(), None, "ending twice counts once");
    assert_eq!(
        player.apply(
            &VideoReport::Playing {
                position_s: 3,
                duration_s: None
            },
            now
        ),
        None
    );
}

/// A stream the CLI could not play points at its watch page.
#[test]
fn a_failed_stream_offers_its_watch_page() {
    let now = Instant::now();
    let mut state = watching_stream(now);
    let player = state.player_mut().expect("player");
    player.apply(
        &VideoReport::Failed {
            message: "stream viewer failed".to_string(),
        },
        now,
    );
    assert_eq!(player.status_text(now), "couldn't play");
    assert_eq!(
        player.fallback_line(),
        Some(format!("Watch on the web: {WATCH_PAGE}"))
    );
    // Inline, the same line sits where the picture would be.
    assert_eq!(
        state
            .inline_slot()
            .expect("inline")
            .in_room(STREAM_ROOM)
            .expect("its room")
            .caption(),
        Some(format!("Watch on the web: {WATCH_PAGE}"))
    );
}

/// The ticket's token is a credential, and every watch log line prints its
/// source.
#[test]
fn a_live_source_never_prints_its_token() {
    let shown = format!("{:?}", WatchSource::LiveStream(ticket()));
    assert!(shown.contains("abc_-1"));
    assert!(!shown.contains("secret-jwt"));
}
