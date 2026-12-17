use super::super::fullscreen;
use super::*;
use crate::app::fullscreen::Action;
use crate::platform::MediaKey;
use uikit::Theme;

#[path = "fullscreen_grid.rs"]
mod grid;
#[path = "fullscreen_idle.rs"]
mod idle;
#[path = "fullscreen_mixer.rs"]
mod mixer;

const COMPACT: Size = Size::new(540.0, 154.0);

fn expanded() -> (tempfile::TempDir, Model) {
    let (temp, mut model) = model();
    for title in ["Первая", "Вторая"] {
        let mut track = Download::direct(&format!("https://example.org/{title}.flac"))
            .unwrap()
            .track;
        track.title = title.into();
        track.artist = "Исполнитель".into();
        model.player.queue.push(track);
    }
    let _ = model.update(Msg::Fullscreen);
    (temp, model)
}

#[derive(Default)]
struct AlbumLayout {
    cover: Rectangle,
    title: Rectangle,
    artist: Rectangle,
    play: Rectangle,
    elapsed: Rectangle,
    duration: Rectangle,
    queue: Option<(Rectangle, Rectangle)>,
}

impl Operation for AlbumLayout {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn container(&mut self, _: Option<&Id>, bounds: Rectangle) {
        if bounds.width == bounds.height && bounds.width > self.cover.width {
            self.cover = bounds;
        }
    }

    fn text(&mut self, _: Option<&Id>, bounds: Rectangle, text: &str) {
        match text {
            "Первая" if bounds.height > self.title.height => self.title = bounds,
            "Исполнитель" if bounds.height > self.artist.height => self.artist = bounds,
            "0:13" => self.elapsed = bounds,
            "2:44" => self.duration = bounds,
            _ if text.starts_with(icons::PLAY) && bounds.height > self.play.height => {
                self.play = bounds;
            }
            _ => {}
        }
    }

    fn scrollable(
        &mut self,
        _: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        _: uikit::Vector,
        _: &mut dyn uikit::testing::widget::operation::Scrollable,
    ) {
        self.queue = Some((bounds, content));
    }
}

fn measure(renderer: &Renderer, mut view: View<'_>, area: Size) -> AlbumLayout {
    let mut tree = Tree::new(view.as_widget());
    let widget = view.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, area));
    let mut layout = AlbumLayout::default();
    widget.operate(&mut tree, Layout::new(&node), renderer, &mut layout);
    layout
}

#[tokio::test]
async fn wide_player_uses_the_whole_window_with_and_without_artwork_or_queue() {
    let renderer = renderer().await;
    let (_temp, mut model) = expanded();
    model.player.position = 13_000;
    model.player.duration = 164_000;
    for artwork in [false, true] {
        if artwork {
            model
                .artwork
                .set_test_preview(model.player.queue.current().unwrap());
        }
        for area in [Size::new(1680.0, 1007.0), Size::new(2560.0, 1440.0)] {
            for open in [true, false] {
                let _ = model.update(Msg::Screen(Action::ToggleQueue));
                let layout = measure(&renderer, fullscreen::view(&model, 0.0), area);
                assert_eq!(layout.queue.is_some(), open);
                assert_wide_layout(layout, area, artwork);
            }
        }
    }
}

fn assert_wide_layout(layout: AlbumLayout, area: Size, artwork: bool) {
    let AlbumLayout {
        cover,
        title,
        artist,
        play,
        elapsed,
        duration,
        queue,
    } = layout;
    let center = area.width * 0.5;
    let right = area.width - duration.x - duration.width;
    assert!((right - 48.0).abs() < 1.0, "{area:?} {duration:?}");
    assert!((elapsed.x - right).abs() < 1.0);
    assert!((0.0..48.0).contains(&(area.height - duration.y - duration.height)));
    assert!((play.center_x() - center).abs() < 2.0, "{area:?} {play:?}");
    assert!(play.y + play.height < duration.y);
    assert!(title.y < artist.y && artist.y < duration.y);
    if let Some((list, _)) = queue {
        assert!((list.x + list.width - duration.x - duration.width).abs() <= 8.0);
        assert!((title.x - elapsed.x).abs() < 1.0 && (artist.x - elapsed.x).abs() < 1.0);
        assert!(list.y + list.height <= title.y);
    } else if artwork {
        assert!((cover.center_x() - center).abs() < 1.0);
        assert!(cover.y + cover.height <= title.y);
    } else {
        assert!((title.center_x() - center).abs() < 1.0);
        assert!((artist.center_x() - center).abs() < 1.0);
    }
}

