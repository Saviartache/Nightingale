use super::*;
use crate::library::tests::wav;
use std::sync::Arc;

fn isolated() -> (tempfile::TempDir, Model) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (model, _) = Arc::new(boot).start().unwrap();
    (temp, model)
}

fn song(id: usize) -> Track {
    Track {
        id: format!("local:{id}"),
        source_id: id.to_string(),
        provider: "local".into(),
        ..Track::default()
    }
}

#[tokio::test]
async fn mini_import_keeps_playable_files_in_selection_order_on_partial_failure() {
    let (temp, mut model) = isolated();
    let first = temp.path().join("first.wav");
    let second = temp.path().join("second.wav");
    let missing = temp.path().join("missing.wav");
    let mut audio = wav();
    std::fs::write(&first, &audio).unwrap();
    *audio.last_mut().unwrap() = 1;
    std::fs::write(&second, audio).unwrap();
    let paths = vec![second, missing, first];
    let mut window = chrome::Window::default();
    let drop = Message::Library(Library::Import(paths.clone()));
    assert_eq!(model.mini_update(&mut window, drop).units(), 1);
    let result = import_for_queue(
        model.storage.clone(),
        model.db.clone(),
        Some(paths),
        model.config.language,
    )
    .await;
    let _ = model.update(Message::MiniImported(result));
    assert_eq!(model.importing, 0);
    let queue = &model.player.queue;
    assert_eq!(queue.tracks.len(), 2);
    assert_eq!(queue.current().unwrap().title, "second");
    assert_eq!(queue.tracks[1].title, "first");
    assert_eq!(model.player.duration, 8);
    assert!(!model.player.playing && !model.player.starting());
    assert!(matches!(model.notice, Some((true, s)) if s.contains("2 из 3")));
    assert_eq!(model.db.collection().await.unwrap().len(), 2);
}

#[tokio::test]
async fn mini_import_preserves_playback_and_shuffle_and_does_not_navigate() {
    let (_temp, mut model) = isolated();
    model.catalog.page = Page::Settings;
    let mut queue = Queue::restore(vec![song(0), song(1)], 1);
    assert!(queue.restore_order(vec![1, 0]));
    model.player = Playback::restore(queue, 1234);
    model.player.playing = true;
    let _ = model.mini_import(None);
    let _ = model.mini_imported((vec![song(2), song(1), song(2)], None));
    assert_eq!(model.player.queue.tracks, [song(0), song(1), song(2)]);
    // Imported rows take a random rank among the unplayed ones.
    let order = model
        .player
        .queue
        .shuffle_order()
        .expect("shuffle stays on");
    let (current, unplayed) = order.split_first().unwrap();
    assert_eq!(*current, 1);
    let mut unplayed = unplayed.to_vec();
    unplayed.sort_unstable();
    assert_eq!(unplayed, [0, 2]);
    assert_eq!(model.player.queue.index, 1);
    assert_eq!(model.player.position, 1234);
    assert!(model.player.playing && !model.player.starting());
    assert!(model.catalog.page == Page::Settings);
    assert!(model.notice.is_none());
}

#[tokio::test]
async fn cancelling_the_mini_picker_leaves_the_queue_and_notices_untouched() {
    let (_temp, mut model) = isolated();
    model.notice = Some((true, "previous".into()));
    let mut window = chrome::Window::default();
    let pick = Message::Library(Library::Pick);
    assert_eq!(model.mini_update(&mut window, pick).units(), 1);
    assert_eq!(model.importing, 1);
    assert_eq!(model.mini_imported((Vec::new(), None)).units(), 0);
    assert_eq!(model.importing, 0);
    assert!(model.player.queue.tracks.is_empty());
    assert_eq!(model.notice, Some((true, "previous".into())));
}

#[tokio::test]
async fn mini_drops_form_an_ordered_batch_and_shutdown_waits_for_it() {
    let (_temp, mut model) = isolated();
    let drop_file =
        |model: &mut Model, name: &str| model.mini_import(Some(vec![PathBuf::from(name)])).units();
    assert_eq!(drop_file(&mut model, "a"), 1);
    assert_eq!(drop_file(&mut model, "b"), 0);
    assert_eq!(drop_file(&mut model, "c"), 0);
    assert_eq!(
        model.mini.imports.pending.as_ref().unwrap(),
        &[PathBuf::from("b"), PathBuf::from("c")]
    );
    model.saving.closing = true;
    model.saving.stopped = true;
    assert_eq!(drop_file(&mut model, "too late"), 0);
    let first = model.update(Message::MiniImported((vec![song(0)], None)));
    assert_eq!(first.units(), 1);
    assert_eq!(model.importing, 1);
    assert_eq!(model.finish().units(), 0);
    let second = model.update(Message::MiniImported((vec![song(1), song(2)], None)));
    assert_eq!(model.player.queue.tracks, [song(0), song(1), song(2)]);
    assert_eq!(model.importing, 0);
    assert_eq!(second.units(), 1);
}
