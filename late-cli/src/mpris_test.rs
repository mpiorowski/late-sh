use super::*;

#[test]
fn desktop_media_selects_metadata_for_each_source() {
    let mut media = DesktopMedia::for_test();
    media.youtube_current = Some(YoutubeTrack {
        id: "item-1".to_string(),
        video_id: "video-1".to_string(),
        title: Some("A track".to_string()),
        channel: Some("A channel".to_string()),
        duration_ms: Some(123_000),
        started_at_ms: Some(10_000),
        is_stream: false,
    });
    media.source = Some(MediaSource::Youtube);

    let youtube = media.current_track().unwrap();
    assert_eq!(youtube.title, "A track");
    assert_eq!(youtube.artist.as_deref(), Some("A channel"));
    assert_eq!(youtube.duration_ms, Some(123_000));
    assert_eq!(
        youtube.art_url.as_deref(),
        Some("https://i.ytimg.com/vi/video-1/hqdefault.jpg")
    );

    media.source = Some(MediaSource::Icecast);
    media.station = Some("classical".to_string());
    media.icecast_tracks.insert(
        "classical".to_string(),
        IcecastTrack {
            title: "Nocturne".to_string(),
            artist: Some("A pianist".to_string()),
            duration_seconds: Some(180),
        },
    );
    let icecast = media.current_track().unwrap();
    assert_eq!(icecast.title, "Nocturne");
    assert_eq!(icecast.artist.as_deref(), Some("A pianist"));
    assert_eq!(icecast.duration_ms, Some(180_000));

    media.source = Some(MediaSource::Radio);
    media.station = Some("chillsynth".to_string());
    media.radio_tracks.insert(
        "chillsynth".to_string(),
        RadioTrack {
            artist: "Synth Artist".to_string(),
            title: "Night Drive".to_string(),
        },
    );
    let radio = media.current_track().unwrap();
    assert_eq!(radio.title, "Night Drive");
    assert_eq!(radio.artist.as_deref(), Some("Synth Artist"));
    assert_eq!(radio.duration_ms, None);
}

/// The house mounts are radio stations: the track comes from the radio map
/// the server fills for them, the length from the mount map.
#[test]
fn a_house_station_under_radio_shows_its_track_and_length() {
    let mut media = DesktopMedia::for_test();
    media.source = Some(MediaSource::Radio);
    media.station = Some("classical".to_string());

    // Before any metadata: the station key, and nobody else's name on it.
    let bare = media.current_track().unwrap();
    assert_eq!(bare.title, "classical");
    assert_eq!(bare.artist, None);

    media.radio_tracks.insert(
        "classical".to_string(),
        RadioTrack {
            artist: "A pianist".to_string(),
            title: "Nocturne".to_string(),
        },
    );
    media.icecast_tracks.insert(
        "classical".to_string(),
        IcecastTrack {
            title: "Nocturne".to_string(),
            artist: Some("A pianist".to_string()),
            duration_seconds: Some(180),
        },
    );
    let house = media.current_track().unwrap();
    assert_eq!(house.title, "Nocturne");
    assert_eq!(house.artist.as_deref(), Some("A pianist"));
    assert_eq!(house.duration_ms, Some(180_000));
}

#[cfg(target_os = "linux")]
#[test]
fn metadata_includes_track_details() {
    use mpris_server::Time;

    let metadata = platform::metadata_for_track(&TrackMetadata {
        identity: "youtube:item-1".to_string(),
        title: "A track".to_string(),
        artist: Some("A channel".to_string()),
        album: Some("late.sh · YouTube".to_string()),
        duration_ms: Some(123_000),
        started_at_ms: None,
        art_url: Some("https://example.com/cover.jpg".to_string()),
        url: Some("https://example.com/watch".to_string()),
    });

    assert_eq!(metadata.title(), Some("A track"));
    assert_eq!(metadata.artist(), Some(vec!["A channel".to_string()]));
    assert_eq!(metadata.album(), Some("late.sh · YouTube"));
    assert_eq!(metadata.length(), Some(Time::from_millis(123_000)));
    assert_eq!(
        metadata.art_url().as_deref(),
        Some("https://example.com/cover.jpg")
    );
    assert_eq!(metadata.url().as_deref(), Some("https://example.com/watch"));
    assert!(metadata.trackid().is_some());
}

/// The pair WebSocket loop must never await the session bus, so every
/// projection entry point is synchronous. This is a compile-time check of
/// that contract: it would stop building if any of them went back to `async`.
#[test]
fn projection_entry_points_stay_synchronous() {
    let mut media = DesktopMedia::for_test();
    media.select_source(MediaSource::Radio, Some("chillsynth".to_string()), None);
    media.update_youtube(None);
    media.update_icecast(HashMap::new());
    media.update_radio(HashMap::new());
    media.republish_audio_state();
}

/// Every transport command resolves to the absolute mute state sent to the
/// server, read against the current flag: pause and stop mean muted, play
/// means unmuted, and PlayPause, which is what media keys send, has to read
/// the flag rather than assume a direction.
#[cfg(target_os = "linux")]
#[test]
fn transport_commands_resolve_to_absolute_mute_targets() {
    assert!(TransportCommand::Pause.mutes(false), "pause mutes");
    assert!(TransportCommand::Pause.mutes(true), "pause keeps muted");
    // Stop has no separate meaning for a live stream: it is a mute.
    assert!(TransportCommand::Stop.mutes(false), "stop mutes");
    assert!(!TransportCommand::Play.mutes(true), "play unmutes");
    assert!(!TransportCommand::Play.mutes(false), "play keeps unmuted");
    assert!(TransportCommand::PlayPause.mutes(false), "play_pause mutes");
    assert!(
        !TransportCommand::PlayPause.mutes(true),
        "play_pause unmutes"
    );
}

/// The MPRIS volume double is clamped before scaling to a wire percent, so
/// out-of-range writes from a misbehaving client cannot truncate or wrap.
#[cfg(target_os = "linux")]
#[test]
fn mpris_volume_scales_and_clamps_to_percent() {
    assert_eq!(platform::volume_percent_from_mpris(0.0), 0);
    assert_eq!(platform::volume_percent_from_mpris(0.454), 45);
    assert_eq!(platform::volume_percent_from_mpris(1.0), 100);
    assert_eq!(platform::volume_percent_from_mpris(1.7), 100);
    assert_eq!(platform::volume_percent_from_mpris(-0.3), 0);
    assert_eq!(platform::volume_percent_from_mpris(f64::NAN), 0);
}
