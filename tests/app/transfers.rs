use super::*;
use crate::plugins::providers::DirectProvider;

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
    model.catalog.tracks.extend((2..512).map(track));
    let selected = model.download_tracks(None);
    assert_eq!(selected.len(), 512);
    assert_eq!(selected[0], first);
    assert_eq!(selected[1], second);
    assert_eq!(selected.last(), Some(&track(511)));
    let options = quality::Selection::resolve(model.providers.clone(), selected)
        .await
        .unwrap();
    assert_eq!(options.batch(None).unwrap().len(), 512);

    model.catalog.tracks.push(track(512));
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
