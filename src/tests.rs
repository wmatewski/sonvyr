use super::*;

fn signed_out() -> App {
    let mut app = App::default();
    app.preferences = backend::Settings::default();
    app
}

fn connected() -> App {
    let mut app = signed_out();
    app.client = Some(AuthCodePkceSpotify::default());
    app.current = Some(Item {
        uri: "spotify:track:one".into(),
        duration: 180_000,
        ..Default::default()
    });
    app.playing = true;
    app.progress = 10_000;
    app.playback_anchor = Some((Instant::now(), 10_000));
    app
}

fn snapshot(playing: bool) -> Value {
    json!({"is_playing":playing,"progress_ms":12_000,
        "item":{"uri":"spotify:track:one","duration_ms":180_000,"name":"One"},
        "repeat_state":"off","device":{"name":"Sonvyr Desktop","volume_percent":50}})
}

#[test]
fn pause_and_resume_change_ui_before_network_completion() {
    let mut app = connected();
    let _ = app.update(Message::Toggle);
    assert!(!app.playing);
    assert!(app.playback_anchor.is_none());
    let _ = app.update(Message::Toggle);
    assert!(app.playing);
    assert!(app.playback_anchor.is_some());
    let _ = app.update(Message::TransportDone(1, Ok(())));
    assert!(app.playing);
    assert!(app.transport.pending());
    let _ = app.update(Message::TransportDone(2, Ok(())));
    assert!(!app.transport.pending());
}

#[test]
fn poll_started_before_pause_cannot_restore_playing_state() {
    let mut app = connected();
    let revision = app.playback_revision;
    let _ = app.update(Message::Toggle);
    let _ = app.update(Message::PlaybackPolled(revision, Ok(snapshot(true))));
    assert!(!app.playing);
    assert_eq!(app.progress, 10_000);
}

#[test]
fn failed_pause_restores_ui_and_exposes_error() {
    let mut app = connected();
    let _ = app.update(Message::Toggle);
    let _ = app.update(Message::TransportDone(1, Err("Offline".into())));
    assert!(app.playing);
    assert_eq!(app.notice, "Offline");
    assert!(!app.transport.pending());
}

#[test]
fn failed_rapid_toggles_restore_last_confirmed_state() {
    let mut app = connected();
    let _ = app.update(Message::Toggle);
    let _ = app.update(Message::Toggle);
    let _ = app.update(Message::TransportDone(1, Err("Offline".into())));
    let _ = app.update(Message::TransportDone(2, Err("Offline".into())));
    assert!(app.playing);
    assert!(!app.transport.pending());
}

#[test]
fn external_pause_stops_progress_and_empty_playback_clears_track() {
    let mut app = connected();
    let _ = app.update(Message::PlaybackPolled(0, Ok(snapshot(false))));
    assert!(!app.playing);
    assert!(app.playback_anchor.is_none());
    let _ = app.update(Message::PlaybackPolled(0, Ok(Value::Null)));
    // An empty player keeps the last track on screen, ready to continue.
    assert!(app.current.is_some());
    assert!(app.detached && !app.playing);
}

#[test]
fn playing_a_detached_track_continues_it_instead_of_resuming_a_device() {
    let mut app = connected();
    let _ = app.update(Message::PlaybackPolled(0, Ok(Value::Null)));
    let position = app.progress;
    let _ = app.update(Message::Toggle);
    assert!(app.play_pending && app.playing && app.loading.is_some());
    assert!(!app.transport.pending());
    assert_eq!(app.progress, position);
}

#[test]
fn dragging_seek_is_not_overwritten_by_frames_or_polling() {
    let mut app = connected();
    let _ = app.update(Message::Seek(0.5));
    let position = app.progress;
    let _ = app.update(Message::Frame);
    let _ = app.update(Message::PlaybackPolled(
        app.playback_revision,
        Ok(snapshot(true)),
    ));
    assert_eq!(app.progress, position);
    let _ = app.update(Message::CommitSeek);
    assert!(!app.seek_dragging);
}

#[test]
fn stale_transport_completion_after_reset_cannot_change_ui() {
    let mut app = connected();
    let _ = app.update(Message::Toggle);
    app.transport.reset();
    let _ = app.update(Message::TransportDone(1, Err("Old session".into())));
    assert!(!app.playing);
    assert!(app.notice.is_empty());
}

