use super::{Buffered, State, audio};

#[test]
fn initial_audio_request_uses_the_selected_format_without_claiming_buffered_data() {
    let data = audio(140, 300, 1, "1.0", 0, &[1, 2], State::Initial).unwrap();
    let state = [0x0a, 6, 0xe0, 1, 0, 0xc0, 2, 1];
    let config = [0x2a, 2, 1, 2];
    let audio = [0x82, 1, 6, 8, 0x8c, 1, 0x10, 0xac, 2];
    let client = [0x9a, 1, 11, 10, 9, 0x80, 1, 1, 0x8a, 1, 3, b'1', b'.', b'0'];
    assert_eq!(data, [&state[..], &config, &audio, &client].concat());
}

#[test]
fn init_segment_alone_acknowledges_the_format_without_a_media_range() {
    let data = audio(140, 300, 1, "1.0", 0, &[1, 2], State::Initialized).unwrap();
    let initial = audio(140, 300, 1, "1.0", 0, &[1, 2], State::Initial).unwrap();
    let initialized = [0x12, 6, 8, 0x8c, 1, 0x10, 0xac, 2];
    assert_eq!(data, [&initial[..8], &initialized, &initial[8..]].concat());
}

#[test]
fn continued_audio_request_names_the_initialized_format_and_its_segment_range() {
    let range = Buffered {
        start_ms: 0,
        duration_ms: 1000,
        first_segment: 1,
        last_segment: 2,
    };
    let data = audio(1, 0, 1, "x", 1000, b"x", State::Buffered(range)).unwrap();
    let state = [0x0a, 7, 0xe0, 1, 0xe8, 7, 0xc0, 2, 1];
    let initialized = [0x12, 2, 8, 1];
    let buffered = [
        0x1a, 13, 10, 2, 8, 1, 0x10, 0, 0x18, 0xe8, 7, 0x20, 1, 0x28, 2,
    ];
    let config = [0x2a, 1, b'x'];
    let audio = [0x82, 1, 2, 8, 1];
    let client = [0x9a, 1, 9, 10, 7, 0x80, 1, 1, 0x8a, 1, 1, b'x'];
    assert_eq!(
        data,
        [
            &state[..],
            &initialized,
            &buffered,
            &config,
            &audio,
            &client,
        ]
        .concat()
    );
}

#[test]
fn multibyte_lengths_and_unsigned_last_modified_are_preserved() {
    let version = "1".repeat(128);
    let config = vec![0x42; 65_536];
    let data = audio(140, u64::MAX, 1, &version, 0, &config, State::Initial).unwrap();
    assert_eq!(&data[8..12], &[0x2a, 0x80, 0x80, 4]);
    assert_eq!(&data[12..65_548], config);
    let format = &data[65_548..];
    assert_eq!(&format[..7], &[0x82, 1, 14, 8, 0x8c, 1, 0x10]);
    assert_eq!(&format[7..16], &[0xff; 9]);
    assert_eq!(format[16], 1);
    assert_eq!(&format[17..24], &[0x9a, 1, 0x8a, 1, 10, 0x87, 1]);
    assert!(data.ends_with(version.as_bytes()));
}

#[test]
fn invalid_identifiers_and_out_of_bounds_fields_are_rejected() {
    for id in [0, u32::MAX] {
        assert!(audio(id, 1, 1, "1", 0, b"x", State::Initial).is_err());
        assert!(audio(140, 1, id, "1", 0, b"x", State::Initial).is_err());
    }
    for version in ["", "1\n2", &"1".repeat(129)] {
        assert!(audio(140, 1, 1, version, 0, b"x", State::Initial).is_err());
    }
    assert!(audio(140, 1, 1, "1", u64::MAX, b"x", State::Initial).is_err());
    assert!(audio(140, 1, 1, "1", 0, b"", State::Initial).is_err());
    let oversize = vec![0; 65_537];
    assert!(audio(140, 1, 1, "1", 0, &oversize, State::Initial).is_err());
}

#[test]
fn invalid_segment_ranges_are_rejected_before_encoding() {
    let range = Buffered {
        start_ms: 500,
        duration_ms: 1000,
        first_segment: 1,
        last_segment: 2,
    };
    for invalid in [
        Buffered {
            duration_ms: 0,
            ..range
        },
        Buffered {
            start_ms: i64::MAX as u64,
            ..range
        },
        Buffered {
            first_segment: 3,
            ..range
        },
        Buffered {
            last_segment: u32::MAX,
            ..range
        },
    ] {
        assert!(audio(140, 1, 1, "1", 0, b"x", State::Buffered(invalid)).is_err());
    }
}
