use super::*;
use crate::downloads::{Progress, Status};
use crate::plugins::providers::DirectProvider;

#[tokio::test]
async fn playlist_downloads_follow_the_visible_order_and_respect_empty_filters() {
    use crate::app::catalog::{Filter, Sort};

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _) = Arc::new(boot).start().unwrap();
    model.catalog.page = Page::Playlist(3, "Mix".into());
    model.catalog.tracks = ["C", "B", "A"]
        .map(|name| Track {
            artist: if name == "B" { "Guest" } else { "Band" }.into(),
            title: name.into(),
            ..DirectProvider::track(&format!("https://example.org/{name}.flac")).unwrap()
        })
        .into();
    let _ = model.update(Message::Filter(Filter::Sort(Sort::Title)));
    let _ = model.update(Message::Filter(Filter::Artist(Some("Band".into()))));
    let tracks = model.rows();
    assert_eq!(
        model.download_tracks(None),
        [tracks[2].clone(), tracks[0].clone()]
    );
    assert_eq!(
        model.download_tracks(Some(model.row_slot(0))),
        [tracks[2].clone()]
    );
    let _ = model.update(Message::Filter(Filter::Favorites));
    assert!(model.download_tracks(None).is_empty());
}

#[tokio::test]
async fn bulk_download_counts_distinct_eligible_ids_in_visible_order_before_limiting() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _startup) = Arc::new(boot).start().unwrap();
    let track = |i| DirectProvider::track(&format!("https://example.org/song-{i}.flac")).unwrap();
    let first = track(0);
    let mut second = track(1);
    second.title.clone_from(&first.title);
    let mut local = second.clone();
    local.local_path = Some("music/song.flac".into());
    model.catalog.page = Page::History;
    model.catalog.tracks = vec![first.clone(); 600];
    model.catalog.tracks.extend([local, second.clone()]);
    model.catalog.tracks.extend((2..CAPACITY).map(track));
    let selected = model.download_tracks(None);
    assert_eq!(selected.len(), CAPACITY);
    assert_eq!(selected[0], first);
    assert_eq!(selected[1], second);
    assert_eq!(selected.last(), Some(&track(CAPACITY - 1)));
    let options = quality::Selection::resolve(model.providers.clone(), selected)
        .await
        .unwrap();
    assert_eq!(options.batch(None).unwrap().len(), CAPACITY);

    model.catalog.tracks.push(track(CAPACITY));
    let too_many = model.download_tracks(None);
    assert!(
        quality::Selection::resolve(model.providers.clone(), too_many)
            .await
            .is_err()
    );

    model.catalog.page = Page::Queue;
    model.player.queue = Queue::restore(vec![first.clone(), second.clone(), first.clone()], 1);
    assert!(model.player.queue.restore_order(vec![1, 0, 2]));
    assert_eq!(model.download_tracks(None), [second, first.clone()]);
    assert_eq!(model.download_tracks(Some(0)), [first]);
    assert!(model.download_tracks(Some(3)).is_empty());
}

async fn request(count: usize, ask: bool) -> Message {
    let mut providers = ProviderRegistry::default();
    providers.register(DirectProvider).unwrap();
    let tracks = (0..count)
        .map(|i| DirectProvider::track(&format!("https://example.org/song-{i}.flac")).unwrap())
        .collect();
    resolved(quality::Selection::resolve(providers, tracks).await, ask)
}

#[tokio::test]
async fn one_click_download_requires_opt_in_and_never_queues_a_batch() {
    let ask = Config::default().ask_quality;
    assert!(matches!(
        request(1, ask).await,
        Message::Dialog(Some(Dialog::Quality(_, None)))
    ));
    assert!(matches!(
        request(2, false).await,
        Message::Dialog(Some(Dialog::Quality(_, None)))
    ));
    assert!(matches!(request(0, false).await, Message::Notice(Err(_))));
    let Message::Transfer(Transfer::Automatic(single)) = request(1, false).await else {
        panic!("single download did not select the default format");
    };
    let batch = single.batch(None).unwrap();
    assert_eq!(batch.len(), 1);
    assert_eq!(batch[0].track.format, "flac");
}

fn progress(id: &str, status: Status) -> Progress {
    Progress {
        id: id.into(),
        provider: "hitmo".into(),
        title: id.into(),
        downloaded: 0,
        total: None,
        bytes_per_second: 0,
        eta_seconds: None,
        status,
    }
}

#[test]
fn downloads_are_grouped_by_state_and_keep_the_queue_order() {
    let mut list = List::default();
    for id in ["c", "b", "a", "d"] {
        list.insert(progress(id, Status::Queued));
    }
    list.insert(progress("d", Status::Running));
    list.insert(progress("b", Status::Failed("HTTP".into())));
    list.insert(progress("c", Status::Complete));
    let ids = |list: &List| list.values().map(|p| p.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&list), ["d", "b", "a", "c"]);
    assert_eq!((list.active(), list.count(Group::Failed)), (2, 1));
    assert!(list.pending("a") && !list.pending("b") && !list.pending("c"));

    list.insert(progress("b", Status::Queued));
    assert_eq!(ids(&list), ["d", "b", "a", "c"]);
    list.clear_complete();
    list.remove("d");
    list.remove("missing");
    assert_eq!(ids(&list), ["b", "a"]);
    assert_eq!((list.len(), list.active()), (2, 2));
    assert!(!list.is_empty());
}

#[cfg(feature = "hitmo")]
#[tokio::test]
async fn an_artist_pack_skips_saved_and_queued_tracks_and_waits_for_confirmation() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _startup) = Arc::new(boot).start().unwrap();
    let (service, artist) = model
        .providers
        .catalog_link("https://music.hitmo.net/artists/4443713")
        .unwrap();
    assert!(model.downloadable_artist().is_none());
    model.catalog.page = Page::Browse(service, artist);
    assert_eq!(model.downloadable_artist(), Some(("hitmo", "4443713")));
    let _ = model.transfer(Transfer::Collect);
    assert!(model.collecting);

    let track = |id: usize| {
        let link = format!("https://music.hitmo.net/track/{id}");
        model.providers.track_link(&link).unwrap()
    };
    let mut saved = track(1);
    saved.local_path = Some("music/song.mp3".into());
    let queued = track(2);
    let tracks = vec![saved.clone(), queued.clone(), track(3), track(4)];
    model.downloads.insert(progress(&queued.id, Status::Queued));
    let mut left = tracks.clone();
    left.retain(|t| model.can_download(t) && !model.downloads.pending(&t.id));
    let options = quality::Selection::resolve(model.providers.clone(), left)
        .await
        .unwrap();
    assert_eq!(options.len(), 2);

    let _ = model.transfer(Transfer::Collected(Ok((tracks, 1))));
    assert!(model.collecting && model.dialog.is_none());
    let _ = model.transfer(Transfer::Artist(Ok(Found::new(Some(options), 1))));
    assert!(!model.collecting);
    assert!(matches!(&model.dialog, Some(Dialog::Quality(o, None)) if o.len() == 2));
    assert!(matches!(&model.notice, Some((true, _))));

    model.dialog = None;
    let _ = model.transfer(Transfer::Artist(Ok(Found::new(None, 0))));
    assert!(model.dialog.is_none());
    assert!(matches!(&model.notice, Some((false, _))));
}
