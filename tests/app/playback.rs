use super::*;
use crate::plugins::providers::{Call, MusicProvider, ProviderCapabilities};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct TestProvider(Arc<AtomicUsize>);

impl MusicProvider for TestProvider {
    fn id(&self) -> &'static str {
        "test"
    }

    fn name(&self) -> &'static str {
        "Tests"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            playback: true,
            temporary_urls: true,
            ..Default::default()
        }
    }

    fn play(&self, track: Track) -> Call<'_, PlaybackSource> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { Ok(stream(&track)) })
    }
}

fn track(index: usize) -> Track {
    Track {
        id: format!("test:{index}"),
        provider: "test".into(),
        source_id: index.to_string(),
        title: format!("Track {index}"),
        duration_ms: 60_000,
        ..Track::default()
    }
}

fn stream(track: &Track) -> PlaybackSource {
    PlaybackSource::Direct(
        "test",
        format!("https://example.org/{}.wav", track.source_id),
    )
}

fn playing() -> (tempfile::TempDir, Model, Arc<AtomicUsize>) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _) = Arc::new(boot).start().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    model
        .providers
        .register(TestProvider(calls.clone()))
        .unwrap();
    model.providers.configure_filters(&model.filters, true);
    model.player = Playback::restore(Queue::restore((0..4).map(track).collect(), 0), 0);
    model.player.active = true;
    model.player.playing = true;
    model.player.recorded = true;
    (temp, model, calls)
}

#[tokio::test]
async fn mute_restores_the_last_audible_gain_even_after_a_slider_change() {
    let (_temp, mut model, _) = playing();
    let _ = model.player_action(Player::Key(MediaKey::Volume(0.37)));
    let _ = model.player_action(Player::Mute);
    assert_eq!(model.config.volume, 0.0);
    assert!(model.player.playing);
    model.storage.save_config(&model.config).unwrap();
    model.config = model.storage.config().unwrap();
    let _ = model.player_action(Player::Mute);
    assert_eq!(model.config.volume, 0.37);
    assert!(model.config.volume_before_mute.is_none());
    let _ = model.player_action(Player::Mute);
    let _ = model.player_action(Player::Key(MediaKey::Volume(0.12)));
    let _ = model.player_action(Player::Key(MediaKey::Volume(0.0)));
    let _ = model.player_action(Player::Mute);
    assert_eq!(model.config.volume, 0.12);
    let _ = model.player_action(Player::Key(MediaKey::Volume(f32::NAN)));
    assert_eq!(model.config.volume, 0.12);
}

#[tokio::test]
async fn prefetch_shares_resolution_and_waits_for_the_playback_window() {
    let (_temp, mut model, calls) = playing();
    let first = model.prefetch();
    let ticket = model.player.ahead.ticket;
    let lookup = model.player.ahead.lookup(&track(1)).unwrap();
    assert!(model.prefetch().units() == 0);
    let source = lookup.clone().await;
    assert_eq!(lookup.await, source);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(model.prepared(ticket, source).units(), 0);
    drop(first);
    let revision = model.native.revision();
    model.player.checkpoint = 51_000;
    let early = model.audio(revision, PlaybackEvent::Position(51_000));
    assert_eq!(early.units(), 0);
    let warm = model.audio(revision, PlaybackEvent::Position(52_000));
    assert_eq!(warm.units(), 1);
    let repeat = model.audio(revision, PlaybackEvent::Position(52_500));
    assert_eq!(repeat.units(), 0);
    assert_eq!(model.player.queue.index, 0);
    assert_eq!(model.player.sources.get(&track(1)), Some(stream(&track(1))));
    model.buffered(ticket, false);
    assert!(model.player.sources.get(&track(1)).is_none());
    assert!(model.notice.is_none());
    assert!(model.player.playing);
}

#[tokio::test]
async fn a_failed_early_lookup_retries_only_once_at_the_buffer_window() {
    let (_temp, mut model, _) = playing();
    let _first = model.prefetch();
    let early = model.player.ahead.ticket;
    assert_eq!(model.prepared(early, Err("offline".into())).units(), 0);
    assert_eq!(model.prefetch().units(), 0);
    let revision = model.native.revision();
    let _window = model.audio(revision, PlaybackEvent::Position(52_000));
    assert!(model.player.ahead.lookup(&track(1)).is_some());
    let retry = model.player.ahead.ticket;
    assert_ne!(early, retry);
    let _late = model.prepared(early, Ok(stream(&track(1))));
    assert!(model.player.sources.get(&track(1)).is_none());
    assert_eq!(model.prepared(retry, Err("offline".into())).units(), 0);
    assert_eq!(model.prefetch().units(), 0);
    assert!(model.player.playing);
}