#[test]
fn signed_out_has_no_sample_data_and_controls_ask_to_connect() {
    let mut app = signed_out();
    assert!(app.current.is_none());
    assert!(app.recent.is_empty() && app.playlists.is_empty() && app.queue.is_empty());
    for message in [
        Message::Toggle,
        Message::Next,
        Message::Shuffle,
        Message::Repeat,
        Message::PlayFirst,
    ] {
        app.modal = None;
        let _ = app.update(message);
        assert_eq!(app.modal, Some(Modal::Connect));
        assert!(!app.playing);
    }
}

#[test]
fn library_check_marks_each_listed_track() {
    let mut app = connected();
    app.liked.insert("spotify:track:b".into());
    let _ = app.update(Message::Response(
        "contains:spotify:track:a,spotify:track:b".into(),
        Ok(json!([true, false])),
    ));
    assert!(app.liked.contains("spotify:track:a"));
    assert!(!app.liked.contains("spotify:track:b"));
}

#[test]
fn profile_and_playlists_come_from_spotify() {
    let mut app = connected();
    let _ = app.update(Message::Response(
        "profile".into(),
        Ok(json!({"display_name":"Ada","images":[{"url":"https://i.scdn.co/image/me"}]})),
    ));
    let _ = app.update(Message::Response(
        "playlists".into(),
        Ok(
            json!({"items":[{"name":"Mix","uri":"spotify:playlist:1","id":"1",
            "owner":{"display_name":"Ada"}}],"next":null}),
        ),
    ));
    assert_eq!(app.user, "Ada");
    assert_eq!(app.photo, "https://i.scdn.co/image/me");
    assert_eq!(app.playlists[0].subtitle, "Ada");
}

#[test]
fn rejected_like_is_reverted() {
    let mut app = connected();
    let item = app.current.clone().unwrap();
    let _ = app.update(Message::Like(item.clone()));
    assert!(app.liked.contains(&item.uri));
    let _ = app.update(Message::Response(
        format!("like:true:{}", item.uri),
        Err("Nope".into()),
    ));
    assert!(!app.liked.contains(&item.uri));
    assert_eq!(app.notice, "Nope");
}

#[test]
fn signing_out_removes_private_data() {
    let mut app = connected();
    app.user = "Someone".into();
    app.playlists = vec![Item {
        name: "Private".into(),
        ..Default::default()
    }];
    let _ = app.update(Message::Logout);
    assert!(!app.signed_in());
    assert!(app.user.is_empty());
    assert!(app.playlists.is_empty());
}

#[test]
fn every_screen_builds() {
    for mut app in [signed_out(), connected()] {
        builds(&mut app);
    }
}

fn builds(app: &mut App) {
    for width in [920.0, 1100.0, 1280.0, 1600.0] {
        let _ = app.update(Message::Resized(Size::new(width, 820.0)));
        for page in [
            Page::Home,
            Page::Search,
            Page::Library,
            Page::Liked,
            Page::Recent,
            Page::Settings,
            Page::Playlist("1".into(), "Mix".into()),
            Page::Artist("2".into(), "Someone".into()),
        ] {
            let _ = app.update(Message::Go(page));
            let _ = app.view();
        }
        // The lyrics page with words to show, not only while it waits.
        let _ = app.update(Message::Go(Page::Lyrics));
        if let Some(uri) = app.words.as_ref().map(|words| words.uri.clone()) {
            let found = lyrics::Lyrics {
                lines: vec![lyrics::Line {
                    at: 0,
                    text: "Zażółć gęślą jaźń ".repeat(8),
                }],
                synced: true,
                source: "test",
            };
            let _ = app.update(Message::LyricsLoaded(uri, Ok(Some(found))));
        }
        let _ = app.view();
    }
}

