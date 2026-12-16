use super::super::{downloads, settings};
use super::*;
use crate::app::fullscreen::{Action, QUEUE_ROW};
use crate::platform::MediaKey;
use uikit::layout::gap;

#[derive(Default)]
struct Measurements {
    divider: Rectangle,
    first: Rectangle,
    content: Rectangle,
    height: f32,
}

impl Operation for Measurements {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn container(&mut self, _: Option<&Id>, bounds: Rectangle) {
        if bounds.height == 1.0 && bounds.width > self.divider.width {
            self.divider = bounds;
        }
        if bounds != self.content && bounds.height == self.height && bounds.width > self.first.width
        {
            self.first = bounds;
        }
    }

    fn scrollable(
        &mut self,
        _: Option<&Id>,
        _: Rectangle,
        content: Rectangle,
        _: uikit::Vector,
        _: &mut dyn uikit::testing::widget::operation::Scrollable,
    ) {
        // A one-item column has the same height as its only row.
        self.content = content;
    }
}

fn measure(renderer: &Renderer, mut view: View<'_>, height: f32) -> Measurements {
    let mut tree = Tree::new(view.as_widget());
    let widget = view.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, AREA));
    let mut measurement = Measurements {
        height,
        ..Measurements::default()
    };
    widget.operate(&mut tree, Layout::new(&node), renderer, &mut measurement);
    measurement
}

#[tokio::test]
async fn favorites_toolbar_has_equal_gaps_above_and_below_play() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let window = chrome::Window::default();
    model.catalog.page = Page::Favorites;
    model.catalog.tracks.push(remote_track());

    let [folder, play, sort] = [glyph::FOLDER_OPEN, icons::PLAY, glyph::ARROW_UP].map(|symbol| {
        let panel = view(&model, &window);
        click(&renderer, panel, &symbol.to_string(), Button::Left).0
    });
    assert_eq!(sort.y - play.y, play.y - folder.y);
}

fn toolbar_gap(renderer: &Renderer, mut panel: View<'_>) -> f32 {
    let mut tree = Tree::new(panel.as_widget());
    let limits = Limits::new(Size::ZERO, AREA);
    let node = panel.as_widget_mut().layout(&mut tree, renderer, &limits);
    let mut layout = Layout::new(&node);
    // Settings scrolls the header and cards together.
    while layout.children().len() == 1 {
        layout = layout.child(0);
    }
    let toolbar = layout.child(0).bounds();
    layout.child(1).bounds().y - (toolbar.y + toolbar.height)
}

#[tokio::test]
async fn catalog_keeps_the_favorites_gap_above_scrollable_tracks_and_loading_rows() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.tracks = vec![remote_track(); 100];
    model.catalog.playlists.push((1, "Mix".into()));
    model.player.queue.push(remote_track());
    for (name, page) in [
        ("favorites", Page::Favorites),
        ("playlist", Page::Playlist(1, "Mix".into())),
        ("library", Page::Library),
        ("home", Page::Home),
        ("history", Page::History),
        ("downloaded", Page::Downloaded),
        ("queue", Page::Queue),
        ("search", Page::Search("Mix".into())),
        ("service", Page::Service("hitmo")),
    ] {
        model.catalog.page = page;
        let distance = toolbar_gap(&renderer, catalog::view(&model));
        assert_eq!(distance, gap::SM, "{name}");
    }

    model.catalog.page = Page::Search("Mix".into());
    model.catalog.tracks.clear();
    model.catalog.show_loading = true;
    assert_eq!(toolbar_gap(&renderer, catalog::view(&model)), gap::SM);
}

#[tokio::test]
async fn downloads_and_settings_keep_the_favorites_gap_below_the_header() {
    let renderer = renderer().await;
    let (_temp, model) = model();
    assert_eq!(toolbar_gap(&renderer, downloads::view(&model)), gap::SM);
    assert_eq!(toolbar_gap(&renderer, settings::view(&model)), gap::SM);
}

