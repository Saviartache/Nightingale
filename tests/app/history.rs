use super::buttons::{click, model, renderer};
use super::{Dialog, Library, Msg, Page, glyph, icons, view};
use crate::app::chrome;
use crate::downloads::Download;
use uikit::mouse::Button;

#[tokio::test]
async fn history_header_matches_search_spacing_and_asks_before_clearing() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let window = chrome::Window::default();
    let track = Download::direct("https://example.org/song.flac")
        .unwrap()
        .track;
    model.catalog.page = Page::History;
    model.catalog.tracks.push(track.clone());
    let press = |symbol: char| {
        let panel = view(&model, &window);
        click(&renderer, panel, &symbol.to_string(), Button::Left)
    };
    let (link, _) = press(glyph::LINK);
    let (folder, _) = press(glyph::FOLDER_OPEN);
    let (play, _) = press(icons::PLAY);
    let spacing = folder.x - link.x;
    assert!(((play.y - folder.y) - spacing).abs() < 1.0);
    let (trash, messages) = press(glyph::TRASH);
    assert!(((play.x - trash.x) - spacing).abs() < 1.0);
    assert!((play.y - trash.y).abs() < 1.0);

    let [open]: [_; 1] = messages.try_into().expect("single history action");
    let _ = model.update(open.clone());
    assert!(matches!(model.dialog, Some(Dialog::ClearHistory)));
    let _ = model.update(Msg::Escape);
    let confirm = Msg::Library(Library::ClearHistory);
    assert_eq!(model.update(confirm.clone()).units(), 0);
    assert_eq!(model.rows(), &[track]);

    let _ = model.update(open);
    assert!(model.update(confirm).units() > 0);
    assert!(model.dialog.is_none());
}
