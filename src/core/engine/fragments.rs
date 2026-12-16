use super::{
    http::Remote,
    worker::{Input, Interrupt},
};
use crate::core::Fragments;
use rodio::{Decoder, Source};
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

#[cfg(test)]
#[path = "../../../tests/core/engine/fragments.rs"]
mod tests;

const INVALID: &str = "Некорректный фрагмент аудиопотока";
const FAILED: &str = "Не удалось получить фрагмент аудиопотока";
type Data = Arc<[u8]>;

#[derive(Clone, Copy)]
enum Access {
    Playback,
    Buffered,
}

async fn fetch(stream: &Fragments, index: usize, access: Access) -> Result<Data, String> {
    let data = match access {
        Access::Playback => tokio::time::timeout(Duration::from_secs(20), stream.0.fragment(index))
            .await
            .map_err(|_| "Истекло время ожидания аудиоданных")?
            .map_err(|_| FAILED)?,
        // A 60-second part can take two minutes to play at half speed.
        Access::Buffered => {
            tokio::time::timeout(Duration::from_secs(140), stream.0.buffered_fragment(index))
                .await
                .ok()
                .flatten()
                .ok_or(FAILED)?
        }
    };
    if data.is_empty() || data.len() > 8 * 1024 * 1024 {
        return Err(INVALID.into());
    }
    Ok(data)
}

fn valid(stream: &Fragments) -> bool {
    stream.0.fragment_count() >= 2 && stream.0.duration_ms() != 0
}

async fn check(remote: &Remote, stream: &Fragments) -> Result<(), String> {
    if !valid(stream) {
        return Err(INVALID.into());
    }
    remote.checked(stream.0.provider(), stream.0.url()).await?;
    Ok(())
}

pub(super) async fn prefetch(remote: &Remote, stream: &Fragments) -> Result<(), String> {
    check(remote, stream).await?;
    futures::try_join!(
        fetch(stream, 0, Access::Playback),
        fetch(stream, 1, Access::Playback)
    )?;
    Ok(())
}

pub(super) fn decode(
    remote: &Remote,
    mut interrupt: Interrupt,
    stream: &Fragments,
    position: u64,
    failed: Arc<AtomicBool>,
) -> Result<Decoder<Box<dyn Input>>, String> {
    interrupt.wait(check(remote, stream))??;
    decoder(interrupt, stream, position, failed, Access::Playback)
}

pub(super) fn preview(
    remote: &Remote,
    interrupt: Interrupt,
    stream: &Fragments,
    failed: Arc<AtomicBool>,
) -> Option<Decoder<Box<dyn Input>>> {
    if !valid(stream) {
        return None;
    }
    remote.validate(stream.0.provider(), stream.0.url()).ok()?;
    decoder(interrupt, stream, 0, failed, Access::Buffered).ok()
}

fn decoder(
    mut interrupt: Interrupt,
    stream: &Fragments,
    position: u64,
    failed: Arc<AtomicBool>,
    access: Access,
) -> Result<Decoder<Box<dyn Input>>, String> {
    let ms = if position < stream.0.duration_ms() {
        position
    } else {
        0
    };
    let (index, base) = stream.0.fragment_at(ms);
    if !(1..stream.0.fragment_count()).contains(&index) || base > ms || ms - base > 60_000 {
        return Err(INVALID.into());
    }
    let (init, first) = interrupt.wait(async {
        futures::try_join!(fetch(stream, 0, access), fetch(stream, index, access))
    })??;
    let mut reader = Reader {
        stream: stream.clone(),
        access,
        interrupt,
        failed,
        part: Cursor::new(init),
        first: Some(first),
        pending: None,
        next: index + 1,
    };
    reader.schedule();
    let input: Box<dyn Input> = Box::new(reader);
    let decoder = Decoder::builder()
        .with_data(input)
        .with_seekable(false)
        .build()
        .map_err(|_| "Не удалось декодировать фрагментированный MP4")?;
    trim(decoder, ms - base)
}

// Discard leading frames within one fragment, preserving channel alignment.
fn trim(mut decoder: Decoder<Box<dyn Input>>, ms: u64) -> Result<Decoder<Box<dyn Input>>, String> {
    let rate = decoder.sample_rate().get();
    let channels = decoder.channels().get();
    if !(8000..=384_000).contains(&rate) || usize::from(channels) > super::equalizer::MAX_CHANNELS {
        return Err(INVALID.into());
    }
    let frames = ms * u64::from(rate) / 1000;
    let samples = usize::try_from(frames * u64::from(channels)).map_err(|_| INVALID)?;
    if samples != 0 && decoder.nth(samples - 1).is_none() {
        return Err("Не удалось перейти к выбранной позиции".into());
    }
    Ok(decoder)
}

struct Reader {
    stream: Fragments,
    access: Access,
    interrupt: Interrupt,
    failed: Arc<AtomicBool>,
    part: Cursor<Data>,
    first: Option<Data>,
    pending: Option<tokio::task::JoinHandle<Result<Data, String>>>,
    next: usize,
}

impl Reader {
    fn schedule(&mut self) {
        if self.next < self.stream.0.fragment_count() {
            let stream = self.stream.clone();
            let access = self.access;
            let index = self.next;
            self.next += 1;
            self.pending = Some(
                self.interrupt
                    .runtime
                    .spawn(async move { fetch(&stream, index, access).await }),
            );
        }
    }

    fn advance(&mut self) -> io::Result<()> {
        if let Some(first) = self.first.take() {
            self.part = Cursor::new(first);
            return Ok(());
        }
        let Some(pending) = &mut self.pending else {
            return Ok(());
        };
        let result = self.interrupt.wait(pending).map_err(io::Error::other)?;
        self.pending = None;
        let data = result
            .map_err(|_| io::Error::other(FAILED))?
            .map_err(io::Error::other)?;
        self.part = Cursor::new(data);
        self.schedule();
        Ok(())
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !buf.is_empty() && self.part.position() == self.part.get_ref().len() as u64 {
            self.advance()
                .inspect_err(|_| self.failed.store(true, Ordering::Relaxed))?;
        }
        self.part.read(buf)
    }
}

impl Seek for Reader {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        if let Some(pending) = &self.pending {
            pending.abort();
        }
    }
}
