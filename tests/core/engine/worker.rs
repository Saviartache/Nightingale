use super::*;
use std::io::Cursor;
use std::time::Instant;

#[test]
fn skip_only_empty_id3_headers_on_buffered_audio() {
    let mut bytes = b"ID3\x04\0\0\0\0\0\0".to_vec();
    bytes.extend(crate::library::tests::wav());
    let mut input = Cursor::new(bytes);
    assert!(Decoder::new(input.clone()).is_err());
    skip_empty_id3(&mut input).unwrap();
    assert_eq!(input.position(), 10);
    assert_eq!(Decoder::new(input.clone()).unwrap().count(), 64);
    for (i, v) in [(9, 20), (5, 0x10), (3, 5)] {
        input.get_mut()[i] = v;
        input.set_position(0);
        skip_empty_id3(&mut input).unwrap();
        assert_eq!(input.position(), 0);
        input.get_mut()[i] = b"ID3\x04\0\0\0\0\0\0"[i];
    }
}

fn start(
    source: &PlaybackSource,
    seekable: bool,
    manual: bool,
) -> Result<(u64, usize), &'static str> {
    let bytes = crate::library::tests::wav();
    let len = bytes.len() as u64;
    let mut builder = Decoder::builder().with_data(Cursor::new(bytes));
    if seekable {
        builder = builder.with_byte_len(len);
    }
    let mut decoder = builder.build().unwrap();
    let request = Request {
        position: 4,
        seek_after: manual.then(Instant::now),
        ..Default::default()
    };
    let duration = duration_ms(source, decoder.total_duration());
    let offset = position_decoder(
        &mut decoder,
        source,
        &request,
        duration,
        seekable.then_some(Duration::ZERO),
    )?;
    Ok((offset, decoder.count()))
}

#[test]
fn forward_only_streams_play_from_zero_on_resume_but_keep_explicit_seek_errors() {
    for source in [
        PlaybackSource::Direct("test", "fixture:song".into()),
        PlaybackSource::Preview("test", "fixture:preview".into()),
    ] {
        assert_eq!(start(&source, false, false), Ok((0, 64)));
        assert!(start(&source, false, true).is_err());
        assert_eq!(start(&source, true, false), Ok((4, 32)));
        assert_eq!(start(&source, true, true), Ok((4, 32)));
    }
}

#[test]
fn resumed_audio_skips_only_the_remainder_and_reports_the_full_position() {
    let data = crate::library::tests::wav();
    let source = PlaybackSource::Direct("test", "fixture:song".into());
    for (origin, remaining) in [(12_000, 32), (12_004, 64)] {
        let mut decoder = Decoder::builder()
            .with_data(Cursor::new(data.clone()))
            .with_byte_len(data.len() as u64)
            .build()
            .unwrap();
        let request = Request {
            position: 12_004,
            ..Default::default()
        };
        let origin = Some(Duration::from_millis(origin));
        let start = position_decoder(&mut decoder, &source, &request, 30_000, origin);
        assert_eq!(start, Ok(request.position));
        assert_eq!(decoder.count(), remaining);
    }
}
