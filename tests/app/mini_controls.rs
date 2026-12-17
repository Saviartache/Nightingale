use super::*;
use crate::app::{equalizer::Action as Eq, mini::Action};
use crate::platform::MediaKey;
use crate::platform::desktop::{MINI_EQ, MINI_HEAD, MINI_MIN_SIZE, MINI_SIZE};
use uikit::window::frame;

#[path = "mini_fold.rs"]
mod mini_fold;
#[path = "mini_header.rs"]
mod mini_header;
#[path = "mini_spacing.rs"]
mod mini_spacing;

fn opened(size: Size) -> (chrome::Window, Size) {
    let mut window = chrome::Window::default();
    let id = uikit::window::Id::unique();
    let _ = window.update(chrome::Action::Open(id, frame::outer(size)));
    window.mini = true;
    window.mini_layout = true;
    (window, size)
}

fn press(
    renderer: &Renderer,
    model: &Model,
    window: &chrome::Window,
    area: Size,
    target: Target<'_>,
) -> (Point, Msg) {
    let (point, captured, messages) =
        interact(renderer, view(model, window), target, Button::Left, area);
    assert!(captured, "uncaptured click at {point:?} in {area:?}");
    let [message]: [_; 1] = messages.try_into().expect("single mini player action");
    (point, message)
}

#[tokio::test]
async fn empty_queue_accepts_the_file_picker_and_disables_playback() {
    let renderer = renderer().await;
    let (_temp, model) = model();
    for size in [MINI_SIZE, MINI_MIN_SIZE] {
        let (window, area) = opened(size);
        let zone = Target("Перетащите файлы сюда", None);
        let (_, pick) = press(&renderer, &model, &window, area, zone);
        assert!(matches!(pick, Msg::Library(Library::Pick)));
        let (_, captured, messages) = interact(
            &renderer,
            view(&model, &window),
            Target(&icons::PLAY.to_string(), None),
            Button::Left,
            area,
        );
        assert!(!captured && messages.is_empty());
    }
}

#[tokio::test]
async fn cover_ignores_clicks_while_expand_returns_to_the_main_window() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.push(remote_track());
    for size in [MINI_SIZE, MINI_MIN_SIZE] {
        let (window, area) = opened(size);
        let cover = Target("cover", Some(Point::new(34.0, 34.0)));
        let (_, captured, messages) =
            interact(&renderer, view(&model, &window), cover, Button::Left, area);
        assert!(!captured && messages.is_empty());
        let symbol = icons::ARROW_EXPAND.to_string();
        let (_, expand) = press(&renderer, &model, &window, area, Target(&symbol, None));
        assert!(matches!(expand, Msg::Mini));
    }
}

#[tokio::test]
async fn transport_and_waveform_dispatch_media_commands_with_both_panels_open() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.tracks = vec![remote_track(); 2];
    model.player.duration = 120_000;
    for size in [MINI_SIZE, MINI_MIN_SIZE] {
        let (window, area) = opened(size);
        let icon = |symbol: char| {
            let name = symbol.to_string();
            press(&renderer, &model, &window, area, Target(&name, None))
        };
        let (play, toggle) = icon(icons::PLAY);
        assert!(matches!(toggle, Msg::Player(Player::Key(MediaKey::Toggle))));
        let (next, skip) = icon(icons::SKIP_NEXT);
        assert!(matches!(skip, Msg::Player(Player::Key(MediaKey::Next))));
        let (speaker, mute) = icon(icons::VOLUME_HIGH);
        assert!(matches!(mute, Msg::Player(Player::Mute)));
        assert!(play.x < next.x && next.x < speaker.x);
        let (duration, _, _) = interact(
            &renderer,
            view(&model, &window),
            Target("2:00", None),
            Button::Left,
            area,
        );
        let midpoint = Point::new(area.width / 2.0, (duration.y + play.y) / 2.0);
        let target = Target("waveform", Some(midpoint));
        let (_, seek) = press(&renderer, &model, &window, area, target);
        assert!(matches!(
            seek,
            Msg::Player(Player::Key(MediaKey::Seek(60_000)))
        ));
    }
}

#[tokio::test]
async fn lyrics_button_next_to_queue_switches_the_same_panel_and_restores_search() {
    let renderer = renderer().await;
    for size in [MINI_SIZE, MINI_MIN_SIZE] {
        let (_temp, mut model) = model();
        let mut track = remote_track();
        track.title = "Evening".into();
        model.player.queue.push(track);
        let (mut window, area) = opened(size);
        let query = Msg::MiniAction(Action::Query("match".into()));
        let _ = model.mini_update(&mut window, query);
        let hit = |window: &chrome::Window, model: &Model, icon: char| {
            let symbol = icon.to_string();
            press(&renderer, model, window, area, Target(&symbol, None))
        };
        let (queue, _) = hit(&window, &model, icons::QUEUE);
        let (lyrics, open) = hit(&window, &model, icons::LYRICS);
        let (bands, _) = hit(&window, &model, glyph::SLIDERS);
        let (expand, _) = hit(&window, &model, icons::ARROW_EXPAND);
        let (shuffle, _) = hit(&window, &model, icons::SHUFFLE);
        assert!(queue.x < lyrics.x && lyrics.x < bands.x);
        assert!(bands.x < expand.x && expand.x < shuffle.x);
        assert!(matches!(open, Msg::MiniAction(Action::Lyrics)));
        let _ = model.mini_update(&mut window, open);
        assert!(window.panels.lyrics_open() && !window.panels.queue_open());
        assert!(!window.panels.animating() && window.panels.bands);
        let labels = render::labels(&renderer, view(&model, &window), area);
        let lang = model.config.language;
        assert!(labels.0.iter().any(|(s, _)| s == "Evening"));
        assert!(labels.0.iter().any(|(s, _)| s == lang.finding_lyrics()));
        assert!(labels.0.iter().all(|(s, _)| s != lang.lyrics()));
        assert!(labels.0.iter().all(|(s, _)| s != lang.queue()));
        let (_, show_queue) = hit(&window, &model, icons::QUEUE);
        let _ = model.mini_update(&mut window, show_queue);
        assert!(window.panels.queue_open() && !window.panels.lyrics_open());
        assert!(!window.panels.animating() && window.panels.bands);
        assert_eq!(model.mini.search.as_deref(), Some("match"));
    }
}

