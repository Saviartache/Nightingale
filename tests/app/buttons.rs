use super::{
    Dialog, Library, Model, Msg, Page, Player, Transfer, View, catalog, glyph, icons, view,
};
use crate::app::{Bootstrap, chrome};
use crate::core::Track;
use crate::downloads::Download;
use crate::storage::Storage;
pub(super) use dialog_frame::frame_actions;
pub(super) use render::renderer;
use std::sync::Arc;
use uikit::mouse::{Button, Cursor, Event as Mouse};
use uikit::testing::widget::{Id, Operation, Tree};
use uikit::testing::{Layout, Shell, clipboard, layout::Limits};
use uikit::{Event, Point, Rectangle, Renderer, Size};

#[path = "dialog/frame.rs"]
mod dialog_frame;
#[path = "fullscreen_controls.rs"]
mod fullscreen_controls;
#[path = "icon_geometry.rs"]
mod icon_geometry;
#[path = "keycaps.rs"]
mod keycaps;
#[path = "language.rs"]
mod language;
#[path = "list_spacing.rs"]
mod list_spacing;
#[path = "lyrics_view.rs"]
mod lyrics_view;
#[path = "mini_controls.rs"]
mod mini_controls;
#[path = "playback_indicator.rs"]
mod playback_indicator;
#[path = "provider_layout.rs"]
mod provider_layout;
#[path = "render.rs"]
mod render;
#[path = "scroll.rs"]
mod scroll;
#[path = "sidebar.rs"]
mod sidebar;

pub(super) const AREA: Size = Size::new(1137.0, 762.0);

struct Target<'a>(&'a str, Option<Point>);

impl Operation for Target<'_> {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn text(&mut self, _: Option<&Id>, bounds: Rectangle, text: &str) {
        if self.1.is_none() && text == self.0 {
            self.1 = Some(bounds.center());
        }
    }
}

pub(super) fn model() -> (tempfile::TempDir, Model) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (model, _) = Arc::new(boot).start().unwrap();
    (temp, model)
}

pub(super) fn click(
    renderer: &Renderer,
    view: View<'_>,
    label: &str,
    button: Button,
) -> (Point, Vec<Msg>) {
    let (point, captured, messages) = interact(renderer, view, Target(label, None), button, AREA);
    if button == Button::Left {
        assert!(captured, "uncaptured click on {label}");
    }
    (point, messages)
}

fn interact(
    renderer: &Renderer,
    mut view: View<'_>,
    mut target: Target<'_>,
    button: Button,
    area: Size,
) -> (Point, bool, Vec<Msg>) {
    let mut tree = Tree::new(view.as_widget());
    let limits = Limits::new(Size::ZERO, area);
    let widget = view.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &limits);
    let layout = Layout::new(&node);
    if target.1.is_none() {
        widget.operate(&mut tree, layout, renderer, &mut target);
    }
    let mut point = target.1.unwrap_or_else(|| panic!("missing {:?}", target.0));
    if point.y > layout.bounds().height {
        let mut reveal = scroll::Reveal(point);
        widget.operate(&mut tree, layout, renderer, &mut reveal);
        point = reveal.0;
    }
    assert!(layout.bounds().contains(point));
    let (captured, messages) = click_at(renderer, &mut view, &mut tree, layout, point, button);
    (point, captured, messages)
}

fn click_at(
    renderer: &Renderer,
    view: &mut View<'_>,
    tree: &mut Tree,
    layout: Layout<'_>,
    point: Point,
    button: Button,
) -> (bool, Vec<Msg>) {
    let mut messages = Vec::new();
    let mut captured = false;
    for event in [Mouse::ButtonPressed(button), Mouse::ButtonReleased(button)] {
        let mut shell = Shell::new(&mut messages);
        view.as_widget_mut().update(
            tree,
            &Event::Mouse(event),
            layout,
            Cursor::Available(point),
            renderer,
            &mut clipboard::Null,
            &mut shell,
            &layout.bounds(),
        );
        if matches!(event, Mouse::ButtonPressed(_)) {
            captured = shell.is_event_captured();
        }
    }
    (captured, messages)
}

fn remote_track() -> Track {
    Download::direct("https://example.org/song.flac")
        .unwrap()
        .track
}

