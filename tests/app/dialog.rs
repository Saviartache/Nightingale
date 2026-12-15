use super::super::buttons::{AREA, click, model, renderer};
use super::*;
use crate::downloads::Download;
use iced::advanced::widget::{Id, Operation, Tree, operation};
use iced::advanced::{Layout, Shell, clipboard, layout::Limits};
use iced::keyboard::{self, Key, key};
use iced::mouse::{Button, Cursor};
use iced::{Event, Rectangle, Renderer, Size};
use uikit::control::CONTROL_HEIGHT;

#[derive(Default)]
struct Content {
    fields: Vec<(String, Rectangle)>,
    labels: Vec<String>,
}

impl Operation for Content {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn text_input(
        &mut self,
        _: Option<&Id>,
        bounds: Rectangle,
        field: &mut dyn operation::TextInput,
    ) {
        self.fields.push((field.text().to_owned(), bounds));
    }

    fn text(&mut self, _: Option<&Id>, bounds: Rectangle, value: &str) {
        if value.chars().nth(1).is_some() {
            assert!(bounds.height <= gap::XL, "wrapped label: {value}");
        }
        self.labels.push(value.to_owned());
    }
}

fn content(renderer: &Renderer, model: &Model, dialog: &Dialog) -> Content {
    let mut view = show(model, dialog, 0.0);
    let mut tree = Tree::new(view.as_widget());
    let widget = view.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, AREA));
    let mut content = Content::default();
    widget.operate(&mut tree, Layout::new(&node), renderer, &mut content);
    content
}

fn press_enter(renderer: &Renderer, model: &Model, dialog: &Dialog) -> Vec<Msg> {
    let mut view = show(model, dialog, 0.0);
    let mut tree = Tree::new(view.as_widget());
    let widget = view.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, AREA));
    let event = Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(key::Named::Enter),
        modified_key: Key::Named(key::Named::Enter),
        physical_key: key::Physical::Code(key::Code::Enter),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::NONE,
        text: None,
        repeat: false,
    });
    let mut messages = Vec::new();
    widget.update(
        &mut tree,
        &event,
        Layout::new(&node),
        Cursor::Unavailable,
        renderer,
        &mut clipboard::Null,
        &mut Shell::new(&mut messages),
        &Rectangle::with_size(AREA),
    );
    messages
}

#[tokio::test]
async fn playlist_and_link_forms_share_a_single_wide_input_row() {
    let renderer = renderer().await;
    let (_temp, model) = model();
    for dialog in [Dialog::Playlist, Dialog::CopyPlaylist, Dialog::Link] {
        let body = content(&renderer, &model, &dialog);
        let [(placeholder, field)] = body.fields.as_slice() else {
            panic!("expected one input");
        };
        assert_eq!(placeholder.lines().count(), 1);
        assert_eq!(field.height, CONTROL_HEIGHT);
        assert_eq!(field.center_y(), AREA.height / 2.0);
        let button = if matches!(dialog, Dialog::Link) {
            assert_eq!(body.labels, [glyph::DOWNLOAD.to_string()]);
            CONTROL_HEIGHT + gap::SM
        } else {
            assert!(body.labels.is_empty());
            0.0
        };
        assert_eq!(field.width + button, 484.0);
        assert_eq!(field.center_x() + button / 2.0, AREA.width / 2.0);
    }
}

#[tokio::test]
async fn add_track_shows_only_playlists_and_adds_to_the_clicked_one() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let dialog = Dialog::Add(Box::new(Track {
        title: "Название трека".into(),
        ..Track::default()
    }));
    let empty = content(&renderer, &model, &dialog);
    assert!(empty.fields.is_empty());
    assert_eq!(empty.labels, ["Сначала создайте плейлист в медиатеке"]);
    assert!(press_enter(&renderer, &model, &dialog).is_empty());

    let long = "Очень длинное название ".repeat(10);
    model.catalog.playlists = vec![(3, long.clone()), (12, "Дорога".into())];
    let body = content(&renderer, &model, &dialog);
    assert!(body.fields.is_empty());
    assert_eq!(body.labels, [long.as_str(), "Дорога"]);
    assert!(press_enter(&renderer, &model, &dialog).is_empty());
    let view = show(&model, &dialog, 0.0);
    let (_, messages) = click(&renderer, view, "Дорога", Button::Left);
    assert!(matches!(
        messages.as_slice(),
        [Msg::Library(Library::Add(12))]
    ));
}

#[tokio::test]
async fn confirmations_and_track_forms_keep_names_on_one_line() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let name = "Очень длинное название ".repeat(10);
    let track = Box::new(Track {
        title: name.clone(),
        ..Track::default()
    });
    model.catalog.page = Page::Playlist(3, name.clone());
    for dialog in [Dialog::Remove(track.clone()), Dialog::DeletePlaylist(3)] {
        let body = content(&renderer, &model, &dialog);
        assert_eq!(body.labels, [name.as_str()]);
    }
    let details = content(&renderer, &model, &Dialog::Details(track));
    assert_eq!(details.fields.len(), 3);
    for pair in details.fields.windows(2) {
        let (a, b) = (pair[0].1, pair[1].1);
        assert_eq!(a.width, b.width);
        assert_eq!(b.y - a.y, CONTROL_HEIGHT + gap::SM);
    }
    let history = content(&renderer, &model, &Dialog::ClearHistory);
    assert!(history.labels.is_empty());
    assert!(matches!(
        press_enter(&renderer, &model, &Dialog::ClearHistory).as_slice(),
        [Msg::Library(Library::ClearHistory)]
    ));
    assert_eq!(content(&renderer, &model, &Dialog::Restore).labels.len(), 1);
}

#[tokio::test]
async fn download_count_stays_out_of_the_quality_list_and_selection_is_explicit() {
    let renderer = renderer().await;
    let (_temp, model) = model();
    let tracks = (0..4)
        .map(|n| {
            Download::direct(&format!("https://example.org/{n}.flac"))
                .unwrap()
                .track
        })
        .collect();
    let options = Selection::resolve(model.providers.clone(), tracks)
        .await
        .unwrap();
    let format = options.common[0].label();
    let dialog = Dialog::Quality(Arc::new(options), None);
    let body = content(&renderer, &model, &dialog);
    assert_eq!(body.labels, ["Лучшее доступное качество", &format]);
    let (_, messages) = click(&renderer, show(&model, &dialog, 0.0), &format, Button::Left);
    let [Msg::Dialog(Some(chosen @ Dialog::Quality(selection, Some(0))))] = messages.as_slice()
    else {
        panic!("clicking a format should only select it");
    };
    assert_eq!(selection.len(), 4);
    assert!(matches!(
        press_enter(&renderer, &model, chosen).as_slice(),
        [Msg::Transfer(Transfer::Confirm(Some(0)))]
    ));
}
