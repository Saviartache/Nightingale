use super::super::dialog::show;
use super::*;
use uikit::tokens::type_scale;
use uikit::{Theme, mouse::Interaction};

pub(in crate::app::ui) fn frame_actions(renderer: &Renderer, view: View<'_>) -> Vec<Msg> {
    frame_buttons(renderer, view)
        .into_iter()
        .map(|(_, action)| action)
        .collect()
}

fn frame_buttons(renderer: &Renderer, mut view: View<'_>) -> Vec<(Point, Msg)> {
    let mut tree = Tree::new(view.as_widget());
    let limits = Limits::new(Size::ZERO, AREA);
    let node = view.as_widget_mut().layout(&mut tree, renderer, &limits);
    let layout = Layout::new(&node);
    let panel = layout.child(0).child(0).bounds();
    let y = panel.y + panel.height - type_scale::BODY;
    let mut actions = Vec::new();
    let mut start = None;
    // The modal draws its labels directly. Click once per contiguous pointer region.
    for offset in 0..panel.width as usize {
        let point = Point::new(panel.x + offset as f32, y);
        let cursor = Cursor::Available(point);
        let pointer =
            view.as_widget()
                .mouse_interaction(&tree, layout, cursor, &layout.bounds(), renderer)
                == Interaction::Pointer;
        if pointer {
            start.get_or_insert(point);
        } else if let Some(first) = start.take() {
            let (captured, messages) =
                click_at(renderer, &mut view, &mut tree, layout, first, Button::Left);
            assert!(captured, "uncaptured frame click at {first:?}");
            let [action] = messages.try_into().expect("single frame action");
            let center = Point::new((first.x + point.x - 1.0) / 2.0, y);
            actions.push((center, action));
        }
    }
    actions
}

#[tokio::test]
async fn track_frame_icons_are_legible_and_centered() {
    let mut renderer = renderer().await;
    let (_temp, model) = model();
    let track = Track {
        artist: "Луна".into(),
        album: "Ночь".into(),
        ..remote_track()
    };
    let dialog = Dialog::Details(Box::new(track));
    let panel = || show(&model, &dialog, 0.0);
    let buttons = frame_buttons(&renderer, panel());
    let [_, icons @ .., _] = buttons.as_slice() else {
        panic!("missing frame buttons");
    };
    assert_eq!(icons.len(), 4);
    // The lower edge of the hit area extends past the panel into the backdrop.
    let artist = icons[0].0;
    let point = Point::new(artist.x, artist.y + type_scale::BODY + 1.0);
    let edge = Target("", Some(point));
    let (_, captured, messages) = interact(&renderer, panel(), edge, Button::Left, AREA);
    assert!(captured);
    assert!(matches!(
        messages.as_slice(),
        [Msg::Navigate(Page::Artist(_))]
    ));

    for scale in [1, 2] {
        let times = [(0, Cursor::Unavailable), (500, Cursor::Unavailable)];
        let [_, (frame, _)] =
            render::snapshots(&mut renderer, panel(), AREA, &Theme::Dark, scale, times);
        for &(point, _) in icons {
            check_icon(&frame, point, scale);
        }
    }
}

fn check_icon(frame: &image::RgbaImage, point: Point, scale: u32) {
    let cx = (point.x * scale as f32).round() as u32;
    let y = (point.y * scale as f32).round() as u32;
    // Sample the uninterrupted section of the bottom border between the actions and Esc.
    let cy = (y - 6 * scale..y + 10 * scale)
        .max_by_key(|&row| frame[(frame.width() / 2, row)][0])
        .unwrap();
    let radius = 8 * scale;
    let (mut left, mut right, mut top, mut bottom) = (u32::MAX, 0, u32::MAX, 0);
    for y in cy - radius..cy + radius {
        for x in cx - radius..cx + radius {
            if frame[(x, y)][0] > 80 {
                left = left.min(x);
                right = right.max(x);
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
    }
    assert!(left <= right, "missing icon at {point:?}");
    let extent = (right - left).max(bottom - top) + 1;
    assert!(
        extent.abs_diff(11 * scale) <= 2 * scale,
        "{extent}px icon at {point:?} at {scale}x"
    );
    assert!((left + right).abs_diff(2 * cx) <= 3 * scale, "{point:?}");
    assert!((top + bottom).abs_diff(2 * cy) <= 3 * scale, "{point:?}");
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
