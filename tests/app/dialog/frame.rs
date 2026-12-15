use super::super::dialog::show;
use super::*;
use iced::mouse::Interaction;
use uikit::tokens::type_scale;

pub(in crate::app::ui) fn frame_actions(renderer: &Renderer, mut view: View<'_>) -> Vec<Msg> {
    let mut tree = Tree::new(view.as_widget());
    let limits = Limits::new(Size::ZERO, AREA);
    let node = view.as_widget_mut().layout(&mut tree, renderer, &limits);
    let layout = Layout::new(&node);
    let panel = layout.child(0).child(0).bounds();
    let y = panel.y + panel.height - type_scale::BODY;
    let mut actions = Vec::new();
    let mut hovered = false;
    // The modal draws its labels directly. Click once per contiguous pointer region.
    for offset in 0..panel.width as usize {
        let point = Point::new(panel.x + offset as f32, y);
        let cursor = Cursor::Available(point);
        let pointer =
            view.as_widget()
                .mouse_interaction(&tree, layout, cursor, &layout.bounds(), renderer)
                == Interaction::Pointer;
        if pointer && !hovered {
            let (captured, messages) =
                click_at(renderer, &mut view, &mut tree, layout, point, Button::Left);
            assert!(captured, "uncaptured frame click at {point:?}");
            assert_eq!(messages.len(), 1, "frame click at {point:?}");
            actions.extend(messages);
        }
        hovered = pointer;
    }
    actions
}

#[tokio::test]
async fn dialog_frame_keeps_playlist_and_file_actions_separate() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Playlist(42, "Mix".into());
    let actions = |dialog: &Dialog| frame_actions(&renderer, show(&model, dialog, 0.0));
    assert!(matches!(
        actions(&Dialog::Link).as_slice(),
        [
            Msg::Library(Library::Link(false)),
            Msg::Library(Library::Link(true)),
            Msg::Dialog(None)
        ]
    ));

    let mut track = remote_track();
    let remote = Dialog::Details(Box::new(track.clone()));
    assert!(matches!(
        actions(&remote).as_slice(),
        [
            Msg::Library(Library::Edit),
            Msg::Dialog(Some(Dialog::Add(item))),
            Msg::Library(Library::Attach),
            Msg::Library(Library::Unlink(42, id)),
            Msg::Dialog(None)
        ] if item.id == track.id && *id == track.id
    ));
    track.local_path = Some("music/song.flac".into());
    let local = Dialog::Details(Box::new(track.clone()));
    assert!(matches!(
        actions(&local).as_slice(),
        [
            Msg::Library(Library::Edit),
            Msg::Dialog(Some(Dialog::Add(item))),
            Msg::Library(Library::Unlink(42, id)),
            Msg::Dialog(Some(Dialog::Remove(copy))),
            Msg::Dialog(None)
        ] if item.id == track.id && *id == track.id && copy.id == track.id
    ));
}

#[cfg(feature = "youtube")]
#[tokio::test]
async fn track_frame_fits_both_service_searches_alongside_playlist_actions() {
    use crate::plugins::providers::CatalogKind;

    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Playlist(42, "Mix".into());
    let track = Track {
        provider: "youtube".into(),
        artist: "Луна - Topic".into(),
        album: "Ночь".into(),
        ..Track::default()
    };
    let details = Dialog::Details(Box::new(track));
    let actions = frame_actions(&renderer, show(&model, &details, 0.0));
    let [
        Msg::Library(Library::Edit),
        Msg::Navigate(Page::Artist(artist)),
        Msg::Navigate(Page::Album(album, owner)),
        Msg::Dialog(Some(Dialog::Add(_))),
        Msg::Library(Library::Original),
        Msg::Library(Library::Attach),
        Msg::Library(Library::Unlink(42, _)),
        Msg::Navigate(Page::Search(by_artist)),
        Msg::Navigate(Page::Search(by_album)),
        Msg::Dialog(None),
    ] = actions.as_slice()
    else {
        panic!("missing track frame actions");
    };
    assert_eq!(artist, "Луна - Topic");
    assert_eq!(owner, artist);
    assert_eq!(album, "Ночь");
    assert_eq!(by_artist.scope.provider, Some("youtube"));
    assert_eq!(by_artist.scope.kind, Some(CatalogKind::Artist));
    assert_eq!(by_artist.text, "Луна");
    assert_eq!(by_album.scope.provider, Some("youtube"));
    assert_eq!(by_album.scope.kind, Some(CatalogKind::Album));
    assert_eq!(by_album.text, "Ночь");

    model.notice = Some((true, "Ошибка ввода".into()));
    let with_error = frame_actions(&renderer, show(&model, &details, 0.0));
    assert_eq!(with_error.len(), actions.len() + 1);
    assert!(matches!(
        with_error.as_slice(),
        [
            Msg::Library(Library::Edit),
            ..,
            Msg::Dismiss,
            Msg::Dialog(None)
        ]
    ));
}
