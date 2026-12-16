use super::*;
use opus_pure::{OggOpusWriter, OpusHead};
use std::io::Cursor;

fn silence(channels: u8, packets: usize) -> Vec<u8> {
    let head = OpusHead::new(channels, 48_000).unwrap();
    let mut writer = OggOpusWriter::new(Vec::new(), head).unwrap();
    for _ in 0..packets {
        writer.write_packet(&[0xf8, 0xff, 0xfe]).unwrap();
    }
    writer.finish().unwrap()
}

#[test]
fn ogg_opus_trims_encoder_delay_and_seeks_to_the_right_frame() {
    for channels in [1, 2] {
        let failed = Arc::default();
        let mut reader = Cursor::new(silence(channels, 30));
        assert!(super::super::worker::probe_recording(&mut reader).unwrap());
        let mut audio = Audio::open(Box::new(reader), Arc::clone(&failed)).unwrap();
        assert_eq!(audio.channels().get(), u16::from(channels));
        assert_eq!(audio.sample_rate().get(), 48_000);
        assert!(audio.by_ref().take(1000).all(f32::is_finite));
        audio.try_seek(Duration::from_millis(450)).unwrap();
        assert!(audio.try_seek(Duration::from_millis(50)).is_err());
        assert_eq!(
            audio.count(),
            (30 * 960 - 312 - 450 * 48) * channels as usize
        );
        assert!(!failed.load(Ordering::Relaxed));
    }
}

#[test]
fn ogg_opus_rejects_missing_or_damaged_audio() {
    let mut data = silence(2, 2);
    *data.last_mut().unwrap() ^= 1;
    for bytes in [vec![0; 128], data] {
        let reader = Box::new(Cursor::new(bytes));
        assert!(Audio::open(reader, Arc::default()).is_err());
    }
}
