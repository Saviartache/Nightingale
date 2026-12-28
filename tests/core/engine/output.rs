use super::*;
use crate::core::engine::{Control, interrupt::Interrupt, request::Request};
use futures::{StreamExt, channel::mpsc};
use tokio::{runtime::Handle, sync::watch};

#[tokio::test(start_paused = true)]
async fn missing_device_allows_only_three_retries_per_playback() {
    let (mut events, mut receiver) = mpsc::channel(8);
    let mut retries = Retries::default();
    let mut attempts = 0;
    let start = tokio::time::Instant::now();
    let result = retries
        .reopen(&mut events, 0, || {
            attempts += 1;
            None::<()>
        })
        .await;
    assert!(matches!(result, Err(Failure::OutputUnavailable)));
    assert_eq!(attempts, 3);
    assert_eq!(start.elapsed(), Duration::from_millis(1_750));
    assert_eq!(
        receiver.try_recv().unwrap(),
        (0, PlaybackEvent::Buffering(true))
    );
    assert!(receiver.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn opening_a_broken_device_does_not_restart_the_budget() {
    let (mut events, _receiver) = mpsc::channel(8);
    let mut retries = Retries::default();
    let mut attempts = 0;
    let mut open = || {
        attempts += 1;
        (attempts == 2).then_some(())
    };
    assert!(retries.reopen(&mut events, 0, &mut open).await.is_ok());
    assert!(matches!(
        retries.reopen(&mut events, 0, open).await,
        Err(Failure::OutputUnavailable)
    ));
    assert_eq!(attempts, 3);
}

#[tokio::test]
async fn replacing_the_request_cancels_the_delay_before_opening_a_device() {
    let (commands, requests) = watch::channel(Request::default());
    let (mut events, mut receiver) = mpsc::channel(8);
    let worker = tokio::task::spawn_blocking(move || {
        let mut interrupt = Interrupt::new(Handle::current(), requests, 0);
        interrupt.wait(Retries::default().reopen(&mut events, 0, || -> Option<()> {
            panic!("cancelled output must not reopen")
        }))
    });
    assert_eq!(
        receiver.next().await.unwrap(),
        (0, PlaybackEvent::Buffering(true))
    );
    commands.send_modify(|request| request.update(Control::Stop));
    assert!(worker.await.unwrap().is_err());
}

#[test]
fn replacement_device_keeps_the_partial_block_and_buffered_samples() {
    let (_commands, requests) = watch::channel(Request {
        volume: 1.0,
        ..Request::default()
    });
    let (audio, input) = tokio::sync::mpsc::channel(1);
    let (recycle, mut feedback) = tokio::sync::mpsc::channel(2);
    let mut pcm = Pcm::new(
        ChannelCount::new(1).unwrap(),
        SampleRate::new(8_000).unwrap(),
        requests,
        0,
        input,
        recycle,
        vec![0.1, 0.2],
    )
    .unwrap();
    let (events, mut receiver) = mpsc::channel(8);
    pcm.frames.events = Some((0, events));
    audio.try_send(vec![0.3, 0.4]).unwrap();
    let (mut source, mut release) = Attached::new(Box::new(pcm));
    assert_eq!(source.next(), Some(0.1));
    drop(source);
    let mut pcm = release.try_recv().unwrap();
    pcm.reattached();
    let (mut replacement, _release) = Attached::new(pcm);
    assert!(receiver.try_recv().is_err());
    assert_eq!(replacement.next(), Some(0.2));
    assert_eq!(
        receiver.try_recv().unwrap(),
        (0, PlaybackEvent::Buffering(false))
    );
    assert_eq!(replacement.next(), Some(0.3));
    assert_eq!(replacement.next(), Some(0.4));
    assert_eq!(feedback.try_recv().unwrap(), vec![0.1, 0.2]);
}
