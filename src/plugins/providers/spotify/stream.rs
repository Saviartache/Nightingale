use super::access::{Access, Answer};
use super::api::{LOGIN, premium};
use super::{key, links};
use crate::core::{Packets, PcmSource, PcmStream, PlaybackSource};
use librespot_core::{Session, SpotifyId, SpotifyUri};
use librespot_playback::{
    NUM_CHANNELS, SAMPLE_RATE, SAMPLES_PER_SECOND,
    audio_backend::{Sink, SinkError, SinkResult},
    config::{Bitrate, PlayerConfig},
    convert::Converter,
    decoder::AudioPacket,
    mixer::NoOpVolume,
    player::{Player, PlayerEvent, PlayerEventChannel},
};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinHandle;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/spotify/stream.rs"]
mod tests;

const FAILED: &str = "Spotify не смог воспроизвести трек";
const REFUSED: &str = "Spotify отказал в воспроизведении";
const MAX_SAMPLES: usize = 16_384;
const _: () = assert!(SAMPLE_RATE == 44_100 && NUM_CHANNELS == 2);
type Block = Result<Vec<f32>, String>;

pub(super) fn source(
    session: Session,
    access: Arc<Access>,
    uri: &str,
    duration_ms: u64,
) -> Result<PlaybackSource, String> {
    let stream = Stream {
        session,
        access,
        track: links::track_id(uri).ok_or(super::INVALID)?,
        duration_ms,
        lane: Arc::default(),
    };
    stream.check_access()?;
    Ok(PlaybackSource::Pcm(PcmStream(Arc::new(stream))))
}

#[derive(Clone)]
struct Stream {
    session: Session,
    access: Arc<Access>,
    track: SpotifyId,
    duration_ms: u64,
    lane: Arc<Mutex<()>>,
}

impl PcmSource for Stream {
    fn provider(&self) -> &'static str {
        "spotify"
    }

    fn duration_ms(&self) -> u64 {
        self.duration_ms
    }

    fn start(&self, position_ms: u64) -> Result<Packets, String> {
        self.check_access()?;
        let offset = u32::try_from(position_ms).map_err(|_| "Неверная позиция Spotify")?;
        let (tx, rx) = mpsc::channel(4);
        tokio::spawn(self.clone().play(tx, offset));
        Ok(rx)
    }
}

impl Stream {
    fn check_access(&self) -> Result<(), String> {
        premium(&self.session)
            .then_some(())
            .ok_or_else(|| LOGIN.into())
    }

    async fn play(self, tx: mpsc::Sender<Block>, offset: u32) {
        // A seek can supersede an earlier one while its decoder is still shutting down.
        let lane = tokio::select! {
            biased;
            _ = tx.closed() => return,
            guard = self.lane.clone().lock_owned() => guard,
        };
        if let Err(message) = self.check_access() {
            let _ = tx.send(Err(message)).await;
            return;
        }
        self.access.begin();
        let mut answer = Answer::Given;
        if self.access.closed() {
            answer = self.settle(&tx).await;
        }
        // Repeated requests can still bring a key, so a silent start gets a second try.
        for _ in 0..2 {
            if answer != Answer::Given {
                break;
            }
            let (end, cleanup) = self.decode(&tx, offset).await;
            if end == End::Silent {
                let _ = cleanup.await;
                answer = self.settle(&tx).await;
                continue;
            }
            tokio::spawn(async move {
                let _ = cleanup.await;
                drop(lane);
            });
            if end == End::Complete {
                return;
            }
            break;
        }
        let message = match answer {
            Answer::Refused => REFUSED,
            _ => FAILED,
        };
        let _ = tx.send(Err(message.into())).await;
    }

    async fn settle(&self, tx: &mpsc::Sender<Block>) -> Answer {
        let answer = async {
            match key::locate(&self.session, self.track).await {
                Ok(target) => {
                    let request = || key::request(&self.session, target);
                    self.access.settle(self.track, request).await
                }
                Err(answer) => answer,
            }
        };
        tokio::select! {
            biased;
            _ = tx.closed() => Answer::Unclear,
            answer = answer => answer,
        }
    }

    async fn decode(&self, tx: &mpsc::Sender<Block>, offset: u32) -> (End, JoinHandle<()>) {
        let sink = Audio::new(tx);
        let samples = sink.samples.clone();
        let config = PlayerConfig {
            bitrate: Bitrate::Bitrate320,
            ditherer: None,
            ..Default::default()
        };
        let session = self.session.clone();
        let player = Player::new(config, session, Box::new(NoOpVolume), move || {
            Box::new(sink)
        });
        let events = player.get_player_event_channel();
        let request = player.load(SpotifyUri::Track { id: self.track }, true, offset);
        let remaining = self.duration_ms.saturating_sub(u64::from(offset));
        let end = monitor(tx, events, request, &samples, remaining).await;
        if samples.load(Ordering::Relaxed) != 0 {
            self.access.accept();
        }
        // Player::drop joins both the decoder and pending loader threads.
        (end, tokio::task::spawn_blocking(move || drop(player)))
    }
}

#[derive(Debug, PartialEq, Eq)]
enum End {
    /// Played to the end, or no longer needed.
    Complete,
    Broken,
    /// Failed before the first sample.
    Silent,
}

async fn monitor(
    tx: &mpsc::Sender<Block>,
    mut events: PlayerEventChannel,
    request: u64,
    samples: &AtomicU64,
    remaining: u64,
) -> End {
    loop {
        let event = tokio::select! {
            _ = tx.closed() => return End::Complete,
            event = events.recv() => event,
        };
        let Some(event) = event else { break };
        if event.get_play_request_id() != Some(request) {
            continue;
        }
        match event {
            PlayerEvent::EndOfTrack { .. } => {
                // The decoder also emits EndOfTrack on a broken stream.
                let count = samples.load(Ordering::Relaxed);
                let ms = count * 1000 / u64::from(SAMPLES_PER_SECOND);
                if count != 0 && ms + 2000 >= remaining {
                    return End::Complete;
                }
                break;
            }
            PlayerEvent::Unavailable { .. }
            | PlayerEvent::Stopped { .. }
            | PlayerEvent::Paused { .. } => break,
            _ => {}
        }
    }
    if samples.load(Ordering::Relaxed) == 0 {
        End::Silent
    } else {
        End::Broken
    }
}

struct Audio {
    tx: mpsc::WeakSender<Block>,
    samples: Arc<AtomicU64>,
}

impl Audio {
    fn new(tx: &mpsc::Sender<Block>) -> Self {
        Self {
            tx: tx.downgrade(),
            samples: Arc::default(),
        }
    }
}

impl Sink for Audio {
    fn write(&mut self, packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        let invalid = || SinkError::OnWrite(FAILED.into());
        let samples = packet.samples().map_err(|_| invalid())?;
        if !samples.len().is_multiple_of(2) {
            return Err(invalid());
        }
        let tx = self.tx.upgrade().ok_or_else(invalid)?;
        for chunk in samples.chunks(MAX_SAMPLES) {
            let block = converter.f64_to_f32(chunk);
            if !block.iter().all(|sample| sample.is_finite()) {
                return Err(invalid());
            }
            // librespot may decode the entire track in one Tokio poll on its own
            // thread. Waiting here must not depend on that poll's cooperative budget.
            let send = tokio::task::unconstrained(tx.send(Ok(block)));
            futures::executor::block_on(send).map_err(|_| invalid())?;
            self.samples
                .fetch_add(chunk.len() as u64, Ordering::Relaxed);
        }
        Ok(())
    }
}
