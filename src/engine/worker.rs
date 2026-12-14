use super::{PlaybackEvent, PlaybackSource, http::HttpReader, native::Request, output::Output};
use crate::{content_blocker::ContentBlocker, storage::Storage};
use iced::futures::{SinkExt, channel::mpsc};
use rodio::{Decoder, Source};
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use tokio::{runtime::Handle, sync::watch};

trait Input: Read + Seek + Send + Sync {}
impl<T: Read + Seek + Send + Sync> Input for T {}

pub(super) struct Worker {
    pub runtime: Handle,
    pub storage: Storage,
    pub client: reqwest::Client,
    pub blocker: ContentBlocker,
    pub requests: watch::Receiver<Request>,
    pub events: mpsc::Sender<(u64, PlaybackEvent)>,
}

#[derive(Clone)]
pub(super) struct Interrupt {
    runtime: Handle,
    requests: watch::Receiver<Request>,
    revision: u64,
}

impl Interrupt {
    pub fn new(runtime: Handle, requests: watch::Receiver<Request>, revision: u64) -> Self {
        Self {
            runtime,
            requests,
            revision,
        }
    }

    // Called only on the decoder thread. A replacement track, seek or stop
    // cancels pending HTTP and device operations using Iced's runtime.
    pub fn wait<F: Future>(&mut self, work: F) -> Result<F::Output, String> {
        self.runtime.block_on(async {
            tokio::select! {
                biased;
                _ = self.requests.wait_for(|q| q.revision != self.revision) =>
                    Err("Воспроизведение прервано".into()),
                value = work => Ok(value),
            }
        })
    }
}

impl Worker {
    pub fn run(&mut self) {
        loop {
            let request = self.requests.borrow_and_update().clone();
            if request.shutdown {
                return;
            }
            let revision = request.revision;
            if let Some(source) = request.source.as_deref() {
                let mut interrupt =
                    Interrupt::new(self.runtime.clone(), self.requests.clone(), revision);
                let event = match self.play(source, &request, &mut interrupt) {
                    Ok(()) => PlaybackEvent::Ended,
                    Err(error) => PlaybackEvent::Failed(error),
                };
                if matches!(
                    interrupt.wait(self.events.send((revision, event))),
                    Ok(Err(_))
                ) {
                    return;
                }
            }
            let changed = self.requests.wait_for(|state| state.revision != revision);
            if self.runtime.block_on(changed).is_err() {
                return;
            }
        }
    }

    fn play(
        &mut self,
        source: &PlaybackSource,
        request: &Request,
        interrupt: &mut Interrupt,
    ) -> Result<(), String> {
        if let Some(deadline) = request.seek_after {
            interrupt.wait(async { tokio::time::sleep_until(deadline.into()).await })?;
        }
        let failed = Arc::new(AtomicBool::new(false));
        let mut decoder = self.decode(source, interrupt.clone(), failed.clone())?;
        let duration = decoder.total_duration().unwrap_or_default().as_millis() as u64;
        let start = if duration > 0 && request.position >= duration {
            0
        } else {
            request.position
        };
        if start > 0 {
            decoder
                .try_seek(Duration::from_millis(start))
                .map_err(|_| "Перемотка недоступна для этого источника")?;
        }
        let rate = u64::from(decoder.channels().get()) * u64::from(decoder.sample_rate().get());
        let revision = request.revision;
        let mut output = Output::open(&mut decoder, self.requests.clone(), revision)?;
        interrupt
            .wait(
                self.events
                    .send((revision, PlaybackEvent::Started(duration))),
            )?
            .map_err(|_| "Плеер закрыт")?;
        let mut samples = 0u64;
        let mut block = Vec::new();
        while output.fill(&mut decoder, block)? {
            let position = start.saturating_add(samples * 1000 / rate);
            // Superseded position updates are expendable, transition events are not.
            if let Err(e) = self
                .events
                .try_send((revision, PlaybackEvent::Position(position)))
                && e.is_disconnected()
            {
                return Err("Плеер закрыт".into());
            }
            block = interrupt.wait(output.consumed())??;
            samples += block.len() as u64;
        }
        if failed.load(Ordering::Relaxed) {
            return Err("Соединение с источником прервано".into());
        }
        Ok(())
    }

    fn decode(
        &self,
        source: &PlaybackSource,
        interrupt: Interrupt,
        failed: Arc<AtomicBool>,
    ) -> Result<Decoder<Box<dyn Input>>, String> {
        let (reader, len): (Box<dyn Input>, Option<u64>) = match source {
            PlaybackSource::Local(path) => {
                if !path.starts_with("music/") {
                    return Err("Недопустимый аудиоисточник".into());
                }
                let path = self.storage.media_path(path)?;
                if !path.is_file() {
                    return Err("Файл отсутствует в медиатеке".into());
                }
                let file = File::open(path).map_err(|_| "Не удалось открыть аудиофайл")?;
                let length = file.metadata().map_err(|e| e.to_string())?.len();
                (Box::new(BufReader::new(file)), Some(length))
            }
            PlaybackSource::Direct(provider, url) => {
                let mut reader = HttpReader::open(
                    interrupt,
                    self.client.clone(),
                    &self.blocker,
                    provider,
                    url,
                    failed,
                )?;
                // Short clips fit in a bounded buffer. Avoid probing their tail over HTTP.
                match reader.small_clip().map_err(|_| "Неполная аудиозапись")? {
                    Some(clip) => {
                        let len = clip.get_ref().len() as u64;
                        (Box::new(clip), Some(len))
                    }
                    None => {
                        let len = reader.seekable_len();
                        (Box::new(reader), len)
                    }
                }
            }
        };
        let mut builder = Decoder::builder().with_data(reader);
        if let Some(bytes) = len {
            builder = builder.with_byte_len(bytes);
        }
        builder
            .build()
            .map_err(|error| format!("Не удалось декодировать аудио · {error}"))
    }
}
