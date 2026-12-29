use super::*;
use std::cell::RefCell;
use std::future::ready;

const FIRST: &str = "1301WleyT98MSxVHPZCA6M";
const SECOND: &str = "4uLU6hMCjMI75M1A2tKUQC";

fn id(raw: &str) -> SpotifyId {
    SpotifyId::from_base62(raw).unwrap()
}

/// Replies in order, then keeps repeating the last one.
struct Replies(RefCell<Vec<Answer>>);

impl Replies {
    fn new(replies: &[Answer]) -> Self {
        Self(RefCell::new(replies.iter().rev().copied().collect()))
    }

    fn next(&self) -> std::future::Ready<Answer> {
        let mut replies = self.0.borrow_mut();
        let last = replies.len() == 1;
        ready(if last {
            replies[0]
        } else {
            replies.pop().unwrap()
        })
    }
}

async fn probe(access: &Access, replies: &[(&str, Answer)]) -> usize {
    let asked = RefCell::new(0);
    let tracks = replies.iter().map(|(raw, _)| id(raw));
    let request = |_| {
        let answer = replies[*asked.borrow()].1;
        *asked.borrow_mut() += 1;
        ready(answer)
    };
    access.probe(tracks, request).await;
    asked.into_inner()
}

#[tokio::test(start_paused = true)]
async fn only_plain_refusals_of_two_recordings_close_an_account() {
    use Answer::*;
    for (replies, closed, asked) in [
        (&[(FIRST, Refused), (SECOND, Refused)][..], true, 2),
        (&[(FIRST, Refused), (FIRST, Refused)], false, 2),
        (&[(FIRST, Refused), (SECOND, Unclear)], false, 2),
        (&[(FIRST, Unclear), (SECOND, Refused)], false, 1),
        (&[(FIRST, Refused), (SECOND, Given)], false, 2),
        (
            &[(FIRST, Missing), (FIRST, Refused), (SECOND, Refused)],
            true,
            3,
        ),
    ] {
        let access = Access::default();
        assert_eq!(probe(&access, replies).await, asked, "{:?}", replies[0].1);
        assert_eq!(access.closed(), closed);
    }
}

#[tokio::test(start_paused = true)]
async fn a_probe_is_bounded_when_recordings_are_missing() {
    let access = Access::default();
    let missing = [(FIRST, Answer::Missing); 9];
    assert_eq!(probe(&access, &missing).await, PROBES);
    assert!(!access.closed() && !access.given());
}

#[tokio::test(start_paused = true)]
async fn an_account_that_received_a_key_is_refused_only_for_now() {
    let access = Access::default();
    access.accept();
    for raw in [FIRST, SECOND] {
        let replies = Replies::new(&[Answer::Refused]);
        let answer = access.settle(id(raw), || replies.next()).await;
        assert_eq!(answer, Answer::Refused);
        assert_eq!(access.refusal(id(raw)), Some(Refusal::Now));
    }
    assert!(!access.closed());
}

#[tokio::test(start_paused = true)]
async fn refusals_are_repeated_after_pauses_and_a_late_key_wins() {
    let access = Access::default();
    let start = Instant::now();
    let replies = Replies::new(&[Answer::Refused, Answer::Refused, Answer::Given]);
    let answer = access.settle(id(FIRST), || replies.next()).await;
    assert_eq!(answer, Answer::Given);
    assert_eq!(start.elapsed(), Duration::from_secs(4));
    assert!(access.given() && access.refusal(id(FIRST)).is_none());
}

#[tokio::test(start_paused = true)]
async fn a_closed_account_asks_once_per_attempt_and_reopens_with_a_key() {
    let access = Access::default();
    probe(
        &access,
        &[(FIRST, Answer::Refused), (SECOND, Answer::Refused)],
    )
    .await;
    assert!(access.closed());
    let start = Instant::now();
    let replies = Replies::new(&[Answer::Refused, Answer::Given]);
    access.settle(id(FIRST), || replies.next()).await;
    assert_eq!(start.elapsed(), CLOSED_GAP);
    assert_eq!(access.refusal(id(FIRST)), Some(Refusal::Account));
    assert!(access.refusal(id(SECOND)).is_none());
    access.begin();
    assert!(access.refusal(id(FIRST)).is_none() && access.closed());
    access.settle(id(FIRST), || replies.next()).await;
    assert!(access.given() && !access.closed());
}

#[tokio::test(start_paused = true)]
async fn an_unclear_reply_never_counts_as_a_refusal() {
    let access = Access::default();
    for answer in [Answer::Unclear, Answer::Missing] {
        let replies = Replies::new(&[Answer::Refused, answer]);
        assert_eq!(access.settle(id(FIRST), || replies.next()).await, answer);
        assert!(access.refusal(id(FIRST)).is_none());
    }
    assert!(!access.closed());
}
