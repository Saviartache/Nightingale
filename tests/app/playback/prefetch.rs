use super::*;
use crate::core::{Chunk, SegmentError, SegmentSource, Segments};
use futures::future::BoxFuture;
use std::time::Duration;

fn select_local(model: &mut Model) -> u64 {
    let path = "music/local.wav".to_owned();
    model.player.queue.tracks[0].local_path = Some(path.clone());
    model
        .native
        .play(PlaybackSource::Local(path), 0, 0.0)
        .unwrap();
    model.native.revision()
}

#[tokio::test]
async fn cache_completion_starts_one_transfer_before_the_end_window() {
    let (_temp, mut model, calls, _events) = playing_with_events();
    let _lookup = model.prefetch();
    let ticket = model.player.ahead.ticket;
    let source = model.player.ahead.lookup(&track(1)).unwrap().await;
    assert_eq!(model.prepared(ticket, source).units(), 0);

    let rev = select_local(&mut model);
    let early = model.audio(rev, PlaybackEvent::Position(500));
    assert_eq!(early.units(), 1);
    assert_eq!(model.audio(rev, PlaybackEvent::Position(750)).units(), 0);
    assert_eq!(model.prefetch().units(), 0);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    model.buffered(ticket, false);
    assert_eq!(model.prefetch().units(), 0);
    model.player.checkpoint = 52_000;
    let retry = model.audio(rev, PlaybackEvent::Position(52_000));
    assert_eq!(retry.units(), 1);
    let second = model.player.ahead.ticket;
    assert_ne!(ticket, second);
    assert!(model.player.ahead.lookup(&track(1)).is_some());
    model.buffered(ticket, true);
    assert!(model.player.ahead.lookup(&track(1)).is_some());
}

#[tokio::test]
async fn an_unknown_duration_does_not_trigger_a_premature_handoff() {
    let (_temp, mut model, _, _events) = playing_with_events();
    model.player.duration = 0;
    let _lookup = model.prefetch();
    let ticket = model.player.ahead.ticket;
    assert_eq!(model.prepared(ticket, Ok(stream(&track(1)))).units(), 0);
    let rev = select_local(&mut model);
    assert_eq!(model.audio(rev, PlaybackEvent::Position(250)).units(), 1);
    model.buffered(ticket, true);
    assert_eq!(model.audio(rev, PlaybackEvent::Position(500)).units(), 0);
}

#[tokio::test]
async fn a_short_lived_stream_retries_only_inside_the_handoff_window() {
    let (_temp, mut model, _, _events) = playing_with_events();
    let rev = select_local(&mut model);
    let _first = model.audio(rev, PlaybackEvent::Started(60_000));
    let ticket = model.player.ahead.ticket;
    let early = model.prepared(ticket, Ok(stream(&track(1))));
    assert_eq!(early.units(), 1);
    model.buffered(ticket, true);
    assert_eq!(model.prefetch().units(), 0);
    model.player.checkpoint = 51_000;
    assert_eq!(model.audio(rev, PlaybackEvent::Position(51_000)).units(), 0);
    let late = model.audio(rev, PlaybackEvent::Position(52_000));
    assert_eq!(late.units(), 1);
    assert!(model.player.ahead.lookup(&track(1)).is_none());
    model.buffered(model.player.ahead.ticket, false);
    assert_eq!(model.audio(rev, PlaybackEvent::Position(52_250)).units(), 0);
    assert_eq!(model.prefetch().units(), 0);
}

#[tokio::test]
async fn replacing_a_warming_track_invalidates_late_failure_and_honors_pause() {
    let (_temp, mut model, _, _events) = playing_with_events();
    let rev = select_local(&mut model);
    let _lookup = model.audio(rev, PlaybackEvent::Started(60_000));
    let old = model.player.ahead.ticket;
    let first = model.prepared(old, Ok(stream(&track(1))));
    assert_eq!(first.units(), 1);
    let _replacement = model.player_action(Player::Remove(1));
    let current = model.player.ahead.ticket;
    assert_ne!(old, current);
    let second = model.prepared(current, Ok(stream(&track(2))));
    assert_eq!(second.units(), 1);
    model.buffered(old, false);
    assert!(model.player.sources.peek(&track(2)).is_some());
    let _paused = model.player_action(Player::Key(MediaKey::Pause));
    model.buffered(current, false);
    assert!(model.player.sources.peek(&track(2)).is_some());
    assert_eq!(model.prefetch().units(), 0);
    assert_eq!(model.player_action(Player::Key(MediaKey::Play)).units(), 1);
}

