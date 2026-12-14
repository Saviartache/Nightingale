use super::*;

#[test]
fn callback_pauses_without_consuming_and_keeps_stereo_alignment_after_underrun() {
    let current = Request {
        volume: 0.5,
        paused: true,
        ..Request::default()
    };
    let (commands, requests) = watch::channel(current.clone());
    let (recycle, mut feedback) = mpsc::channel(BLOCKS);
    let (audio, input) = mpsc::channel(BLOCKS);
    let mut source = Pcm {
        channels: ChannelCount::new(2).unwrap(),
        rate: SampleRate::new(8_000).unwrap(),
        requests,
        current,
        input,
        recycle,
        block: vec![1.0, -1.0],
        offset: 0,
        silence: 0,
        until_update: 0,
    };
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
