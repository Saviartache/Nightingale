use super::*;
use futures::channel::mpsc;

const REVISION: u64 = 7;

struct Audio {
    frames: Frames,
    blocks: Sender<Vec<f32>>,
    events: mpsc::Receiver<(u64, PlaybackEvent)>,
    _recycled: Receiver<Vec<f32>>,
}

impl Audio {
    fn new(speed: u16) -> Self {
        let (blocks, input) = tokio::sync::mpsc::channel(4);
        let (recycle, recycled) = tokio::sync::mpsc::channel(4);
        // One reserved slot for the callback, with no extra queue capacity.
        let (sender, events) = mpsc::channel(0);
        let mut frames = Frames::new(1, input, recycle, vec![], speed);
        frames.events = Some((REVISION, sender));
        Self {
            frames,
            blocks,
            events,
            _recycled: recycled,
        }
    }

    fn gaps(&mut self, count: usize) {
        for _ in 0..count {
            assert_eq!(self.frames.next(), Err(TryRecvError::Empty));
        }
    }

    fn expect(&mut self, waiting: bool) {
        assert_eq!(
            self.events.try_recv().unwrap(),
            (REVISION, PlaybackEvent::Buffering(waiting))
        );
    }
}

#[test]
fn device_recovery_during_a_network_gap_waits_for_real_samples() {
    let mut audio = Audio::new(NORMAL_SPEED);
    audio.gaps(20);
    audio.expect(true);
    audio.frames.reattached();
    audio.frames.resume_if_ready();
    audio.gaps(20);
    assert!(audio.events.try_recv().is_err());
    audio.blocks.try_send(vec![0.25]).unwrap();
    assert_eq!(audio.frames.next(), Ok(0.25));
    audio.expect(false);
}

#[test]
fn short_gaps_and_eof_do_not_report_buffering() {
    let mut audio = Audio::new(NORMAL_SPEED);
    audio.gaps(19);
    audio.blocks.try_send(vec![0.5]).unwrap();
    assert_eq!(audio.frames.next(), Ok(0.5));
    audio.gaps(19);
    drop(audio.blocks);
    assert_eq!(audio.frames.next(), Err(TryRecvError::Disconnected));
    assert!(audio.events.try_recv().is_err());
}

#[test]
fn long_gap_emits_one_transition_and_never_resumes_on_eof() {
    let mut audio = Audio::new(NORMAL_SPEED);
    audio.gaps(20);
    audio.expect(true);
    audio.gaps(300);
    drop(audio.blocks);
    assert_eq!(audio.frames.next(), Err(TryRecvError::Disconnected));
    assert!(audio.events.try_recv().is_err());
}

#[test]
fn full_event_queue_retries_recovery_on_regular_and_interpolated_blocks() {
    for speed in [NORMAL_SPEED, 50] {
        let mut audio = Audio::new(speed);
        audio.gaps(20);
        audio.blocks.try_send(vec![0.0]).unwrap();
        audio.blocks.try_send(vec![1.0]).unwrap();
        assert_eq!(audio.frames.next(), Ok(0.0));
        audio.expect(true);
        if speed == 50 {
            assert_eq!(audio.frames.next(), Ok(0.5));
        }
        assert_eq!(audio.frames.next(), Ok(1.0));
        audio.expect(false);
    }
}

#[test]
fn ongoing_stall_retries_when_the_ui_frees_a_slot() {
    let mut audio = Audio::new(NORMAL_SPEED);
    audio.gaps(20);
    audio.expect(true);
    audio.blocks.try_send(vec![0.5]).unwrap();
    assert_eq!(audio.frames.next(), Ok(0.5));
    audio.gaps(20);
    audio.expect(false);
    audio.gaps(1);
    audio.expect(true);
}

#[test]
fn full_event_queue_does_not_replay_a_stall_that_already_ended() {
    let mut audio = Audio::new(NORMAL_SPEED);
    audio.gaps(20);
    audio.expect(true);
    audio.blocks.try_send(vec![0.5]).unwrap();
    assert_eq!(audio.frames.next(), Ok(0.5));
    audio.gaps(20);
    audio.blocks.try_send(vec![0.25]).unwrap();
    audio.expect(false);
    assert_eq!(audio.frames.next(), Ok(0.25));
    assert!(audio.events.try_recv().is_err());
}