#[tokio::test]
async fn player_artist_click_uses_the_full_name_and_ignores_the_provider_fallback() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let track = remote_track();
    let provider = model.providers.find(&track.provider).unwrap().name();
    model.player.queue.push(track);
    let (_, captured, messages) = interact(
        &renderer,
        super::player::bar(&model),
        Target(provider, None),
        Button::Left,
        AREA,
    );
    assert!(!captured && messages.is_empty());

    let name = ["Очень длинное имя исполнителя"; 5].join(" ");
    model.player.queue.tracks[0].artist.clone_from(&name);
    let (_, messages) = click(&renderer, super::player::bar(&model), &name, Button::Left);
    let [message]: [_; 1] = messages.try_into().expect("single artist action");
    let _ = model.update(message);
    assert_eq!(model.catalog.query, name);
    assert!(model.catalog.target() == &Page::Search(name.as_str().into()));
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn corner_press_starts_resizing_without_a_preceding_hover() {
    let renderer = renderer().await;
    for (mini, size) in [(false, AREA), (true, crate::platform::desktop::MINI_SIZE)] {
        let mut window = chrome::Window::default();
        let id = uikit::window::Id::unique();
        let _ = window.update(chrome::Action::Open(id, size));
        window.mini = mini;
        window.mini_layout = mini;
        let frame = super::frame(&window, super::startup(None));
        let corner = Point::new(size.width - 6.0, size.height - 6.0);
        let target = Target("resize grip", Some(corner));
        let (_, captured, messages) = interact(&renderer, frame.into(), target, Button::Left, size);
        assert!(captured);
        for message in messages {
            if let Msg::Window(action) = message {
                let _ = window.update(action);
            }
        }
        assert!(window.tracking());
        let outside = Point::new(size.width + 90.0, size.height + 70.0);
        assert_eq!(window.update(chrome::Action::Cursor(outside)).units(), 1);
        let _ = window.update(chrome::Action::Unfocused);
        assert!(!window.tracking());
    }
}

#[tokio::test]
async fn sidebar_labels_navigate_in_vertical_order() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.push(remote_track());
    let count = model.providers.services().count();
    let area = Size::new(AREA.width, AREA.height + 34.0 * count as f32);
    if count > 6 {
        let sidebar = super::sidebar::view(&model).unwrap();
        let (_, actions) = click(&renderer, sidebar, "Все сервисы", Button::Left);
        let [action] = actions.try_into().expect("single expand action");
        let _ = model.update(action);
    }
    let mut previous_y = 0.0;
    let mut check = |label: &str, page: Page| {
        let sidebar = super::sidebar::view(&model).unwrap();
        let (point, captured, messages) =
            interact(&renderer, sidebar, Target(label, None), Button::Left, area);
        assert!(captured, "uncaptured click on {label}");
        assert!(point.y > previous_y, "expected a separate row for {label}");
        assert!(matches!(messages.as_slice(), [Msg::Navigate(target)] if *target == page));
        previous_y = point.y;
    };
    check("Главная", Page::Home);
    check("Медиатека", Page::Library);
    check("Избранное", Page::Favorites);
    let mut services: Vec<_> = model.providers.services().collect();
    services.sort_by_key(|service| service.name().to_lowercase());
    for service in services {
        check(service.name(), Page::Service(service.id()));
    }
    check("История", Page::History);
    check("Очередь", Page::Queue);
    check("Загрузки", Page::Downloads);
    check("Скачано", Page::Downloaded);
    check("Настройки", Page::Settings);
}

#[tokio::test]
async fn sidebar_new_playlist_aligns_with_playlists_and_opens_dialog() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.playlists.push((1, "Mix".into()));
    model.catalog.quick_access.push(0);
    let press = |label: &str| {
        let sidebar = super::sidebar::view(&model).unwrap();
        click(&renderer, sidebar, label, Button::Left)
    };
    let (playlist, _) = press("Mix");
    let (create, messages) = press("Новый плейлист");
    assert_eq!(create.x, playlist.x);
    assert!(create.y > playlist.y);
    assert!(matches!(
        messages.as_slice(),
        [Msg::Dialog(Some(Dialog::Playlist))]
    ));
}

#[tokio::test]
async fn toolbar_icons_dispatch_actions_and_keep_busy_import_disabled() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let window = chrome::Window::default();
    model.catalog.tracks.push(remote_track());
    let press = |symbol: char| {
        let panel = view(&model, &window);
        click(&renderer, panel, &symbol.to_string(), Button::Left)
    };
    let (link, messages) = press(glyph::LINK);
    assert!(matches!(
        messages.as_slice(),
        [Msg::Dialog(Some(Dialog::Link))]
    ));
    let (folder, messages) = press(glyph::FOLDER_OPEN);
    assert!(matches!(messages.as_slice(), [Msg::Library(Library::Pick)]));
    let (play, messages) = press(icons::PLAY);
    assert!(matches!(
        messages.as_slice(),
        [Msg::Player(Player::Play(0))]
    ));
    assert!(link.x < folder.x && folder.y < play.y);
    assert!((folder.x - play.x).abs() < 1.0);
    model.importing = 1;
    let (busy, captured, messages) = interact(
        &renderer,
        view(&model, &window),
        Target(&glyph::SPINNER.to_string(), None),
        Button::Left,
        AREA,
    );
    assert_eq!(folder, busy);
    assert!(!captured && messages.is_empty());
}

#[tokio::test]
async fn playlist_and_track_clicks_start_at_the_top_of_each_row() {
    use uikit::control::CONTROL_HEIGHT;
    use uikit::layout::gap;

    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.playlists = vec![(1, "Mix".into()), (2, "Live".into())];
    model.catalog.tracks = vec![remote_track(); 2];
    for (name, page) in [("playlists", Page::Library), ("tracks", Page::History)] {
        model.catalog.page = page;
        for index in 0..2 {
            let top = CONTROL_HEIGHT + gap::SM + index as f32 * super::TRACK_ROW;
            for offset in [-1.0, 0.0] {
                let point = Point::new(CONTROL_HEIGHT / 2.0, top + offset);
                let (_, captured, _) = interact(
                    &renderer,
                    catalog::view(&model),
                    Target("row edge", Some(point)),
                    Button::Left,
                    AREA,
                );
                assert_eq!(captured, offset == 0.0, "{name} at {point:?}");
            }
        }
    }
}