#[tokio::test]
async fn playlist_rows_reach_both_edges_of_the_catalog() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Library;
    for count in [1, 100] {
        model.catalog.playlists = (1..=count).map(|id| (id, format!("Mix {id}"))).collect();
        let height = super::super::TRACK_ROW - gap::SM;
        let row = measure(&renderer, catalog::view(&model), height).first;
        assert_eq!(row.x, 0.0);
        assert_eq!(row.width, AREA.width);
        let point = Point::new(AREA.width - 1.0, row.center_y());
        let (_, _, messages) = interact(
            &renderer,
            catalog::view(&model),
            Target("playlist edge", Some(point)),
            Button::Left,
            AREA,
        );
        assert!(matches!(
            messages.as_slice(),
            [Msg::Navigate(Page::Playlist(1, _))]
        ));
    }
}

#[tokio::test]
async fn track_playback_reaches_from_the_cover_to_the_details_button() {
    use uikit::control::CONTROL_HEIGHT;

    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.tracks = vec![remote_track(); 2];
    model.catalog.tracks[1].duration_ms = 188_000;
    for width in [640.0, AREA.width] {
        let area = Size::new(width, AREA.height);
        let labels = render::labels(&renderer, catalog::view(&model), area);
        let bounds = |label: &str| labels.0.iter().rfind(|(s, _)| s == label).unwrap().1;
        let cover = bounds(&icons::MUSIC_NOTE.to_string());
        let title = bounds(&model.catalog.tracks[1].title);
        assert_eq!(cover.center_x(), title.x / 2.0);
        let duration = bounds("3:08");
        let info = bounds(&glyph::INFO_CIRCLE.to_string());
        assert!(info.x > duration.x && info.center_y() == duration.center_y());
        let play = icons::PLAY.to_string();
        assert_eq!(labels.0.iter().filter(|(s, _)| *s == play).count(), 1);
        let press = |x| {
            let point = Point::new(x, duration.center_y());
            interact(
                &renderer,
                catalog::view(&model),
                Target("second track", Some(point)),
                Button::Left,
                area,
            )
            .2
        };
        let edge = info.center_x() - CONTROL_HEIGHT / 2.0;
        for x in [1.0, width / 2.0, duration.center_x(), edge - 1.0] {
            assert!(matches!(
                press(x).as_slice(),
                [Msg::Player(Player::Play(1))]
            ));
        }
        assert!(matches!(press(edge).as_slice(), [Msg::Details(1)]));
        assert!(matches!(
            press(bounds(&icons::STAR.to_string()).center_x()).as_slice(),
            [Msg::Library(Library::Favorite(1))]
        ));
    }
}

#[tokio::test]
async fn queue_rows_match_the_divider_with_or_without_a_scrollbar() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let window = chrome::Window::default();
    model.player.queue.push(remote_track());
    let _ = model.update(Msg::Fullscreen);
    let _ = model.update(Msg::Screen(Action::ToggleQueue));
    for count in [1, 100] {
        model.player.queue.tracks.resize(count, remote_track());
        let bounds = measure(&renderer, view(&model, &window), QUEUE_ROW);
        let row = bounds.first;
        assert!(bounds.divider.width > 200.0);
        assert_eq!(row.x, bounds.divider.x);
        assert_eq!(row.width, bounds.divider.width);
        let point = Point::new(row.x + row.width - 1.0, row.center_y());
        let (_, _, messages) = interact(
            &renderer,
            view(&model, &window),
            Target("queue edge", Some(point)),
            Button::Left,
            AREA,
        );
        assert!(matches!(
            messages.as_slice(),
            [Msg::Player(Player::Key(MediaKey::Toggle))]
        ));
        let gutter = Point::new(row.x + row.width + gap::SM / 2.0, row.center_y());
        let (_, captured, messages) = interact(
            &renderer,
            view(&model, &window),
            Target("queue scrollbar", Some(gutter)),
            Button::Left,
            AREA,
        );
        assert_eq!(captured, count > 1);
        assert!(messages.is_empty());
    }
}
