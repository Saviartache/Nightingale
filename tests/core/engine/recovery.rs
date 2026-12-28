use super::*;

#[test]
fn playback_is_retried_five_times_with_growing_pauses() {
    let mut recovery = Recovery::default();
    let delays: Vec<_> = std::iter::from_fn(|| recovery.retry(7_000))
        .map(|delay| delay.as_secs())
        .collect();
    assert_eq!(delays, [1, 1, 5, 5, 10]);
    assert_eq!(recovery.attempt(), Recovery::ATTEMPTS);
    assert_eq!(recovery.retry(7_000), None);
}

#[test]
fn only_audio_played_past_the_failure_restores_the_attempts() {
    let mut recovery = Recovery::default();
    recovery.progress(60_000);
    recovery.retry(7_000);
    recovery.retry(7_000);
    recovery.progress(0);
    recovery.progress(16_999);
    assert_eq!(recovery.attempt(), 2);
    recovery.progress(17_000);
    assert_eq!(recovery.attempt(), 0);
    recovery.retry(u64::MAX);
    recovery.progress(u64::MAX - 1);
    assert_eq!(recovery.attempt(), 1);
}

#[test]
fn refusals_back_off_respect_the_server_and_stop() {
    let mut refusals = Forbidden::default();
    let millis = |delay: Option<Duration>| delay.map(|d| d.as_millis());
    assert_eq!(millis(refusals.delay(None)), Some(200));
    assert_eq!(
        refusals.delay(Some(Duration::from_secs(8))),
        Some(Duration::from_secs(8))
    );
    for expected in [800, 1600, 3200] {
        assert_eq!(millis(refusals.delay(None)), Some(expected));
    }
    assert_eq!(refusals.delay(None), None);
}