#[tokio::test]
async fn playlist_and_queue_icons_act_on_the_track_or_whole_list() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let track = remote_track();
    model.catalog.tracks.push(track.clone());
    let action = |model: &Model, symbol: char| {
        let panel = catalog::view(model);
        click(&renderer, panel, &symbol.to_string(), Button::Left).1
    };
    assert!(matches!(
        action(&model, glyph::DOWNLOAD).as_slice(),
        [Msg::Transfer(Transfer::Queue(Some(0)))]
    ));
    assert!(matches!(
        action(&model, icons::PLAYLIST_PLUS).as_slice(),
        [Msg::Library(Library::ChoosePlaylist(0))]
    ));
    assert!(matches!(
        action(&model, glyph::PLUS).as_slice(),
        [Msg::Player(Player::Append(0))]
    ));
    model.catalog.page = Page::Queue;
    model.player.queue.push(track);
    assert!(matches!(
        action(&model, glyph::DOWNLOAD).as_slice(),
        [Msg::Transfer(Transfer::Queue(None))]
    ));
    assert!(matches!(
        action(&model, glyph::SAVE).as_slice(),
        [Msg::Dialog(Some(Dialog::CopyPlaylist))]
    ));
    assert!(matches!(
        action(&model, icons::PLAYLIST_REMOVE).as_slice(),
        [Msg::Player(Player::Clear)]
    ));
}

#[tokio::test]
async fn settings_keep_button_icons_without_decorative_glyphs() {
    let renderer = renderer().await;
    let (_temp, model) = model();
    let mut panel = super::settings::view(&model);
    let mut tree = Tree::new(panel.as_widget());
    let widget = panel.as_widget_mut();
    let node = widget.layout(&mut tree, &renderer, &Limits::new(Size::ZERO, AREA));
    let mut cache = Target("Кеш", None);
    widget.operate(&mut tree, Layout::new(&node), &renderer, &mut cache);
    assert!(cache.1.is_none());
    let providers = model
        .providers
        .registered_remote()
        .map(|service| service.icon().unwrap_or(glyph::LINK));
    for symbol in [
        glyph::BOLT,
        icons::QUEUE,
        icons::PLAYLIST_PLAY,
        icons::HOME,
        icons::THEME_LIGHT_DARK,
    ]
    .into_iter()
    .chain(providers)
    {
        let label = symbol.to_string();
        let mut target = Target(&label, None);
        widget.operate(&mut tree, Layout::new(&node), &renderer, &mut target);
        assert!(target.1.is_none(), "unexpected settings icon {symbol:?}");
    }

    let inset = uikit::window::frame::INSET;
    let point = Point::new(
        AREA.width - inset - 18.0,
        inset + uikit::window::HEADER_HEIGHT * 0.5,
    );
    let root = super::frame(&chrome::Window::default(), panel);
    let (_, captured, messages) = interact(
        &renderer,
        root.into(),
        Target("theme", Some(point)),
        Button::Left,
        AREA,
    );
    assert!(captured);
    assert!(matches!(messages.as_slice(), [Msg::NextTheme]));
}

#[tokio::test]
async fn settings_actions_align_with_the_right_edge_at_different_widths() {
    let renderer = renderer().await;
    let (_temp, model) = model();
    let step = uikit::control::CONTROL_HEIGHT + uikit::layout::gap::SM;
    for width in [640.0, AREA.width] {
        let press = |symbol: char| {
            let (point, captured, messages) = interact(
                &renderer,
                super::settings::view(&model),
                Target(&symbol.to_string(), None),
                Button::Left,
                Size::new(width, 1400.0),
            );
            assert!(captured);
            (point, messages)
        };
        let (copy, _) = press(glyph::COPY);
        let (export, backup) = press(icons::DATABASE_EXPORT);
        let (import, restore) = press(icons::DATABASE_IMPORT);
        let (broom, clear) = press(icons::BROOM);
        assert_eq!(broom.x, copy.x);
        assert_eq!(import, Point::new(broom.x - step, broom.y));
        assert_eq!(export, Point::new(import.x - step, broom.y));
        assert!(matches!(backup.as_slice(), [Msg::Library(Library::Backup)]));
        assert!(matches!(
            restore.as_slice(),
            [Msg::Dialog(Some(Dialog::Restore))]
        ));
        assert!(matches!(
            clear.as_slice(),
            [Msg::Library(Library::ClearCache)]
        ));
        if !model.filters.is_empty() {
            let (refresh, messages) = press(glyph::REFRESH);
            assert_eq!(refresh.x, copy.x);
            assert!(matches!(messages.as_slice(), [Msg::RefreshRules]));
        }
    }
}
