#[path = "playback/context.rs"]
mod context;
#[path = "playback/continuation.rs"]
mod continuation;
#[path = "navigation.rs"]
mod navigation;
#[path = "playback/past.rs"]
mod past;
#[path = "playback/prefetch.rs"]
mod prefetch;
#[path = "playback/refused.rs"]
mod refused;
#[path = "playback/search.rs"]
mod search;
#[path = "playback/unavailable.rs"]
mod unavailable;

use super::*;
use crate::core::engine::Recovery;
use crate::plugins::providers::{Call, MusicProvider, ProviderCapabilities};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct TestProvider(&'static str, Arc<AtomicUsize>);

impl MusicProvider for TestProvider {
    fn id(&self) -> &'static str {
        self.0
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
        self.1.fetch_add(1, Ordering::SeqCst);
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
    if track.provider == "youtube" {
        // The native worker must never contact a live service in this test.
        return PlaybackSource::Direct("youtube", format!("fixture:{}", track.source_id));
    }
    PlaybackSource::Direct(
        "test",
        format!("https://example.org/{}.wav", track.source_id),
    )
}

fn playing() -> (tempfile::TempDir, Model, Arc<AtomicUsize>) {
    let (temp, model, calls, _) = playing_with_events();
    (temp, model, calls)
}

fn playing_with_events() -> (tempfile::TempDir, Model, Arc<AtomicUsize>, Task<Message>) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, events) = Arc::new(boot).start().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    model
        .providers
        .register(TestProvider("test", calls.clone()))
        .unwrap();
    model.providers.configure_filters(&model.filters, true);
    model.player = Playback::restore(Queue::restore((0..4).map(track).collect(), 0), 0);
    model.player.active = true;
    model.player.playing = true;
    model.player.recorded = true;
    (temp, model, calls, events)
}

// Fails the pending lookup and every automatic attempt after it.
fn exhaust(model: &mut Model, error: &str) {
    for attempt in 1..=Recovery::ATTEMPTS {
        let _wait = model.resolved(model.player.revision, Err(error.into()));
        assert!(model.player.starting() && !model.player.active);
        assert_eq!(model.player.retrying(), Some((attempt, error)));
        let _open = model.reopen(model.player.revision);
        assert!(model.player.starting());
    }
    let _last = model.resolved(model.player.revision, Err(error.into()));
    assert!(model.player.retrying().is_none());
}

#[tokio::test]
async fn local_device_recovery_shows_loading_only_while_waiting_for_audio() {
    let (_temp, mut model, _) = playing();
    assert!(!model.player.streaming);
    let revision = model.native.revision();
    let _ = model.audio(revision, PlaybackEvent::Buffering(true));
    assert!(model.buffering());
    let _ = model.audio(revision, PlaybackEvent::Buffering(false));
    assert!(model.player.playing && !model.buffering());
    assert!(model.notice.is_none());
}

