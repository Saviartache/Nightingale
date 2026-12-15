use super::*;
use crate::core::equalizer::Curve;

#[test]
fn live_equalizer_edits_reach_already_buffered_audio_without_interrupting_it() {
    let current = Request {
        volume: 0.5,
        ..Request::default()
    };
    let (commands, requests) = watch::channel(current);
    let (recycle, _feedback) = mpsc::channel(BLOCKS);
    let (_audio, input) = mpsc::channel(BLOCKS);
    let mut source = Pcm::new(
        ChannelCount::new(2).unwrap(),
        SampleRate::new(8_000).unwrap(),
        requests,
        0,
        input,
        recycle,
        [0.5, -0.5].repeat(480),
    )
    .unwrap();
    let frame = |source: &mut Pcm| {
        let left = source.next().unwrap();
        assert_eq!(source.next(), Some(-left));
        left
    };
    assert_eq!(frame(&mut source), 0.25);
    commands.send_modify(|req| req.equalizer.preamp = Some(-6));
    let quiet = 0.25 * 10_f32.powf(-6.0 / 20.0);
    for _ in 0..160 {
        let value = frame(&mut source);
        assert!((quiet - 1e-6..=0.25).contains(&value));
    }
    assert!((frame(&mut source) - quiet).abs() < 1e-6);
    commands.send_modify(|req| req.equalizer = Curve::default());
    for _ in 0..160 {
        frame(&mut source);
    }
    assert_eq!(frame(&mut source), 0.25);
}

#[test]
fn callback_pauses_without_consuming_and_keeps_stereo_alignment_after_underrun() {
    let current = Request {
        volume: 0.5,
        paused: true,
        ..Request::default()
    };
    let (commands, requests) = watch::channel(current);
    let (recycle, mut feedback) = mpsc::channel(BLOCKS);
    let (audio, input) = mpsc::channel(BLOCKS);
    let mut source = Pcm::new(
        ChannelCount::new(2).unwrap(),
        SampleRate::new(8_000).unwrap(),
        requests,
        0,
        input,
        recycle,
        vec![1.0, -1.0],
    )
    .unwrap();
    assert!(source.by_ref().take(160).all(|s| s == 0.0));
    assert!(feedback.try_recv().is_err());
    commands.send_modify(|request| request.paused = false);
    assert_eq!(source.next(), Some(0.5));
    assert_eq!(source.next(), Some(-0.5));
    assert_eq!(source.next(), Some(0.0));
    assert_eq!(feedback.try_recv().unwrap(), vec![1.0, -1.0]);
    audio.try_send(vec![-0.5, 0.5]).unwrap();
    assert!(source.by_ref().take(79).all(|s| s == 0.0));
    assert_eq!(source.next(), Some(-0.25));
    assert_eq!(source.next(), Some(0.25));
    commands.send_modify(|state| state.revision += 1);
    assert!(source.take(161).count() < 161);
}
