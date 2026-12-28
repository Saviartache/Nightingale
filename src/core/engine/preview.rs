use super::decode::{Input, skip_empty_id3};
use super::http::{Remote, Session};
use super::interrupt::Interrupt;
use super::segments::{Reader, buffer};
use crate::core::{Fragments, PlaybackSource, Segments};
use rodio::{Decoder, Source};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A read-only cursor over the current recording. Never starts a media transfer.
pub struct Preview {
    input: Recording,
    interrupt: Interrupt,
    failed: Arc<AtomicBool>,
}

enum Recording {
    Http(Session),
    Stream(Segments, Remote),
    Fragments(Fragments, Remote),
}

impl Preview {
    pub(super) fn new(
        source: &PlaybackSource,
        remote: &Remote,
        session: &Session,
        interrupt: Interrupt,
    ) -> Option<Self> {
        let input = match source {
            PlaybackSource::Segments(stream) if buffer::eligible(stream) => {
                Recording::Stream(stream.clone(), remote.clone())
            }
            PlaybackSource::Direct(..) if session.attached() => Recording::Http(session.clone()),
            PlaybackSource::Fragments(stream) if interrupt.started_at_zero() => {
                Recording::Fragments(stream.clone(), remote.clone())
            }
            _ => return None,
        };
        Some(Self {
            input,
            interrupt,
            failed: Arc::default(),
        })
    }

    /// Dropping the sender also interrupts a read waiting for further audio.
    pub fn cancel_on_drop(&mut self) -> tokio::sync::watch::Sender<()> {
        self.interrupt.cancel_on_drop()
    }

    /// Decode on a blocking worker, independently of the audio output thread.
    pub fn decode(&self) -> Option<Box<dyn Source + Send + Sync>> {
        let (mut reader, len): (Box<dyn Input>, u64) = match &self.input {
            Recording::Http(session) => {
                let (reader, len) = session.input(self.interrupt.clone(), self.failed.clone())?;
                (reader, len?)
            }
            Recording::Stream(stream, remote) => {
                let reader =
                    Reader::preview(remote, self.interrupt.clone(), stream, self.failed.clone())?;
                (Box::new(reader), stream.0.size())
            }
            Recording::Fragments(stream, remote) => {
                let decoder = super::fragments::preview(
                    remote,
                    self.interrupt.clone(),
                    stream,
                    self.failed.clone(),
                )?;
                return Some(Box::new(decoder));
            }
        };
        let http = matches!(self.input, Recording::Http(_));
        if http && len >= 10 {
            skip_empty_id3(reader.as_mut()).ok()?;
        }
        let decoder = Decoder::builder()
            .with_data(reader)
            .with_byte_len(len)
            .with_seekable(http)
            .build()
            .ok()?;
        Some(Box::new(decoder))
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }
}
