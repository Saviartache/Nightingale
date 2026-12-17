use super::super::{settings, startup};
use super::*;
use crate::app::preferences::Action;
use crate::i18n::Language::{self, En, Ru};
use uikit::Vector;
use uikit::layout::gap;

fn select_language(renderer: &Renderer, model: &Model, language: Language) -> Msg {
    let mut panel = settings::view(model);
    let mut tree = Tree::new(panel.as_widget());
    let widget = panel.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, AREA));
    let layout = Layout::new(&node);
    let mut labels = render::Labels::default();
    widget.operate(&mut tree, layout, renderer, &mut labels);
    let caption = model.config.language.language();
    let (_, label) = labels.0.iter().find(|(text, _)| text == caption).unwrap();
    let field = Point::new(label.x + label.width + gap::SM + 24.0, label.center_y());
    let viewport = layout.bounds();
    widget.update(
        &mut tree,
        &Event::Mouse(Mouse::ButtonPressed(Button::Left)),
        layout,
        Cursor::Available(field),
        renderer,
        &mut clipboard::Null,
        &mut Shell::new(&mut Vec::new()),
        &viewport,
    );
    let mut overlay = widget
        .overlay(&mut tree, layout, renderer, &viewport, Vector::ZERO)
        .expect("language menu");
    let menu = overlay.as_overlay_mut();
    let node = menu.layout(renderer, viewport.size());
    let y = field.y + uikit::control::CONTROL_HEIGHT / 2.0 + gap::XS;
    let position = Point::new(field.x, y + if language == En { 12.0 } else { 36.0 });
    let mut messages = Vec::new();
    for event in [
        Mouse::CursorMoved { position },
        Mouse::ButtonPressed(Button::Left),
    ] {
        menu.update(
            &Event::Mouse(event),
            Layout::new(&node),
            Cursor::Available(position),
            renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
        );
    }
    let [msg]: [_; 1] = messages.try_into().expect("one language selection");
    assert!(matches!(msg, Msg::Preference(Action::Language(l)) if l == language));
    msg
}

fn check_english(renderer: &Renderer, panel: View<'_>, expected: &[&str]) {
    let labels = render::labels(renderer, panel, AREA);
    let text: Vec<_> = labels.0.iter().map(|(value, _)| value.as_str()).collect();
    assert!(!text.is_empty());
    for value in expected {
        assert!(text.contains(value), "{value} missing in {text:?}");
    }
    for value in text {
        assert!(
            !value.contains(|c| matches!(c, 'А'..='я' | 'ё' | 'Ё')),
            "{value}"
        );
    }
}

#[tokio::test]
async fn language_picker_updates_open_settings_and_existing_notifications() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Settings;
    model.notice = Some((true, "Нет аудиоданных".into()));
    let window = chrome::Window::default();
    let _ = model.update(select_language(&renderer, &model, En));
    check_english(
        &renderer,
        view(&model, &window),
        &[
            "Settings",
            "Language",
            "Providers",
            "Error",
            "No audio data",
        ],
    );
    let _ = model.update(select_language(&renderer, &model, Ru));
    let labels = render::labels(&renderer, view(&model, &window), AREA);
    for label in [
        "Настройки",
        "Язык",
        "Провайдеры",
        "Ошибка",
        "Нет аудиоданных",
    ] {
        assert!(labels.0.iter().any(|(text, _)| text == label), "{label}");
    }
}

#[tokio::test]
async fn english_pages_dialogs_and_startup_errors_use_the_same_language() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.config.language = En;
    let window = chrome::Window::default();
    for (page, heading) in [
        (Page::Home, "New for you"),
        (Page::AllTracks, "All tracks"),
        (Page::Library, "My playlists"),
        (Page::Favorites, "Favorites"),
        (Page::History, "Recently played"),
        (Page::Downloaded, "Downloaded"),
        (Page::Downloads, "Downloads"),
        (Page::Queue, "Queue"),
        (Page::Search("example".into()), "Search results"),
    ] {
        model.catalog.page = page;
        check_english(&renderer, view(&model, &window), &[heading]);
    }
    // The modal paints its title directly. A pending error exercises the text in every body.
    model.notice = Some((true, "Слишком длинное значение".into()));
    for dialog in [
        Dialog::Artists,
        Dialog::Playlist,
        Dialog::SmartPlaylist,
        Dialog::AddAlbum,
        Dialog::CopyPlaylist,
        Dialog::ClearHistory,
        Dialog::Restore,
        Dialog::Link,
        Dialog::Details(Box::new(remote_track())),
    ] {
        model.dialog = Some(dialog);
        check_english(
            &renderer,
            view(&model, &window),
            &["Error", "This value is too long"],
        );
    }
    check_english(
        &renderer,
        startup(Some(&(En, "Не удалось открыть настройки".into()))),
        &["Couldn’t open your library", "Couldn’t open settings"],
    );
}
