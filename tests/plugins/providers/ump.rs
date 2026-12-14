use super::*;

fn part(kind: u32, body: &[u8]) -> Vec<u8> {
    assert!(body.len() < 128);
    let mut bytes = vec![kind as u8, body.len() as u8];
    bytes.extend_from_slice(body);
    bytes
}

fn header_part(id: u8, sequence: u8, size: u8) -> Vec<u8> {
    part(MEDIA_HEADER, &[8, id, 24, 140, 1, 72, sequence, 112, size])
}

#[test]
fn ump_varints_are_not_protobuf_varints() {
    for (encoded, expected) in [
        (&[0x7f][..], 127),
        (&[0x80, 2], 128),
        (&[0xbf, 255], 16_383),
        (&[0xc0, 0, 2], 16_384),
        (&[0xe0, 0, 0, 2], 2_097_152),
        (&[0xf0, 0x78, 0x56, 0x34, 0x12], 0x1234_5678),
        (&[0xff, 255, 255, 255, 255], u32::MAX),
    ] {
        for split in 0..encoded.len() {
            let mut short = &encoded[..split];
            assert_eq!(ump_int(&mut short), None);
            assert_eq!(short.len(), split);
        }
        let mut complete = encoded;
        assert_eq!(ump_int(&mut complete), Some(expected));
        assert!(complete.is_empty());
    }
}

#[test]
fn fragmented_interleaved_media_returns_only_complete_aac_segments() {
    let data = [
        part(STREAM_PROTECTION_STATUS, &[8, 1]),
        part(MEDIA_HEADER, &[8, 5, 24, 137, 1]),
        part(MEDIA_HEADER, &[8, 2, 106, 3, 8, 140, 1, 64, 1, 48, 0]),
        part(MEDIA, &[2, 1, 2]),
        part(MEDIA, &[5, 88]),
        part(MEDIA_END, &[5]),
        header_part(3, 7, 3),
        part(MEDIA, &[3, 4]),
        part(99, &[1, 2, 3]),
        part(MEDIA, &[2, 3]),
        part(MEDIA_END, &[2]),
        part(MEDIA, &[3, 5, 6]),
        part(MEDIA_END, &[3]),
    ]
    .concat();
    for chunk_size in 1..=data.len() {
        let mut parser = Parser::default();
        let mut output = Vec::new();
        for chunk in data.chunks(chunk_size) {
            output.extend(parser.push(chunk).unwrap());
        }
        parser.finish().unwrap();
        assert_eq!(output.len(), 2);
        assert!(output[0].init);
        assert_eq!(output[0].bytes, [1, 2, 3]);
        assert_eq!(output[0].offset, Some(0));
        assert_eq!(output[1].sequence, 7);
        assert!(!output[1].init);
        assert_eq!(output[1].bytes, [4, 5, 6]);
    }
}

#[test]
fn mismatched_recording_and_modified_time_are_rejected() {
    let expected = [8, 1, 18, 1, b'a', 24, 140, 1, 32, 7];
    let mut parser = Parser::for_track("a", 7);
    assert!(parser.push(&part(MEDIA_HEADER, &expected)).is_ok());
    for (id, time) in [("b", 7), ("a", 8)] {
        let mut parser = Parser::for_track(id, time);
        assert!(parser.push(&part(MEDIA_HEADER, &expected)).is_err());
    }
}

#[test]
fn partial_ranges_and_timescale_are_preserved() {
    let mut parser = Parser::default();
    let header = [
        8, 1, 24, 140, 1, 48, 100, 72, 3, 88, 123, 112, 12, 122, 6, 8, 1, 16, 5, 24, 10, 136, 1, 5,
        144, 1, 2,
    ];
    parser.push(&part(MEDIA_HEADER, &header)).unwrap();
    parser.push(&part(MEDIA, &[1, 9, 8])).unwrap();
    let output = parser.push(&part(MEDIA_END, &[1])).unwrap();
    assert_eq!(output[0].offset, Some(105));
    assert_eq!(output[0].start_ms, Some(123));
    assert_eq!(output[0].duration_ms, Some(500));
    parser.finish().unwrap();
}

#[test]
fn errors_and_protection_are_terminal_and_do_not_leak_server_text() {
    for data in [
        part(ENCRYPTED_MEDIA, &[1]),
        part(STREAM_PROTECTION_STATUS, &[8, 2]),
        part(STREAM_PROTECTION_STATUS, &[8, 3]),
        part(SABR_ERROR, &[10, 3, b'b', b'a', b'd', 16, 7]),
    ] {
        let mut parser = Parser::default();
        let error = parser.push(&data).unwrap_err();
        assert!(!error.contains("bad"));
        assert!(parser.push(&header_part(1, 3, 2)).is_err());
        assert!(parser.finish().is_err());
    }
}

#[test]
fn only_googlevideo_media_redirects_are_accepted() {
    let valid = "https://r1.googlevideo.com/videoplayback?id=1";
    let redirect = |url: &str| part(SABR_REDIRECT, &part(10, url.as_bytes()));
    let mut parser = Parser::default();
    parser.push(&redirect(valid)).unwrap();
    parser.finish().unwrap();
    assert_eq!(parser.redirect(), Some(valid));
    for url in [
        "http://r1.googlevideo.com/videoplayback",
        "https://r1.googlevideo.com/wrong",
        "https://r1.googlevideo.com.example.org/videoplayback",
    ] {
        assert!(Parser::default().push(&redirect(url)).is_err());
    }
}

#[test]
fn truncated_and_oversized_input_fails_without_emitting_media() {
    for data in [
        vec![21, 0xf0, 0xff, 0xff, 0xff, 0xff],
        part(MEDIA_HEADER, &[8, 0x80]),
        part(MEDIA_HEADER, &[106, 127, 8]),
        part(
            MEDIA_HEADER,
            &[8, 255, 255, 255, 255, 255, 255, 255, 255, 255, 2],
        ),
        part(MEDIA, &[]),
        [header_part(1, 1, 2), header_part(1, 2, 2)].concat(),
        [
            header_part(1, 1, 2),
            part(MEDIA, &[1, 9]),
            part(MEDIA_END, &[1]),
        ]
        .concat(),
    ] {
        assert!(Parser::default().push(&data).is_err());
    }
    for incomplete in [vec![0xc1], vec![21, 5, 1], header_part(1, 1, 2)] {
        let mut parser = Parser::default();
        assert!(parser.push(&incomplete).unwrap().is_empty());
        assert!(parser.finish().is_err());
    }
}
