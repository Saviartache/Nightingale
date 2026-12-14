use super::{Segment, Window};
use rodio::{Decoder, Source};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};

fn atom(kind: &[u8; 4], fields: &[u32], payload: &[u8]) -> Vec<u8> {
    let size = (8 + std::mem::size_of_val(fields) + payload.len()) as u32;
    let mut bytes = size.to_be_bytes().to_vec();
    bytes.extend(kind);
    bytes.extend(fields.iter().flat_map(|word| word.to_be_bytes()));
    bytes.extend(payload);
    bytes
}

fn initialization() -> Segment {
    // ES, decoder config, AAC-LC AudioSpecificConfig (44.1 kHz stereo), SL config.
    let descriptors = [
        3, 25, 0, 1, 0, 4, 17, 0x40, 0x15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 2, 0x12, 0x10, 6, 1,
        2,
    ];
    let esds = atom(b"esds", &[0], &descriptors);
    let mp4a = atom(b"mp4a", &[0, 1, 0, 0, 0x20010, 0, 44100 << 16], &esds);
    let tables = [
        atom(b"stsd", &[0, 1], &mp4a),
        atom(b"stts", &[0, 0], &[]),
        atom(b"stsc", &[0, 0], &[]),
        atom(b"stsz", &[0, 0, 0], &[]),
        atom(b"stco", &[0, 0], &[]),
    ];
    let mdia = [
        atom(b"mdhd", &[0, 0, 0, 44100, 0, 0x55c40000], &[]),
        atom(
            b"hdlr",
            &[0, 0, u32::from_be_bytes(*b"soun"), 0, 0, 0],
            &[0],
        ),
        atom(b"minf", &[], &atom(b"stbl", &[], &tables.concat())),
    ];
    let mut track = [0; 21];
    track[3] = 1;
    let trak = [
        atom(b"tkhd", &track, &[]),
        atom(b"mdia", &[], &mdia.concat()),
    ];
    let trex = atom(b"trex", &[0, 1, 1, 1024, 6, 0], &[]);
    let mut movie = [0; 25];
    movie[3] = 44100;
    let moov = [
        atom(b"mvhd", &movie, &[]),
        atom(b"trak", &[], &trak.concat()),
        atom(b"mvex", &[], &trex),
    ];
    let ftyp = atom(b"ftyp", &[], b"iso6\0\0\0\0iso6mp41");
    Segment {
        init: true,
        bytes: [ftyp, atom(b"moov", &[], &moov.concat())].concat(),
        ..Default::default()
    }
}

fn fragment(number: u32) -> Segment {
    let traf = [
        atom(b"tfhd", &[0x20000, 1], &[]),
        atom(b"tfdt", &[0, (number - 1) * 1024], &[]),
        atom(b"trun", &[1, 1, 0], &[]),
    ];
    let boxes = [
        atom(b"mfhd", &[0, number], &[]),
        atom(b"traf", &[], &traf.concat()),
    ];
    let mut bytes = atom(b"moof", &[], &boxes.concat());
    let n = bytes.len();
    // trun.data_offset points past the mdat header to a silent AAC stereo pair.
    bytes[n - 4..].copy_from_slice(&(n as u32 + 8).to_be_bytes());
    bytes.extend(atom(b"mdat", &[], &[0x21, 0x10, 0x04, 0x60, 0x8c, 0x1c]));
    Segment {
        bytes,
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