#[tokio::test(start_paused = true)]
async fn an_expired_address_without_audio_is_resolved_again() {
    let (_temp, mut model, _) = playing();
    model.player.sources.remember(&track(1), &stream(&track(1)));
    tokio::time::advance(Duration::from_secs(11 * 60)).await;
    let _advance = model.audio(model.native.revision(), PlaybackEvent::Ended);
    assert_eq!(model.player.queue.index, 1);
    assert!(!model.player.retry_cached && model.player.starting());
    assert!(model.player.sources.peek(&track(1)).is_none());
}

struct Recording {
    bytes: Vec<u8>,
    reads: AtomicUsize,
    online_reads: usize,
}

impl Recording {
    fn new(online_reads: usize) -> Arc<Self> {
        Arc::new(Self {
            bytes: crate::library::tests::wav(),
            reads: AtomicUsize::new(0),
            online_reads,
        })
    }
}

impl SegmentSource for Recording {
    fn provider(&self) -> &'static str {
        "test"
    }

    fn url(&self) -> &str {
        "https://example.org/1.wav"
    }

    fn size(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        Box::pin(async move {
            let start = position as usize;
            let end = (start + 64).min(self.bytes.len());
            if self.reads.fetch_add(1, Ordering::SeqCst) >= self.online_reads {
                return Err("offline".into());
            }
            Ok(Chunk {
                offset: position,
                data: self.bytes[start..end].into(),
            })
        })
    }
}

#[tokio::test]
async fn interrupted_segmented_preload_reuses_the_downloaded_prefix() {
    let (_temp, mut model, calls, _events) = playing_with_events();
    let rev = select_local(&mut model);
    let _lookup = model.audio(rev, PlaybackEvent::Started(60_000));
    let ticket = model.player.ahead.ticket;
    let fixture = Recording::new(1);
    let source = PlaybackSource::Segments(Segments(fixture.clone()));
    let preload = model.prepared(ticket, Ok(source.clone()));
    assert_eq!(preload.units(), 1);
    assert!(model.native.preload(source.clone(), true).await.is_err());
    model.buffered(ticket, false);
    assert!(!model.native.cached(&source));
    model.player.checkpoint = 52_000;
    let retry = model.audio(rev, PlaybackEvent::Position(52_000));
    assert_eq!(retry.units(), 1);
    assert!(model.player.ahead.lookup(&track(1)).is_none());
    assert_eq!(model.player.sources.peek(&track(1)), Some(&source));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test(start_paused = true)]
async fn long_local_track_preloads_the_next_recording_and_keeps_it_after_url_expiry() {
    let (_temp, mut model, calls, _events) = playing_with_events();
    let rev = select_local(&mut model);
    let _lookup = model.audio(rev, PlaybackEvent::Started(20 * 60_000));
    assert!(model.player.ahead.lookup(&track(1)).is_some());
    let ticket = model.player.ahead.ticket;
    let fixture = Recording::new(3);
    let source = PlaybackSource::Segments(Segments(fixture.clone()));
    let preload = model.prepared(ticket, Ok(source.clone()));
    assert_eq!(preload.units(), 1);
    model.native.preload(source.clone(), true).await.unwrap();
    model.buffered(ticket, true);
    assert!(model.native.cached(&source));
    assert_eq!(fixture.reads.load(Ordering::SeqCst), 3);

    tokio::time::advance(Duration::from_secs(11 * 60)).await;
    let _advance = model.audio(rev, PlaybackEvent::Ended);
    assert_eq!(model.player.queue.index, 1);
    assert!(model.player.active && model.player.streaming && !model.player.starting());
    assert!(model.player.retry_cached);
    assert!(model.native.current_cached());
    let preview = model.native.preview().unwrap();
    tokio::task::spawn_blocking(move || {
        assert_eq!(preview.decode().unwrap().count(), 64);
        assert!(!preview.failed());
    })
    .await
    .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(fixture.reads.load(Ordering::SeqCst), 3);
}