#[test]
fn a_requested_track_is_not_rewound_by_stale_states() {
    let mut app = connected();
    app.playing = false;
    let next = Item {
        uri: "spotify:track:two".into(),
        duration: 100_000,
        ..Default::default()
    };
    let _ = app.update(Message::Play(next.clone()));
    let _ = app.update(Message::PlaybackStarted(Ok(())));
    assert!(app.loading.is_some());
    assert!(app.playback_anchor.is_none());
    app.poll_after = Instant::now();
    // Spotify still reports the previous track, then the new one not yet sounding.
    let _ = app.update(Message::Response("playback".into(), Ok(snapshot(true))));
    let _ = app.update(Message::Response(
        "playback".into(),
        Ok(json!({"is_playing":true,"progress_ms":0,"item":{"uri":"spotify:track:two"}})),
    ));
    assert_eq!(app.current.as_ref(), Some(&next));
    assert!(app.loading.is_some());
    let _ = app.update(Message::Response(
        "playback".into(),
        Ok(json!({"is_playing":true,"progress_ms":800,
            "item":{"uri":"spotify:track:two","duration_ms":100_000}})),
    ));
    assert!(app.loading.is_none());
    assert_eq!(app.progress, 800);
}

#[test]
fn menus_replace_dialogs_for_tracks_and_devices() {
    let mut app = connected();
    let item = app.current.clone().unwrap();
    let _ = app.update(Message::OpenMenu(menu::Target::Track(item)));
    let _ = app.update(Message::MenuPlaylists(true));
    assert!(app.menu.as_ref().is_some_and(|menu| menu.playlists));
    assert!(app.modal.is_none());
    let _ = app.view();
    let _ = app.update(Message::Escape);
    assert!(app.menu.is_none());
    let _ = app.update(Message::OpenMenu(menu::Target::Devices));
    let _ = app.view();
}

#[test]
fn back_returns_to_the_previous_page() {
    let mut app = connected();
    let _ = app.update(Message::Go(Page::Library));
    let _ = app.update(Message::Go(Page::Settings));
    let _ = app.update(Message::Back);
    assert_eq!(app.page, Page::Library);
    let _ = app.update(Message::Back);
    assert_eq!(app.page, Page::Home);
    assert!(app.history.is_empty());
}

#[test]
fn a_track_removed_from_the_queue_is_skipped_when_its_turn_comes() {
    let mut app = connected();
    app.queue = vec![Item {
        uri: "spotify:track:two".into(),
        queued: true,
        ..Default::default()
    }];
    let _ = app.update(Message::Dequeue("spotify:track:two".into()));
    assert!(app.queue.is_empty());
    let mut next = snapshot(true);
    next["item"]["uri"] = json!("spotify:track:two");
    let _ = app.update(Message::Response("playback".into(), Ok(next)));
    assert!(app.skipped.is_empty());
    assert!(app.loading.is_some(), "the next track was asked for");
}

#[test]
fn an_expired_session_returns_to_signing_in() {
    let mut app = connected();
    let _ = app.update(Message::Response(
        "recent".into(),
        Err(backend::SIGNED_OUT.into()),
    ));
    assert!(!app.signed_in());
    assert_eq!(app.modal, Some(Modal::Connect));
}

#[test]
fn an_offline_error_keeps_the_user_signed_in() {
    let mut app = connected();
    let _ = app.update(Message::Response(
        "recent".into(),
        Err("Nie można połączyć się ze Spotify".into()),
    ));
    assert!(app.signed_in());
}

#[test]
fn the_list_being_played_is_recognised() {
    let mut app = connected();
    app.context = "spotify:user:someone:playlist:abc".into();
    assert!(app.plays("spotify:playlist:abc"));
    assert!(!app.plays("spotify:playlist:other"));
    app.context = LIKED.into();
    let _ = app.update(Message::Response("playback".into(), Ok(snapshot(true))));
    assert!(app.plays(LIKED));
}

#[test]
fn a_restored_track_keeps_its_position_until_played() {
    let mut app = connected();
    app.playing = false;
    app.playback_anchor = None;
    app.detached = true;
    app.progress = 90_000;
    let mut paused = snapshot(false);
    paused["progress_ms"] = json!(0);
    let _ = app.update(Message::Response("playback".into(), Ok(paused)));
    assert_eq!(app.progress, 90_000);
    assert!(app.detached);
}

