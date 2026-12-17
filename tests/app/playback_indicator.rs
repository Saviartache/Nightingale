use super::super::{Button as KitButton, player};
use super::*;
use crate::core::engine::PlaybackEvent;
use crate::platform::MediaKey;
use crate::platform::desktop::MINI_SIZE;
use uikit::control::CONTROL_HEIGHT;
use uikit::window::RedrawRequest;

#[cfg(feature = "youtube")]
#[tokio::test]
async fn clicking_a_youtube_music_result_then_next_follows_the_search_in_the_player_bar() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let mut query = crate::app::SearchQuery::from("Три дня дождя");
    query.scope.provider = Some("youtube");
    model.catalog.page = Page::Search(query);
    for (id, title) in [
        ("abcdefghijk", "Хорошо"),
        ("abcdefghijl", "Сорвёшься — пиши"),
        ("abcdefghijm", "В кого ты влюблена"),
    ] {
        let url = format!("https://music.youtube.com/watch?v={id}");
        let mut track = model.providers.track_link(&url).unwrap();
        track.title = title.into();
        model.catalog.tracks.push(track);
    }
    model.player.queue.push(model.catalog.tracks[1].clone());
    model.player.queue.push(remote_track());
    model.player.active = true;
    model.player.playing = false;
    model.player.position = 12_345;
    let select = |model: &Model| {
        let title = &model.catalog.tracks[1].title;
        click(&renderer, catalog::view(model), title, Button::Left).1
    };
    let [action]: [_; 1] = select(&model).try_into().unwrap();
    let _ = model.update(action);
    assert!(model.player.playing);
    assert_eq!(model.player.position, 12_345);
    assert!(matches!(
        select(&model).as_slice(),
        [Msg::Player(Player::Key(MediaKey::Toggle))]
    ));
    let label = icons::SKIP_NEXT.to_string();
    let (_, messages) = click(&renderer, player::bar(&model), &label, Button::Left);
    let [action]: [_; 1] = messages.try_into().unwrap();
    let _ = model.update(action);
    assert_eq!(model.player.queue.current(), Some(&model.catalog.tracks[2]));
    assert_eq!(model.player.queue.tracks.last(), Some(&remote_track()));
}

#[tokio::test]
async fn pending_track_can_be_cancelled_from_the_bar_and_the_catalog() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.filters.set_enabled("direct", false);
    model.catalog.tracks.push(remote_track());
    model.player.queue.push(remote_track());
    model.player.position = 12_345;
    let _pending = model.player_action(Player::Key(MediaKey::Play));
    assert!(model.player.starting());
    let _ = interact(
        &renderer,
        player::bar(&model),
        Target("Подключаемся…", None),
        Button::Left,
        AREA,
    );
    let stop = glyph::STOP.to_string();
    for (view, target) in [
        (player::bar(&model), stop.as_str()),
        (catalog::view(&model), &model.catalog.tracks[0].title),
    ] {
        let (_, actions) = click(&renderer, view, target, Button::Left);
        assert!(matches!(
            actions.as_slice(),
            [Msg::Player(Player::Key(MediaKey::Toggle))]
        ));
    }
    let _cancel = model.player_action(Player::Key(MediaKey::Toggle));
    assert!(!model.player.starting() && !model.player.active);
    assert_eq!(model.player.position, 12_345);
}

#[tokio::test]
async fn buffering_track_can_be_paused_in_each_player() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.push(remote_track());
    model.player.active = true;
    model.player.streaming = true;
    model.player.playing = true;
    let _ = model.audio(model.native.revision(), PlaybackEvent::Buffering(true));
    let mut mini = chrome::Window::default();
    mini.mini = true;
    mini.mini_layout = true;
    let pause = icons::PAUSE.to_string();
    for (panel, area) in [
        (player::bar(&model), AREA),
        (view(&model, &mini), MINI_SIZE),
        (super::super::fullscreen::view(&model, 0.0), AREA),
    ] {
        let (_, captured, actions) =
            interact(&renderer, panel, Target(&pause, None), Button::Left, area);
        assert!(captured);
        assert!(matches!(
            actions.as_slice(),
            [Msg::Player(Player::Key(MediaKey::Toggle))]
        ));
    }
    let _ = interact(
        &renderer,
        player::bar(&model),
        Target("Буферизация…", None),
        Button::Left,
        AREA,
    );
    let _ = model.player_action(Player::Key(MediaKey::Toggle));
    assert!(model.player.active && !model.player.playing && !model.buffering());
    let _ = click(
        &renderer,
        player::bar(&model),
        &icons::PLAY.to_string(),
        Button::Left,
    );
}

fn check_motion(renderer: &mut Renderer, model: &Model, busy: bool) {
    let area = Size::new(CONTROL_HEIGHT, CONTROL_HEIGHT);
    let frames = [(0, Cursor::Unavailable), (240, Cursor::Unavailable)];
    let panel = KitButton::icon(player::play_icon(model)).on_press_maybe(player::toggle(model));
    let [(a, first), (b, next)] = render::snapshots(
        renderer,
        panel.into(),
        area,
        &uikit::Theme::Light,
        1,
        frames,
    );
    assert_eq!(first != RedrawRequest::Wait, busy);
    assert_eq!(next != RedrawRequest::Wait, busy);
    assert_eq!(a != b, busy);
}

#[tokio::test]
async fn progress_ring_animates_only_while_waiting_for_audio() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = model();
    model.filters.set_enabled("direct", false);
    model.player.queue.push(remote_track());
    check_motion(&mut renderer, &model, false);
    let _pending = model.player_action(Player::Key(MediaKey::Play));
    check_motion(&mut renderer, &model, true);
    let _cancel = model.player_action(Player::Key(MediaKey::Toggle));
    check_motion(&mut renderer, &model, false);

    model.player.active = true;
    model.player.streaming = true;
    model.player.playing = true;
    let revision = model.native.revision();
    let _ = model.audio(revision, PlaybackEvent::Buffering(true));
    check_motion(&mut renderer, &model, true);
    let _ = model.player_action(Player::Key(MediaKey::Pause));
    check_motion(&mut renderer, &model, false);
    let _ = model.player_action(Player::Key(MediaKey::Play));
    check_motion(&mut renderer, &model, true);
    let _ = model.audio(revision, PlaybackEvent::Buffering(false));
    check_motion(&mut renderer, &model, false);
}
