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
        _: iced::Vector,
        _: &mut dyn iced::advanced::widget::operation::Scrollable,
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

#[tokio::test]
async fn playlist_filters_leave_a_gap_above_the_scrollable_tracks() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Playlist(1, "Mix".into());
    model.catalog.tracks = vec![remote_track(); 100];

    let mut panel = catalog::view(&model);
    let mut tree = Tree::new(panel.as_widget());
    let limits = Limits::new(Size::ZERO, AREA);
    let node = panel.as_widget_mut().layout(&mut tree, &renderer, &limits);
    let layout = Layout::new(&node);
    let toolbar = layout.child(0).bounds();
    let tracks = layout.child(1).bounds();
    assert_eq!(tracks.y - (toolbar.y + toolbar.height), gap::SM);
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
