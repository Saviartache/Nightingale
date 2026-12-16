use super::super::buttons::{AREA, click, frame_actions, model, renderer};
use super::*;
use crate::app::catalog::{Filter, Rule, Sort};
use crate::downloads::Download;
use uikit::control::CONTROL_HEIGHT;
use uikit::keyboard::{self, Key, key};
use uikit::mouse::{Button, Cursor};
use uikit::testing::widget::{Id, Operation, Tree, operation};
use uikit::testing::{Layout, Shell, clipboard, layout::Limits};
use uikit::{Event, Rectangle, Renderer, Size};

#[path = "dialog/providers.rs"]
mod providers;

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
    press_key(
        renderer,
        model,
        dialog,
        (key::Named::Enter, key::Code::Enter),
        keyboard::Modifiers::NONE,
    )
}

fn press_key(
    renderer: &Renderer,
    model: &Model,
    dialog: &Dialog,
    (named, code): (key::Named, key::Code),
    modifiers: keyboard::Modifiers,
) -> Vec<Msg> {
    let mut view = show(model, dialog, 0.0);
    let mut tree = Tree::new(view.as_widget());
    let widget = view.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, AREA));
    let input = match dialog {
        Dialog::Artists => Some("playlist-artist"),
        Dialog::Account(..) => Some("provider-token"),
        Dialog::BaseUrl(..) => Some("provider-url"),
        Dialog::Link => Some("track-link"),
        _ => None,
    };
    if let Some(id) = input {
        let mut focus = operation::focusable::focus(Id::new(id));
        widget.operate(&mut tree, Layout::new(&node), renderer, &mut focus);
    }
    let event = Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(named),
        modified_key: Key::Named(named),
        physical_key: key::Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers,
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
async fn update_confirmation_shows_both_versions_and_requires_enter_or_click() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let dialog = Dialog::Update("9.10.11".into());
    for language in Language::ALL {
        model.config.language = language;
        let body = content(&renderer, &model, &dialog);
        assert_eq!(
            body.labels,
            [
                concat!("Nightingale v", env!("CARGO_PKG_VERSION"), " → v9.10.11"),
                language.update_restart(),
            ]
        );
        assert!(matches!(
            press_enter(&renderer, &model, &dialog).as_slice(),
            [Msg::Updates(crate::app::updates::Action::Install)]
        ));
        let actions = frame_actions(&renderer, show(&model, &dialog, 0.0));
        assert!(
            actions.iter().any(|message| matches!(
                message,
                Msg::Updates(crate::app::updates::Action::Install)
            ))
        );
        assert!(actions.iter().any(|m| matches!(m, Msg::Dialog(None))));
    }
}

#[tokio::test]
async fn artist_dialog_resets_playlist_filters_with_alt_f2_while_typing() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Favorites;
    model.catalog.tracks.push(Track {
        artist: "Луна".into(),
        ..Track::default()
    });
    for action in [
        Filter::Query("Лето".into()),
        Filter::Sort(Sort::Duration),
        Filter::Favorites,
        Filter::Artist(Some("Луна".into())),
        Filter::OpenArtists,
        Filter::FindArtist("лу".into()),
    ] {
        let _ = model.update(Msg::Filter(action));
    }
    let dialog = model.dialog.as_ref().unwrap();
    assert!(matches!(
        press_enter(&renderer, &model, dialog).as_slice(),
        [Msg::Filter(Filter::Artist(Some(name)))] if name == "Луна"
    ));
    let f2 = (key::Named::F2, key::Code::F2);
    assert!(press_key(&renderer, &model, dialog, f2, keyboard::Modifiers::NONE).is_empty());
    let messages = press_key(&renderer, &model, dialog, f2, keyboard::Modifiers::ALT);
    assert!(matches!(messages.as_slice(), [Msg::Filter(Filter::Reset)]));
    let body = content(&renderer, &model, dialog);
    assert_eq!(body.labels, ["Луна"]);
    assert_eq!(body.fields[0].0, "лу");
    let _ = model.update(messages.into_iter().next().unwrap());
    assert!(model.dialog.is_none());
    assert_eq!(model.catalog.filters.rule, Rule::default());
    assert!(model.catalog.filters.picker.query.is_empty());
    assert_eq!(model.row_count(), 1);
}

#[tokio::test]
async fn empty_forms_show_only_a_single_blank_full_width_field() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    for dialog in [
        Dialog::Playlist,
        Dialog::SmartPlaylist,
        Dialog::CopyPlaylist,
        Dialog::Link,
        Dialog::Account("yandex", String::new()),
        Dialog::BaseUrl("hitmo", String::new()),
        Dialog::BaseUrl("zaycev", String::new()),
    ] {
        let _ = model.show_dialog(Some(dialog.clone()));
        let body = content(&renderer, &model, &dialog);
        let [(placeholder, field)] = body.fields.as_slice() else {
            panic!("expected one input");
        };
        assert!(body.labels.is_empty(), "{:?}", body.labels);
        assert!(placeholder.is_empty(), "{placeholder}");
        assert_eq!(field.height, CONTROL_HEIGHT);
        assert_eq!(field.center_y(), AREA.height / 2.0);
        assert_eq!(field.width, 484.0);
        assert_eq!(field.center_x(), AREA.width / 2.0);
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
    assert_eq!(details.fields[0].0, name);
    assert!(
        details.fields[1..]
            .iter()
            .all(|(value, _)| value.is_empty())
    );
    for symbol in [
        icons::PLAYLIST_PLUS,
        icons::PLAYLIST_MINUS,
        glyph::PAPERCLIP,
    ] {
        assert!(!details.labels.contains(&symbol.to_string()));
    }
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
    let format = options.common[0].label(model.config.language);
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
