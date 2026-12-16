use super::http::{Clip, Remote, Session};
use super::segments::{Reader, buffer};
use super::worker::{Input, Interrupt, probe_recording};
use crate::core::{PlaybackSource, Segments};
use rodio::{Decoder, Source};
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A whole cached clip or a second cursor over the playback buffer.
pub struct Preview {
    input: Recording,
    failed: Arc<AtomicBool>,
}

enum Recording {
    Clip(Clip),
    Stream(Segments, Remote, Interrupt),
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
                Recording::Stream(stream.clone(), remote.clone(), interrupt)
            }
            PlaybackSource::Direct(..) => Recording::Clip(session.clip()?),
            _ => return None,
        };
        Some(Self {
            input,
            failed: Arc::default(),
        })
    }

    /// Decode on a blocking worker, independently of the audio output thread.
    pub fn decode(&self) -> Option<Box<dyn Source + Send + Sync>> {
        let (mut reader, len): (Box<dyn Input>, u64) = match &self.input {
            Recording::Clip(clip) => (
                Box::new(Cursor::new(clip.clone())),
                clip.as_ref().len() as u64,
            ),
            Recording::Stream(stream, remote, interrupt) => {
                let reader =
                    Reader::open(remote, interrupt.clone(), stream, self.failed.clone()).ok()?;
                (Box::new(reader), stream.0.size())
            }
        };
        if matches!(self.input, Recording::Clip(_))
            && len >= 36
            && probe_recording(reader.as_mut()).ok()?
        {
            #[cfg(feature = "services")]
            return Some(super::opus::Audio::open(reader, self.failed.clone()).ok()?);
        }
        let decoder = Decoder::builder()
            .with_data(reader)
            .with_byte_len(len)
            .with_seekable(matches!(self.input, Recording::Clip(_)))
            .build()
            .ok()?;
        Some(Box::new(decoder))
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }
}
