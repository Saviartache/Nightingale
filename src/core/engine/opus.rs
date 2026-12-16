use super::worker::Input;
use opus_pure::{MAX_PACKET_SAMPLES, OggOpusReader, OggPacket, OpusDecoder, Trim, packet};
use rodio::{ChannelCount, SampleRate, Source, source::SeekError};
use std::ops::Range;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

#[cfg(test)]
#[path = "../../../tests/core/engine/opus.rs"]
mod tests;

const RATE: u32 = 48_000;
const INVALID: &str = "Повреждённая запись Ogg Opus";

pub(super) struct Audio {
    reader: OggOpusReader<Box<dyn Input>>,
    decoder: OpusDecoder,
    trim: Trim,
    channels: usize,
    packet: OggPacket,
    samples: Vec<f32>,
    pending: Range<usize>,
    end: u64,
    failed: Arc<AtomicBool>,
}

impl Audio {
    pub fn open(reader: Box<dyn Input>, failed: Arc<AtomicBool>) -> Result<Box<Self>, String> {
        let reader = OggOpusReader::new(reader).map_err(|_| INVALID)?;
        let head = reader.head();
        let channels = usize::from(head.channel_count);
        if !(1..=2).contains(&channels) || head.mapping_family != 0 {
            return Err("Многоканальные записи Opus не поддерживаются".into());
        }
        let mut audio = Box::new(Self {
            decoder: head.decoder(RATE as i32).map_err(|_| INVALID)?,
            trim: Trim::new(head, RATE as i32, channels).map_err(|_| INVALID)?,
            reader,
            channels,
            packet: OggPacket::default(),
            samples: vec![0.0; MAX_PACKET_SAMPLES * channels],
            pending: 0..0,
            end: 0,
            failed,
        });
        if !audio.advance(0).map_err(|_| INVALID)? {
            return Err(INVALID.into());
        }
        Ok(audio)
    }

    fn advance(&mut self, target: u64) -> opus_pure::Result<bool> {
        // Skip compressed packets up to the Opus 80 ms pre-roll plus one maximum packet.
        let preroll = (MAX_PACKET_SAMPLES + 3840) as u64 * self.channels as u64;
        while self.end <= target {
            if self.packet.end_of_stream {
                self.pending = 0..0;
                return Ok(false);
            }
            if !self.reader.read_packet_into(&mut self.packet)? {
                return Err(opus_pure::Error::InvalidArgument("missing end of stream"));
            }
            let data = &self.packet.data;
            let frames = if target - self.end > preroll {
                packet::samples_48k(data)?
            } else {
                self.decoder
                    .decode(data, MAX_PACKET_SAMPLES, &mut self.samples)?
            };
            self.pending = self.trim.keep_range(&self.packet, frames * self.channels);
            self.end += self.pending.len() as u64;
        }
        self.pending.start = self.pending.end - (self.end - target) as usize;
        Ok(true)
    }
}

impl Iterator for Audio {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.pending.is_empty() {
            match self.advance(self.end) {
                Ok(true) => {}
                Ok(false) => return None,
                Err(error) => {
                    let reason = match error {
                        opus_pure::Error::Io(_) => "io",
                        opus_pure::Error::InvalidStream(_) => "container",
                        opus_pure::Error::InvalidPacket(_) => "packet",
                        opus_pure::Error::InvalidArgument(_) => "incomplete",
                        _ => "codec",
                    };
                    eprintln!(r#"{{"event":"opus_failed","reason":"{reason}"}}"#);
                    self.failed.store(true, Ordering::Relaxed);
                    self.packet.end_of_stream = true;
                    return None;
                }
            }
        }
        self.pending.next().map(|i| self.samples[i])
    }
}

impl Source for Audio {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        ChannelCount::new(self.channels as u16).unwrap()
    }

    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).unwrap()
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let frames = pos.as_nanos() * u128::from(RATE) / 1_000_000_000;
        let target = u64::try_from(frames * self.channels as u128).unwrap_or(u64::MAX);
        if target >= self.end - self.pending.len() as u64
            && matches!(self.advance(target), Ok(true))
        {
            return Ok(());
        }
        Err(SeekError::NotSupported {
            underlying_source: "Ogg Opus",
        })
    }
}
