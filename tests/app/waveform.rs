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
fn waveform_follows_the_recorded_sections_at_their_actual_positions() {
    let mut wav = crate::library::tests::wav();
    let (sections, _) = wav[44..].as_chunks_mut::<32>();
    for (section, magnitude) in sections.iter_mut().zip([0i16, 2048, 8192, 0]) {
        section.as_chunks_mut::<2>().0.fill(magnitude.to_le_bytes());
    }
    let token = Arc::new(());
    let decoder = Decoder::try_from(std::io::Cursor::new(wav)).unwrap();
    let peaks = decode(decoder, 0, None, &Arc::downgrade(&token)).peaks;
    assert_eq!(peaks.len(), 64);
    for (section, height) in peaks.as_chunks::<16>().0.iter().zip([0.0, 0.5, 1.0, 0.0]) {
        assert!(section.iter().all(|sample| *sample == height));
    }
}

fn streaming() -> (tempfile::TempDir, Storage, NativePlaybackEngine, Playback) {
    use crate::core::Track;
    use crate::network::Filters;

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let (native, _events) = NativePlaybackEngine::new(
        storage.clone(),
        crate::network::client().unwrap(),
        Filters::default(),
    )
    .unwrap();
    let mut player = Playback::default();
    player.queue.push(Track {
        id: "remote-a".into(),
        ..Track::default()
    });
    player.active = true;
    player.streaming = true;
    (temp, storage, native, player)
}

#[tokio::test]
async fn switching_between_streams_clears_the_previous_track_and_cancels_its_preview() {
    let (_temp, storage, native, mut player) = streaming();
    let mut wave = Waveform::default();
    let _ = wave.sync(&storage, &player, &native);
    let _ = wave.start(|_| None);
    let ticket = wave.ticket;
    let active = Arc::downgrade(wave.pending.as_ref().unwrap());
    wave.peaks = Arc::from([0.5]);
    player.queue.tracks[0].id = "remote-b".into();
    let _ = wave.sync(&storage, &player, &native);
    assert!(active.upgrade().is_none());
    wave.loaded(
        ticket,
        Analysis {
            peaks: Arc::from([1.0]),
            ..Analysis::default()
        },
    );
    assert!(wave.peaks.is_empty());
}

#[tokio::test]
async fn a_complete_waveform_survives_seek_but_not_replacement_of_the_same_track() {
    use crate::core::PlaybackSource;
    use crate::core::engine::{Control, PlaybackEngine};

    let (_temp, storage, native, player) = streaming();
    let mut wave = Waveform::default();
    let _ = wave.sync(&storage, &player, &native);
    let _ = wave.start(|_| None);
    wave.loaded(
        wave.ticket,
        Analysis {
            peaks: Arc::from([0.25, 1.0]),
            ..Analysis::default()
        },
    );
    native.control(Control::Seek(1_000)).unwrap();
    let _ = wave.sync(&storage, &player, &native);
    assert_eq!(&*wave.peaks, &[0.25, 1.0]);

    let replacement = PlaybackSource::Direct("test", "fixture:replacement".into());
    native.play(replacement, 0, 0.0).unwrap();
    let _ = wave.sync(&storage, &player, &native);
    assert!(wave.peaks.is_empty());
    assert!(!wave.complete);
}

#[test]
fn failed_read_ahead_keeps_the_measured_part_of_a_stream() {
    let mut wave = Waveform {
        pending: Some(Arc::new(())),
        peaks: Arc::from([0.5, 0.0]),
        ..Waveform::default()
    };
    wave.loaded(wave.ticket, Analysis::default());
    assert!(!wave.complete);
    assert_eq!(&*wave.peaks, &[0.5, 0.0]);
}

#[test]
fn a_cache_miss_does_not_consume_the_preview_attempt_for_this_revision() {
    let mut wave = Waveform::default();
    let mut attempts = 0;
    for _ in 0..2 {
        let _ = wave.preview(7, 1_000, || {
            attempts += 1;
            None
        });
    }
    assert_eq!(attempts, 2);
}

#[test]
fn seeking_cancels_the_old_analysis_even_while_the_new_preview_is_unavailable() {
    let mut wave = Waveform {
        preview_revision: Some(1),
        peaks: Arc::from([0.5, 0.0]),
        ..Waveform::default()
    };
    let _ = wave.start(|_| None);
    let active = Arc::downgrade(wave.pending.as_ref().unwrap());
    let _ = wave.preview(1, 1_000, || panic!("duplicate preview"));
    assert!(active.upgrade().is_some());
    let _ = wave.preview(2, 1_000, || None);
    assert!(active.upgrade().is_none());
    wave.loaded(
        wave.ticket,
        Analysis {
            peaks: Arc::from([1.0]),
            ..Analysis::default()
        },
    );
    assert_eq!(&*wave.peaks, &[0.5, 0.0]);
    assert!(!wave.complete);
}

#[test]
fn a_truncated_decoder_cannot_replace_the_live_waveform_with_silence() {
    let token = Arc::new(());
    let active = Arc::downgrade(&token);
    assert!(envelope([1.0; 8].into_iter(), BINS, &active).is_none());
    let samples = std::iter::repeat_n(0.5, 2 * BINS - 1);
    let peaks = envelope(samples, 2 * BINS, &active).unwrap();
    assert_eq!(&*peaks, &[1.0; BINS]);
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
