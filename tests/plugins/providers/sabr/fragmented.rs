use super::{Segment, Window};
use crate::core::fmp4;
use rodio::{Decoder, Source};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};

fn initialization() -> Segment {
    Segment {
        init: true,
        bytes: fmp4::initialization(),
        ..Default::default()
    }
}

fn fragment(number: u32) -> Segment {
    Segment {
        bytes: fmp4::fragment(number),
        sequence: number.into(),
        start_ms: Some(u64::from(number - 1) * 23),
        duration_ms: Some(23),
        ..Default::default()
    }
}

struct Live {
    window: Arc<Mutex<Window>>,
    pos: u64,
    size: u64,
}

impl Read for Live {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos == self.size || buf.is_empty() {
            return Ok(0);
        }
        let chunk = self
            .window
            .lock()
            .unwrap()
            .get(self.pos, self.size)
            .expect("decoder requested a fragment before it was available");
        let start = chunk.index(self.pos, self.size).unwrap();
        let count = (&chunk.data[start..]).read(buf)?;
        self.pos += count as u64;
        Ok(count)
    }
}

impl Seek for Live {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[test]
fn decodes_aac_before_the_next_fragment_arrives() {
    let (init, first, second) = (initialization(), fragment(1), fragment(2));
    let size = (init.bytes.len() + first.bytes.len() + second.bytes.len()) as u64;
    let window = Arc::new(Mutex::new(Window::default()));
    window
        .lock()
        .unwrap()
        .replace(vec![init, first], size)
        .unwrap();
    let reader = Live {
        window: window.clone(),
        pos: 0,
        size,
    };
    let mut decoder = Decoder::builder()
        .with_data(reader)
        .with_byte_len(size)
        .with_seekable(false)
        .build()
        .unwrap();
    assert_eq!(decoder.channels().get(), 2);
    assert_eq!(decoder.sample_rate().get(), 44100);
    for _ in 0..2048 {
        assert_eq!(decoder.next(), Some(0.0));
    }
    window.lock().unwrap().replace(vec![second], size).unwrap();
    assert_eq!(decoder.count(), 2048);
}
