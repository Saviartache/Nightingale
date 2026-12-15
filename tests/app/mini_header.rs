use super::*;
use crate::platform::desktop::SUPER_MINI_SIZE;

#[tokio::test]
async fn album_controls_close_or_collapse_without_interrupting_playback() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.tracks = vec![remote_track(); 2];
    model.player.position = 15_000;
    model.player.playing = true;
    let (mut window, area) = opened(MINI_SIZE);
    let dot = |x| {
        let target = Target("window control", Some(Point::new(x, 14.0)));
        press(&renderer, &model, &window, area, target).1
    };
    assert!(matches!(dot(16.0), Msg::Close));
    let yellow = dot(36.0);
    assert!(matches!(yellow, Msg::MiniAction(Action::SuperMini)));
    let _ = model.mini_update(&mut window, yellow);
    assert!(window.panels.super_mini());
    let _ = window.update(chrome::Action::Resized(frame::outer(SUPER_MINI_SIZE)));
    let hit = |target: Target<'_>| press(&renderer, &model, &window, SUPER_MINI_SIZE, target).1;
    for (symbol, key) in [
        (icons::SKIP_PREVIOUS, MediaKey::Previous),
        (icons::PAUSE, MediaKey::Toggle),
        (icons::SKIP_NEXT, MediaKey::Next),
    ] {
        let name = symbol.to_string();
        let msg = hit(Target(&name, None));
        assert!(matches!(msg, Msg::Player(Player::Key(k)) if k == key));
    }
    let restore = hit(Target("cover", Some(Point::new(15.0, 15.0))));
    let _ = model.mini_update(&mut window, restore);
    assert!(!window.panels.super_mini());
    assert!(model.player.playing);
    assert_eq!(model.player.position, 15_000);
}

#[tokio::test]
async fn badge_cycles_recorded_bitrate_frequency_and_both() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let mut track = remote_track();
    track.format = "mp3".into();
    model.player.queue.push(track);
    model.mini.waveform.bitrate_kbps = Some(128);
    model.mini.waveform.sample_rate_hz = Some(44_100);
    let (mut window, area) = opened(MINI_MIN_SIZE);
    for value in ["128", "44 kHz", "128/44", "128"] {
        let (_, toggle) = press(&renderer, &model, &window, area, Target(value, None));
        let _ = model.mini_update(&mut window, toggle);
    }
    let (_, toggle) = press(&renderer, &model, &window, area, Target("MP3", None));
    assert!(matches!(toggle, Msg::MiniAction(Action::CycleBadge)));
}