#[tokio::test]
async fn escape_dismisses_only_the_visible_lyrics_panel_in_mini() {
    let (_temp, mut model) = model();
    model.player.queue.push(remote_track());
    model.catalog.lyrics_open = true;
    let (mut window, _) = opened(MINI_SIZE);
    let _ = model.mini_update(&mut window, Msg::Escape);
    assert!(window.panels.queue_open() && model.catalog.lyrics_open);
    let _ = model.mini_update(&mut window, Msg::MiniAction(Action::Lyrics));
    let _ = model.mini_update(&mut window, Msg::Escape);
    assert!(!window.panels.lyrics_open() && !window.panels.queue_open());
    assert!(window.panels.animating() && model.catalog.lyrics_open);
}

#[tokio::test]
async fn gain_edits_and_panel_toggles_keep_the_other_panel_independent() {
    let renderer = renderer().await;
    for size in [MINI_SIZE, MINI_MIN_SIZE] {
        let (_temp, mut model) = model();
        let (mut window, mut area) = opened(size);
        let label = |text| {
            interact(
                &renderer,
                view(&model, &window),
                Target(text, None),
                Button::Left,
                area,
            )
            .0
        };
        let slider = Point::new(label("500").x, label("+12 дБ").y);
        let target = Target("500 Hz", Some(slider));
        let (_, edit) = press(&renderer, &model, &window, area, target);
        assert!(matches!(edit, Msg::Equalizer(Eq::Gain(4, 1..=12))));
        let _ = model.mini_update(&mut window, edit);
        let gain = model.config.equalizer.output().gains[4];
        assert!(gain > 0);
        let list = area.height - MINI_HEAD - MINI_EQ;
        for (symbol, queue, bands) in [
            (icons::QUEUE, false, true),
            (glyph::SLIDERS, false, false),
            (icons::QUEUE, true, false),
            (glyph::SLIDERS, true, true),
        ] {
            let name = symbol.to_string();
            let (_, toggle) = press(&renderer, &model, &window, area, Target(&name, None));
            let _ = model.mini_update(&mut window, toggle);
            assert_eq!(window.panels.queue_open(), queue);
            assert_eq!(window.panels.bands, bands);
            mini_fold::advance(&mut window, 200);
            assert!(!window.panels.animating());
            area.height = MINI_HEAD + if bands { MINI_EQ } else { 0.0 };
            if queue {
                area.height += list;
            }
            let bounds = frame::outer(area);
            let _ = window.update(chrome::Action::Resized(bounds));
            assert_eq!(model.config.equalizer.output().gains[4], gain);
        }
    }
}

#[tokio::test]
async fn search_results_select_and_remove_tracks_in_shuffled_order() {
    let renderer = renderer().await;
    for size in [MINI_SIZE, MINI_MIN_SIZE] {
        let (_temp, mut model) = model();
        let (mut window, area) = opened(size);
        for title in ["Playing", "Other", "Match B", "Match A"] {
            let mut track = remote_track();
            track.id.push_str(title);
            track.title = title.into();
            model.player.queue.push(track);
        }
        model.player.queue.tracks[3].artist = "Artist A".into();
        assert!(model.player.queue.restore_order(vec![0, 3, 1, 2]));
        let symbol = glyph::SEARCH.to_string();
        let (_, search) = press(&renderer, &model, &window, area, Target(&symbol, None));
        assert!(matches!(search, Msg::MiniAction(Action::Search)));
        let _ = model.mini_update(&mut window, search);
        let query = Msg::MiniAction(Action::Query("match".into()));
        let _ = model.mini_update(&mut window, query);
        assert_eq!(model.mini.len(&model.player.queue), 2);
        let hit = |name| press(&renderer, &model, &window, area, Target(name, None));
        let (first, a) = hit("Match A");
        let (second, b) = hit("Match B");
        assert!(first.y < second.y);
        assert!(matches!(a, Msg::Player(Player::SelectQueued(3))));
        assert!(matches!(b, Msg::Player(Player::SelectQueued(2))));
        for label in ["Match A", "Artist A"] {
            let target = Target(label, None);
            let (_, captured, messages) = interact(
                &renderer,
                view(&model, &window),
                target,
                Button::Right,
                area,
            );
            assert!(captured);
            assert!(matches!(
                messages.as_slice(),
                [Msg::Player(Player::Remove(3))]
            ));
        }
    }
}