#[tokio::test]
async fn compact_cover_and_controls_have_matching_outer_margins() {
    let renderer = renderer().await;
    let (_temp, mut model) = expanded();
    model
        .artwork
        .set_test_preview(model.player.queue.current().unwrap());
    model.player.duration = 164_000;
    for area in [Size::new(470.0, 144.0), COMPACT, Size::new(700.0, 154.0)] {
        let AlbumLayout {
            cover, duration, ..
        } = measure(&renderer, fullscreen::view(&model, 0.0), area);
        let right = area.width - (duration.x + duration.width);
        assert!(
            (cover.x - right).abs() < 0.01,
            "{area:?}: {cover:?} {right}"
        );
        assert_eq!(cover.center_y(), area.height / 2.0);
    }
}

fn render_compact(renderer: &mut Renderer, model: &Model, scale: u32) -> image::RgbaImage {
    let view = fullscreen::view(model, uikit::tokens::radius::SURFACE);
    render::snapshot(renderer, view, COMPACT, &Theme::Dracula, scale)
}

#[tokio::test]
async fn compact_background_and_cover_shadow_respect_the_window_corners() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = expanded();
    for scale in [1, 2] {
        let plain = render_compact(&mut renderer, &model, scale);
        model
            .artwork
            .set_test_preview(model.player.queue.current().unwrap());
        let preview = render_compact(&mut renderer, &model, scale);
        model.artwork.clear();
        assert!(
            preview[(0, 0)][3] > plain[(0, 0)][3],
            "preview reaches header"
        );
        for frame in [plain, preview] {
            let bottom = frame.height() - 1;
            assert!(frame[(frame.width() / 2, bottom)][3] > 0);
            assert_eq!(frame[(0, bottom)][3], 0);
            assert_eq!(frame[(frame.width() - 1, bottom)][3], 0);
        }
    }
}

#[tokio::test]
async fn artwork_and_labels_share_a_left_edge_and_the_queue_fits_eleven_tracks() {
    let renderer = renderer().await;
    let (_temp, mut model) = expanded();
    model
        .artwork
        .set_test_preview(model.player.queue.current().unwrap());
    let window = chrome::Window::default();
    let queue = &mut model.player.queue;
    queue.tracks.resize(11, queue.tracks[1].clone());
    for area in [
        Size::new(900.0, 570.0),
        Size::new(1137.0, 730.0),
        Size::new(1132.0, 756.0),
        Size::new(1920.0, 1080.0),
    ] {
        for open in [true, false] {
            let _ = model.update(Msg::Screen(Action::ToggleQueue));
            let AlbumLayout {
                cover,
                title,
                artist,
                queue,
                ..
            } = measure(&renderer, view(&model, &window), area);
            assert!(cover.width > 200.0 && cover.y + cover.height <= title.y);
            assert!(title.y < artist.y);
            assert!((cover.x - title.x).abs() < 1.0 && (cover.x - artist.x).abs() < 1.0);
            assert_eq!(queue.is_some(), open);
            if let Some((list, content)) = queue {
                assert!(list.x > cover.x + cover.width);
                if area.height >= 730.0 {
                    assert!(list.height >= content.height, "{list:?} {content:?}");
                }
            }
        }
    }
}