#[tokio::test]
async fn replanning_ignores_late_results_and_respects_local_copies() {
    let (_temp, mut model, _) = playing();
    let _request = model.prefetch();
    let ticket = model.player.ahead.ticket;
    let _changed = model.player_action(Player::Remove(1));
    assert!(model.player.ahead.lookup(&track(2)).is_some());
    let _late = model.prepared(ticket, Ok(stream(&track(1))));
    assert!(model.player.sources.get(&track(1)).is_none());
    let mut local = track(2);
    local.local_path = Some("music/local.wav".into());
    let _changed = model.changed(local);
    assert!(model.player.ahead.lookup(&track(2)).is_none());
    assert_eq!(model.prefetch().units(), 0);
    let stale = model.native.revision().wrapping_add(1);
    let _ignored = model.audio(stale, PlaybackEvent::Ended);
    assert_eq!(model.player.queue.index, 0);
    model.stop();
    assert_eq!(model.prefetch().units(), 0);
}

#[tokio::test]
async fn pause_during_transition_cancels_pending_resolution_and_ignores_late_audio() {
    let (_temp, mut model, _) = playing();
    let revision = model.native.revision();
    let _task = model.audio(revision, PlaybackEvent::Ended);
    assert_eq!(model.player.queue.index, 1);
    assert!(model.player.request.is_some());
    let ticket = model.player.revision;
    let _pause = model.player_action(Player::Key(MediaKey::Pause));
    assert!(model.player.request.is_none());
    let _late = model.resolved(ticket, Ok(stream(&track(1))));
    assert!(!model.player.active);
    assert!(!model.player.playing);
    assert!(model.player.sources.get(&track(1)).is_none());
}

#[tokio::test]
async fn an_end_event_queued_before_pause_cannot_restart_playback() {
    let (_temp, mut model, _) = playing();
    let revision = model.native.revision();
    let _pause = model.player_action(Player::Key(MediaKey::Pause));
    let _late = model.audio(revision, PlaybackEvent::Ended);
    assert!(model.player.request.is_none());
    assert!(!model.player.playing);
    assert!(!model.player.active);
}

#[test]
fn recent_sources_use_quality_and_identity_and_evict_least_recently_played() {
    let mut sources = Sources::default();
    for i in 0..5 {
        assert!(sources.remember(&track(i), &stream(&track(i))));
    }
    assert!(sources.get(&track(0)).is_some());
    sources.remember(&track(5), &stream(&track(5)));
    assert!(sources.get(&track(1)).is_none());
    let mut changed = track(0);
    changed.quality = "Lossless".into();
    assert!(sources.get(&changed).is_none());
    changed = track(0);
    changed.source_id = "another".into();
    assert!(sources.get(&changed).is_none());
    assert_eq!(sources.get(&track(0)), Some(stream(&track(0))));
}

#[tokio::test]
async fn cached_source_failure_keeps_position_for_one_fresh_lookup() {
    let (_temp, mut model, _) = playing();
    model.player.sources.remember(&track(0), &stream(&track(0)));
    model.player.retry_cached = true;
    model.player.position = 12_345;
    let revision = model.native.revision();
    let _retry = model.audio(revision, PlaybackEvent::Failed("expired".into()));
    assert!(model.player.starting());
    assert!(!model.player.retry_cached);
    assert_eq!(model.player.position, 12_345);
    assert!(model.player.sources.get(&track(0)).is_none());
    assert!(model.notice.is_none());
    let _failed = model.resolved(model.player.revision, Err("offline".into()));
    assert!(!model.player.starting());
    assert!(!model.player.active);
    assert_eq!(model.notice, Some((true, "offline".into())));
}

#[tokio::test]
async fn removing_the_current_slot_and_appending_to_an_empty_queue_reset_duration() {
    let (_temp, mut model, _) = playing();
    model.player.queue.tracks[1].duration_ms = 9_000;
    model.player.position = 45_000;
    let _remove = model.player_action(Player::Remove(0));
    assert_eq!(model.player.duration, 9_000);
    assert_eq!(model.player.position, 0);
    assert!(!model.player.active);
    model.player = Playback::default();
    model.catalog.tracks = vec![track(3)];
    let _append = model.player_action(Player::Append(0));
    assert_eq!(model.player.duration, 60_000);
}

#[tokio::test]
async fn shutdown_waits_for_deletion_before_saving_the_remaining_queue() {
    let (_temp, mut model, _) = playing();
    let id = String::from("local:0");
    let current = &mut model.player.queue.tracks[0];
    current.id = id.clone();
    current.provider = "local".into();
    model.player.queue.tracks[1].duration_ms = 3_000;
    let _delete = model.update(Message::Library(Library::Remove(id.clone())));
    model.saving.stopped = true;
    let close = model.update(Message::Close);
    assert_eq!(close.units(), 0);
    let finish = model.update(Message::Removed(id, Ok(())));
    assert_eq!(finish.units(), 1);
    assert_eq!(model.player.queue.current().unwrap().id, "test:1");
    assert_eq!(model.player.duration, 3_000);
}