#[test]
fn a_resumed_track_that_starts_over_is_moved_back() {
    let mut app = connected();
    app.resume_at = Some(("spotify:track:one".into(), 90_000));
    let _ = app.update(Message::Response("playback".into(), Ok(snapshot(true))));
    assert_eq!(app.progress, 90_000);
}

#[test]
fn playlists_made_by_spotify_are_kept_and_can_be_removed() {
    let mut app = App::default();
    app.client = Some(AuthCodePkceSpotify::default());
    let _ = app.update(Message::Response(
        "recent".into(),
        Ok(json!({"items":[
            {"track":{"name":"A","uri":"spotify:track:a"},"context":{"uri":"spotify:playlist:37i9dQZEVXcTest"}},
            {"track":{"name":"B","uri":"spotify:track:b"},"context":{"uri":"spotify:playlist:someoneElses"}}
        ]})),
    ));
    assert_eq!(app.mix_pending.len(), 1);
    let mix = Item {
        name: "Discover Weekly".into(),
        id: "37i9dQZEVXcTest".into(),
        uri: "spotify:playlist:37i9dQZEVXcTest".into(),
        ..Default::default()
    };
    let resolved = Message::MixResolved(mix.id.clone(), false, Ok(mix.clone()));
    let _ = app.update(resolved.clone());
    assert!(app.mixes.contains(&mix.id) && app.mix_pending.is_empty());
    let _ = app.update(Message::RemoveMix(mix.id.clone()));
    let _ = app.update(resolved);
    assert!(
        !app.mixes.contains(&mix.id),
        "history must not bring it back"
    );
    let _ = app.update(Message::MixResolved(mix.id.clone(), true, Ok(mix.clone())));
    assert!(app.mixes.contains(&mix.id));
    assert_eq!(app.page, Page::Playlist(mix.id.clone(), mix.name.clone()));
    let _ = app.update(Message::MixTracks("another".into(), Err("late".into())));
    assert!(app.notice.is_empty());
    let _ = app.update(Message::MixTracks(
        mix.id.clone(),
        Ok(json!({"items":[{"name":"A","uri":"spotify:track:a"}]})),
    ));
    assert_eq!(app.playlist_tracks.len(), 1);
    let _ = app.update(Message::Logout);
    assert!(app.mixes.list.is_empty());
}

#[test]
fn lyrics_follow_the_track_and_a_line_seeks_to_its_time() {
    let mut app = connected();
    let _ = app.update(Message::Go(Page::Lyrics));
    let uri = app.words.as_ref().unwrap().uri.clone();
    assert_eq!(uri, "spotify:track:one");
    let line = |at, text: &str| lyrics::Line {
        at,
        text: text.into(),
    };
    let found = lyrics::Lyrics {
        lines: vec![line(1_000, "a"), line(60_000, "b")],
        synced: true,
        source: "test",
    };
    let _ = app.update(Message::LyricsLoaded(
        "spotify:track:other".into(),
        Ok(None),
    ));
    assert!(app.words.as_ref().unwrap().result.is_none());
    let _ = app.update(Message::LyricsLoaded(uri, Ok(Some(found))));
    assert_eq!(app.words.as_ref().unwrap().line, Some(0));
    let _ = app.update(Message::SeekTo(60_000));
    assert_eq!(app.progress, 60_000);
    assert_eq!(app.words.as_ref().unwrap().line, Some(1));
    assert!(!app.lyrics_adrift());
    // Scrolling by hand stops the page from following until asked to again.
    app.stop_following();
    assert!(app.lyrics_adrift());
    let _ = app.update(Message::Scrolled(500.0));
    let _ = app.update(Message::SyncLyrics);
    assert!(!app.lyrics_adrift());
    assert!(app.words.as_ref().unwrap().glide.is_some());
    let _ = app.update(Message::ToggleLyrics);
    assert!(app.page == Page::Home);
}

#[test]
fn a_glide_starts_and_ends_where_asked() {
    let since = Instant::now();
    let glide = Glide {
        from: 100.0,
        to: 300.0,
        since,
    };
    assert_eq!(glide.at(since), 100.0);
    assert_eq!(glide.at(since + Glide::TIME / 2), 200.0);
    assert_eq!(glide.at(since + Glide::TIME * 2), 300.0);
}