#[tokio::test]
async fn queue_toggles_after_the_volume_slider_in_the_transport_row() {
    let renderer = renderer().await;
    let (_temp, mut model) = expanded();
    let window = chrome::Window::default();
    for area in [
        Size::new(720.0, 570.0),
        Size::new(900.0, 570.0),
        AREA,
        Size::new(1920.0, 1080.0),
    ] {
        let press = |model: &Model, target: Target<'_>| {
            interact(&renderer, view(model, &window), target, Button::Left, area)
        };
        let icon = |symbol: char| press(&model, Target(&symbol.to_string(), None)).0;
        let play = icon(icons::PLAY);
        let speaker = icon(icons::VOLUME_HIGH);
        let queue = icon(icons::QUEUE);
        let lyrics = icon(icons::LYRICS);
        assert!(play.x < speaker.x && speaker.x < queue.x && queue.x < lyrics.x);
        assert!((lyrics.y - queue.y).abs() < 1.0 && lyrics.x < area.width);
        let (_, captured, messages) = press(&model, Target("lyrics", Some(lyrics)));
        assert!(captured && matches!(messages.as_slice(), [Msg::Screen(Action::ToggleLyrics)]));
        assert!((play.y - queue.y).abs() < 1.0 && (speaker.y - queue.y).abs() < 1.0);
        let slider = Point::new((speaker.x + queue.x) / 2.0, speaker.y);
        let (_, captured, messages) = press(&model, Target("slider", Some(slider)));
        assert!(captured);
        assert!(matches!(
            messages.as_slice(),
            [Msg::Player(Player::Key(MediaKey::Volume(_)))]
        ));
        let header = Point::new(lyrics.x, icon(glyph::CHEVRON_DOWN).y);
        let (_, captured, messages) = press(&model, Target("effects", Some(header)));
        assert!(captured && matches!(messages.as_slice(), [Msg::Screen(Action::ToggleEffects)]));
        let blank = Point::new(area.width / 2.0, header.y);
        let (_, captured, messages) = press(&model, Target("header", Some(blank)));
        assert!(!captured && messages.is_empty());
        for open in [true, false] {
            let (_, captured, messages) = press(&model, Target("queue", Some(queue)));
            assert!(captured);
            let [message]: [_; 1] = messages.try_into().expect("single queue action");
            assert!(matches!(message, Msg::Screen(Action::ToggleQueue)));
            let _ = model.update(message);
            assert_eq!(model.fullscreen.queue_open(), open);
            assert!(model.fullscreen.open() && model.catalog.page == Page::Home);
        }
    }
}

#[tokio::test]
async fn artist_click_leaves_expanded_player_for_global_search_without_changing_playback() {
    let renderer = renderer().await;
    let window = chrome::Window::default();
    for (area, queue, name) in [
        (AREA, false, "Исполнитель"),
        (COMPACT, false, "Исполнитель"),
        (AREA, true, "Другой"),
    ] {
        let (_temp, mut model) = expanded();
        model.player.queue.tracks[1].artist = "Другой".into();
        model.player.playing = true;
        model.player.position = 15_000;
        if queue {
            let _ = model.update(Msg::Screen(Action::ToggleQueue));
        }
        let target = Target(name, None);
        let (_, captured, messages) =
            interact(&renderer, view(&model, &window), target, Button::Left, area);
        assert!(captured);
        let [message]: [_; 1] = messages.try_into().expect("single artist action");
        let _ = model.update(message);
        assert!(!model.fullscreen.open());
        assert_eq!(model.catalog.query, name);
        assert!(model.catalog.target() == &Page::Search(name.into()));
        assert!(model.player.playing);
        assert_eq!(model.player.queue.index, 0);
        assert_eq!(model.player.position, 15_000);
    }
}

#[tokio::test]
async fn gap_between_queue_rows_does_not_trigger_playback() {
    let renderer = renderer().await;
    let (_temp, mut model) = expanded();
    let _ = model.update(Msg::Screen(Action::ToggleQueue));
    let window = chrome::Window::default();
    let (second, _) = click(&renderer, view(&model, &window), "2", Button::Left);
    let gap = Point::new(second.x, second.y - crate::app::fullscreen::QUEUE_ROW / 2.0);
    let (_, captured, messages) = interact(
        &renderer,
        view(&model, &window),
        Target("queue gap", Some(gap)),
        Button::Left,
        AREA,
    );
    assert!(!captured && messages.is_empty());
}

#[tokio::test]
async fn queue_rows_and_clear_dispatch_distinct_playback_actions() {
    let renderer = renderer().await;
    let (_temp, mut model) = expanded();
    let _ = model.update(Msg::Screen(Action::ToggleQueue));
    let window = chrome::Window::default();
    let press = |label: &str| click(&renderer, view(&model, &window), label, Button::Left).1;
    assert!(matches!(
        press("Первая").as_slice(),
        [Msg::Player(Player::Key(MediaKey::Toggle))]
    ));
    assert!(matches!(
        press("Вторая").as_slice(),
        [Msg::Player(Player::SelectQueued(1))]
    ));
    assert!(matches!(
        press(&icons::PLAYLIST_REMOVE.to_string()).as_slice(),
        [Msg::Player(Player::Clear)]
    ));
}
