use super::*;
use std::io::Cursor;
use std::time::Instant;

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
    let offset = position_decoder(&mut decoder, source, &request, duration, seekable)?;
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
