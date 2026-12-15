use super::*;

#[test]
fn waveform_decodes_local_audio_and_rejects_missing_or_invalid_files() {
    let temp = tempfile::tempdir().unwrap();
    let store = Storage::at(temp.path().join("store")).unwrap();
    let path = format!("music/{:064x}.wav", 42);
    let file = store.media_path(&path).unwrap();
    let token = Arc::new(());
    let active = Arc::downgrade(&token);
    assert!(analyze(&store, &path, None, &active).is_none());
    std::fs::write(&file, b"broken").unwrap();
    assert!(analyze(&store, &path, None, &active).is_none());

    let mut wav = crate::library::tests::wav();
    wav[44..46].copy_from_slice(&i16::MAX.to_le_bytes());
    std::fs::write(file, wav).unwrap();
    let analysis = analyze(&store, &path, None, &active).unwrap();
    assert_eq!(analysis.sample_rate_hz, Some(8_000));
    assert_eq!(analysis.bitrate_kbps, Some(128));
    let peaks = analysis.peaks;
    assert_eq!(peaks.len(), 64);
    assert_eq!(peaks[0], 1.0);
    assert!(peaks[1..].iter().all(|sample| *sample == 0.0));
}

#[test]
fn legacy_mp3_uses_the_encoded_bitrate_and_decoder_sample_rate() {
    let temp = tempfile::tempdir().unwrap();
    let store = Storage::at(temp.path().join("store")).unwrap();
    let path = format!("music/{:064x}.mp3", 7);
    // Unpadded MPEG-1 Layer III frames with silent side information and payload.
    let mut frame = [0; 417];
    frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x64]);
    std::fs::write(store.media_path(&path).unwrap(), frame.repeat(12)).unwrap();
    let token = Arc::new(());
    let analysis = analyze(&store, &path, None, &Arc::downgrade(&token)).unwrap();
    assert_eq!(analysis.sample_rate_hz, Some(44_100));
    assert_eq!(analysis.bitrate_kbps, Some(128));
}

#[test]
fn envelope_preserves_relative_loudness_silence_and_short_tracks() {
    let token = Arc::new(());
    let active = Arc::downgrade(&token);
    let audio = [0.0, -0.25, 1.0, -1.0].into_iter();
    let peaks = envelope(audio, 4, &active).unwrap();
    assert_eq!(&*peaks, &[0.0, 0.5, 1.0, 1.0]);
    let silent = envelope(std::iter::repeat(0.0), BINS + 1, &active).unwrap();
    assert_eq!(&*silent, &[0.0; BINS]);
}

#[test]
fn canceled_and_oversized_jobs_do_not_read_samples() {
    let token = Arc::new(());
    let active = Arc::downgrade(&token);
    let audio = std::iter::from_fn(|| panic!("read canceled audio"));
    assert!(envelope(audio.clone(), SAMPLE_LIMIT + 1, &active).is_none());
    drop(token);
    assert!(envelope(audio, 1024, &active).is_none());
}

#[test]
fn a_late_result_cannot_replace_the_new_track() {
    let mut waveform = Waveform {
        ticket: 2,
        pending: Some(Arc::new(())),
        ..Default::default()
    };
    let result = |peak: f32, hz, kbps| Analysis {
        peaks: Arc::from([peak]),
        sample_rate_hz: Some(hz),
        bitrate_kbps: Some(kbps),
    };
    waveform.loaded(1, result(0.75, 44_100, 128));
    assert!(waveform.peaks.is_empty());
    assert_eq!(waveform.sample_rate_hz, None);
    assert_eq!(waveform.bitrate_kbps, None);
    waveform.loaded(2, result(0.5, 48_000, 320));
    assert_eq!(&*waveform.peaks, &[0.5]);
    assert_eq!(waveform.sample_rate_hz, Some(48_000));
    assert_eq!(waveform.bitrate_kbps, Some(320));
}