#[tokio::test]
async fn exhausted_output_retries_keep_the_track_without_reopening_or_skipping() {
    let (_temp, mut model, calls) = playing();
    let current = track(0);
    model.player.sources.remember(&current, &stream(&current));
    model.player.streaming = true;
    model.player.auto_skips = 2;
    model.player.position = 17_000;
    let revision = model.native.revision();
    let _ = model.audio(revision, PlaybackEvent::Buffering(true));
    assert!(model.buffering());
    let _ = model.audio(revision, PlaybackEvent::OutputUnavailable);
    assert!(!model.player.active && !model.player.starting() && !model.buffering());
    assert!(model.notice.is_none());
    assert_eq!(model.player.position, 17_000);
    assert_eq!(model.player.queue.current(), Some(&current));
    assert!(model.player.sources.peek(&current).is_some());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[cfg(feature = "youtube")]
#[tokio::test]
async fn mixed_queue_prefetches_youtube_once_and_hands_the_cached_source_to_native_audio() {
    let (_temp, mut model, calls) = playing();
    let song = model
        .providers
        .track_link("https://music.youtube.com/watch?v=abcdefghijk")
        .unwrap();
    model.providers = ProviderRegistry::default();
    model
        .providers
        .register(TestProvider("test", calls.clone()))
        .unwrap();
    model
        .providers
        .register(TestProvider("youtube", calls.clone()))
        .unwrap();
    model.player.queue.tracks[1] = song.clone();
    let _request = model.prefetch();
    let ticket = model.player.ahead.ticket;
    let source = model.player.ahead.lookup(&song).unwrap().await;
    assert_eq!(source, Ok(stream(&song)));
    let _prepared = model.prepared(ticket, source);
    assert_eq!(
        model.player.sources.get(&song, |_| false),
        Some(stream(&song))
    );
    let previous = model.native.revision();
    let _advance = model.audio(previous, PlaybackEvent::Ended);
    assert_eq!(model.player.queue.index, 1);
    assert!(model.player.active && model.player.streaming && !model.player.starting());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let revision = model.native.revision();
    assert_ne!(revision, previous);
    let _late = model.audio(previous, PlaybackEvent::Started(5000));
    assert!(!model.player.recorded);
    let _start = model.audio(revision, PlaybackEvent::Started(45_000));
    assert!(model.player.recorded);
    assert_eq!(model.player.duration, 45_000);
    assert!(model.player.ahead.lookup(&track(2)).is_some());
    let _advance = model.audio(revision, PlaybackEvent::Ended);
    assert_eq!(model.player.queue.index, 2);
    assert!(model.player.starting());
    let revision = model.player.revision;
    let _clear = model.player_action(Player::Clear);
    let _late = model.resolved(revision, Ok(stream(&track(2))));
    assert!(!model.player.starting() && !model.player.active);
    assert!(model.player.queue.tracks.is_empty());
    assert_eq!(model.player.duration, 0);
}

#[cfg(feature = "youtube")]
#[tokio::test]
async fn interrupted_stream_reopens_at_the_same_position_without_replaying_history() {
    let (_temp, mut model, _) = playing();
    let track = model
        .providers
        .track_link("https://music.youtube.com/watch?v=abcdefghijk")
        .unwrap();
    model.player.queue.tracks[0] = track.clone();
    model.player.sources.remember(&track, &stream(&track));
    model.player.position = 15_000;
    model.player.streaming = true;
    let revision = model.native.revision();
    let _retry = model.audio(revision, PlaybackEvent::Interrupted);
    assert!(model.player.starting());
    assert!(model.player.sources.peek(&track).is_none());
    assert!(model.player.recorded && model.notice.is_none());
    assert_eq!(model.player.retrying().unwrap().0, 1);
    let _lookup = model.reopen(model.player.revision);
    let _open = model.resolved(model.player.revision, Ok(stream(&track)));
    assert_eq!(model.player.position, 15_000);
    assert!(model.buffering());
    let current = model.native.revision();
    let _started = model.audio(current, PlaybackEvent::Started(60_000));
    assert!(!model.buffering());
    let _stale = model.audio(revision, PlaybackEvent::Buffering(true));
    assert!(!model.buffering());
    let _starved = model.audio(current, PlaybackEvent::Buffering(true));
    assert!(model.buffering());
    let _pause = model.player_action(Player::Key(MediaKey::Pause));
    assert!(!model.buffering());
    let _resume = model.player_action(Player::Key(MediaKey::Play));
    assert!(model.buffering());
    let _filled = model.audio(current, PlaybackEvent::Buffering(false));
    assert!(!model.buffering());
    let _again = model.audio(current, PlaybackEvent::Interrupted);
    assert!(model.player.starting() && !model.player.active);
    assert_eq!(model.player.retrying().unwrap().0, 2);
    assert_eq!(model.player.position, 15_000);
    assert_eq!(model.player.queue.current(), Some(&track));
    assert!(model.notice.is_none());
}

#[tokio::test]
async fn every_engine_error_is_retried_until_the_attempts_run_out() {
    let (_temp, mut model, _) = playing();
    model.player.position = 15_000;
    for attempt in 1..=Recovery::ATTEMPTS {
        let revision = model.native.revision();
        let _wait = model.audio(revision, PlaybackEvent::Failed("broken".into()));
        assert_eq!(model.player.retrying(), Some((attempt, "broken")));
        assert!(model.notice.is_none());
        let _lookup = model.reopen(model.player.revision);
        let _open = model.resolved(model.player.revision, Ok(stream(&track(0))));
        assert!(model.player.active && model.buffering());
        // Starting at the same place is not progress.
        let revision = model.native.revision();
        let _started = model.audio(revision, PlaybackEvent::Started(60_000));
        assert!(model.player.retrying().is_none());
        let _position = model.audio(revision, PlaybackEvent::Position(15_000));
    }
    let revision = model.native.revision();
    let _failed = model.audio(revision, PlaybackEvent::Failed("broken".into()));
    assert!(!model.player.starting() && !model.player.active);
    assert_eq!(model.player.position, 15_000);
    assert_eq!(model.notice, Some((true, "broken".into())));
}

#[tokio::test]
async fn audio_played_past_the_failure_restores_all_attempts() {
    let (_temp, mut model, _) = playing();
    model.player.position = 15_000;
    let _wait = model.audio(model.native.revision(), PlaybackEvent::Interrupted);
    let _lookup = model.reopen(model.player.revision);
    let _open = model.resolved(model.player.revision, Ok(stream(&track(0))));
    let revision = model.native.revision();
    let _position = model.audio(revision, PlaybackEvent::Position(25_000));
    let _wait = model.audio(revision, PlaybackEvent::Interrupted);
    assert_eq!(model.player.retrying().unwrap().0, 1);
}

#[tokio::test]
async fn a_restored_session_can_resume_after_login_while_waiting_for_a_retry() {
    let (_temp, mut model, _) = playing();
    model.player = Playback::restore(Queue::restore(vec![track(0)], 0), 5_000);
    let _resume = model.resume_playback();
    assert!(!model.player.can_resume_after_login("test:0"));
    let _wait = model.resolved(model.player.revision, Err("signed out".into()));
    assert!(model.player.can_resume_after_login("test:0"));
    let _resume = model.resume_playback();
    assert!(model.player.starting() && model.player.retrying().is_none());
    assert_eq!(model.player.position, 5_000);
}

#[test]
fn retry_status_is_translated_with_its_error() {
    use crate::i18n::Language;
    let error = "Соединение с источником прервано";
    assert_eq!(
        Language::Ru.retrying(2, Recovery::ATTEMPTS, error),
        format!("Повтор 2/5 · {error}")
    );
    let english = Language::En.retrying(2, Recovery::ATTEMPTS, error);
    assert!(english.starts_with("Retry 2/5 · "));
    assert!(!english.contains(error));
}

#[cfg(feature = "youtube")]
#[tokio::test]
async fn cancelling_reconnection_ignores_the_late_result() {
    let (_temp, mut model, _) = playing();
    let track = model
        .providers
        .track_link("https://music.youtube.com/watch?v=abcdefghijk")
        .unwrap();
    model.player.queue.tracks[0] = track.clone();
    model.player.position = 12_345;
    model.player.streaming = true;
    let _retry = model.audio(model.native.revision(), PlaybackEvent::Interrupted);
    assert!(model.player.starting());
    let pending = model.player.revision;
    let _cancel = model.player_action(Player::Key(MediaKey::Pause));
    let _timer = model.reopen(pending);
    let _late = model.resolved(pending, Ok(stream(&track)));
    assert!(!model.player.starting() && !model.player.active);
    assert!(!model.buffering());
    assert_eq!(model.player.position, 12_345);
    assert!(model.player.sources.peek(&track).is_none());
}

#[cfg(feature = "youtube")]
#[tokio::test]
async fn an_error_while_paused_is_reported_without_reopening() {
    let (_temp, mut model, _) = playing();
    model.player.queue.tracks[0] = model
        .providers
        .track_link("https://music.youtube.com/watch?v=abcdefghijk")
        .unwrap();
    model.player.position = 15_000;
    model.player.streaming = true;
    model.player.playing = false;
    let revision = model.native.revision();
    let _failed = model.audio(revision, PlaybackEvent::Failed("stream expired".into()));
    assert!(!model.player.active && !model.player.starting());
    assert_eq!(model.player.position, 15_000);
    assert!(model.player.recorded);
    assert_eq!(model.notice, Some((true, "stream expired".into())));
}

#[cfg(feature = "youtube")]
#[tokio::test]
async fn selecting_youtube_waits_for_the_provider_and_reports_resolution_errors() {
    let (_temp, mut model, _) = playing();
    let track = model
        .providers
        .track_link("https://music.youtube.com/watch?v=abcdefghijk")
        .unwrap();
    model.player = Playback::restore(Queue::restore(vec![track], 0), 0);
    let _start = model.player_action(Player::SelectQueued(0));
    assert!(model.player.starting() && !model.player.active);
    exhaust(&mut model, "no direct stream");
    assert!(!model.player.starting() && !model.player.active);
    assert_eq!(model.notice, Some((true, "no direct stream".into())));
}

#[cfg(feature = "zaycev")]
#[tokio::test]
async fn changing_site_restarts_only_the_pending_stream_and_discards_old_replies() {
    let (_temp, mut model, _) = playing();
    let track = model
        .providers
        .track_link("https://zaycev.net/pages/67170/6717082.shtml")
        .unwrap();
    model.player = Playback::restore(Queue::restore(vec![track.clone()], 0), 250);
    let _start = model.start(250, true, Write::Position);
    let before = model.player.revision;
    let change = |model: &mut Model, url: &str| {
        model.dialog = Some(Dialog::BaseUrl("zaycev", url.into()));
        model.preference(preferences::Action::ApplyBaseUrl)
    };
    let _same = change(&mut model, "https://zaycev.net/");
    assert_eq!(model.player.revision, before);
    let _replacement = change(&mut model, "https://music.example.org");
    assert_ne!(model.player.revision, before);
    let stale = PlaybackSource::Direct("zaycev", "fixture:old".into());
    let _ignored = model.resolved(before, Ok(stale));
    assert!(model.player.starting() && !model.player.active);
    assert!(model.player.sources.get(&track, |_| false).is_none());
    assert_eq!(model.player.position, 250);
}

#[tokio::test]
async fn prefetch_and_auto_advance_skip_unavailable_streams_but_keep_their_local_copies() {
    let (_temp, mut model, _) = playing();
    model.player.queue.tracks[1].provider = "direct".into();
    model.providers.apply_disabled(&["direct".into()].into());
    let _next = model.prefetch();
    assert!(model.player.ahead.lookup(&track(2)).is_some());
    model.player.queue.tracks[1].local_path = Some("music/one.flac".into());
    let _changed = model.prefetch();
    assert!(model.player.ahead.lookup(&track(2)).is_none());
    model.player.queue.tracks[1].local_path = None;
    let _next = model.audio(model.native.revision(), PlaybackEvent::Ended);
    assert_eq!(model.player.queue.index, 2);
}

#[tokio::test]
async fn switching_the_source_of_a_playing_track_keeps_the_same_history_entry() {
    let (_temp, mut model, _) = playing();
    model.player.position = 5_000;
    let _switch = model.player_action(Player::Switch(true));
    assert!(model.player.recorded);
    assert_eq!(model.player.position, 5_000);
    let _next = model.player_action(Player::Key(MediaKey::Next));
    assert!(!model.player.recorded);
}

#[tokio::test]
async fn speed_keeps_media_time_and_recalculates_the_preload_window() {
    let (_temp, mut model, _) = playing();
    assert_eq!(model.player.speed, 100);
    model.player.position = 45_000;
    let revision = model.native.revision();
    let _invalid = model.player_action(Player::Speed(49));
    assert!(matches!(model.notice.take(), Some((true, _))));
    assert_eq!(model.player.speed, 100);
    let _fast = model.player_action(Player::Speed(200));
    assert_eq!(model.player.position, 45_000);
    assert_eq!(model.player.speed, 200);
    assert_eq!(model.native.revision(), revision);
    let ticket = model.player.ahead.ticket;
    let source = model.player.ahead.lookup(&track(1)).unwrap().await;
    assert_eq!(model.prepared(ticket, source).units(), 1);
    let _seek = model.player_action(Player::Key(MediaKey::Seek(10_000)));
    assert_eq!(model.player.position, 10_000);
    let _pause = model.player_action(Player::Key(MediaKey::Pause));
    let _next = model.player_action(Player::Key(MediaKey::Next));
    assert_eq!(model.player.queue.index, 1);
    assert_eq!(model.player.speed, 200);
    let _invalid = model.player_action(Player::Speed(201));
    assert_eq!(model.player.speed, 200);
    assert!(matches!(model.notice.take(), Some((true, _))));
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
async fn preferences_cancel_preloading_and_can_stop_after_the_current_track() {
    use crate::app::preferences::Action;
    let (_temp, mut model, _) = playing();
    let _first = model.prefetch();
    assert!(model.player.ahead.lookup(&track(1)).is_some());
    let _ = model.preference(Action::PreloadNext(false));
    assert!(model.player.ahead.lookup(&track(1)).is_none());
    assert_eq!(model.prefetch().units(), 0);
    let _ = model.preference(Action::AutoAdvance(false));
    assert_eq!(model.preference(Action::PreloadNext(true)).units(), 0);
    model.player.recorded = false;
    let _ = model.preference(Action::RecordHistory(false));
    let revision = model.native.revision();
    assert_eq!(model.audio(revision, PlaybackEvent::Started(0)).units(), 0);
    assert!(model.player.recorded);
    let _ = model.audio(revision, PlaybackEvent::Ended);
    assert_eq!(model.player.queue.index, 0);
    assert!(!model.player.active);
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
    assert_eq!(
        model.player.sources.get(&track(1), |_| false),
        Some(stream(&track(1)))
    );
    model.buffered(ticket, false);
    assert!(model.player.sources.get(&track(1), |_| false).is_none());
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
    assert!(model.player.sources.get(&track(1), |_| false).is_none());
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
    assert!(model.player.sources.get(&track(1), |_| false).is_none());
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
    assert!(model.player.sources.get(&track(1), |_| false).is_none());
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
    assert!(sources.get(&track(0), |_| false).is_some());
    sources.remember(&track(5), &stream(&track(5)));
    assert!(sources.get(&track(1), |_| false).is_none());
    let mut changed = track(0);
    changed.quality = "Lossless".into();
    assert!(sources.get(&changed, |_| false).is_none());
    changed = track(0);
    changed.source_id = "another".into();
    assert!(sources.get(&changed, |_| false).is_none());
    assert_eq!(sources.get(&track(0), |_| false), Some(stream(&track(0))));
}

#[tokio::test]
async fn cached_source_failure_keeps_position_for_a_fresh_lookup() {
    let (_temp, mut model, _) = playing();
    model.player.sources.remember(&track(0), &stream(&track(0)));
    model.player.position = 12_345;
    let revision = model.native.revision();
    let _retry = model.audio(revision, PlaybackEvent::Failed("expired".into()));
    assert!(model.player.starting());
    assert_eq!(model.player.position, 12_345);
    assert!(model.player.sources.get(&track(0), |_| false).is_none());
    assert!(model.notice.is_none());
    let _lookup = model.reopen(model.player.revision);
    let _open = model.resolved(model.player.revision, Ok(stream(&track(0))));
    assert!(model.player.active);
    assert_eq!(model.player.position, 12_345);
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
