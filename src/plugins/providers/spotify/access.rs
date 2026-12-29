use crate::plugins::providers::Refusal;
use librespot_core::SpotifyId;
use std::sync::{Mutex, MutexGuard};
use tokio::time::{Duration, Instant, sleep, sleep_until};

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/spotify/access.rs"]
mod tests;

const GAP: Duration = Duration::from_millis(200);
const CLOSED_GAP: Duration = Duration::from_secs(1);
const NEW_PAUSES: &[Duration] = &[Duration::from_secs(1), Duration::from_secs(3)];
const PROVEN_PAUSES: &[Duration] = &[
    Duration::from_secs(3),
    Duration::from_secs(5),
    Duration::from_secs(10),
];
const PROBES: usize = 5;

/// Spotify's reply to a request for the key of one recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Given,
    Refused,
    /// The recording itself is unavailable, which says nothing about the account.
    Missing,
    Unclear,
}

#[derive(Default)]
struct State {
    given: bool,
    closed: bool,
    refused: Option<SpotifyId>,
    last: Option<(SpotifyId, Refusal)>,
}

/// Whether Spotify still gives song keys to the signed-in account.
#[derive(Default)]
pub(super) struct Access {
    state: Mutex<State>,
    // One request at a time. Holds the moment of the previous one.
    lane: tokio::sync::Mutex<Option<Instant>>,
}

impl Access {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn given(&self) -> bool {
        self.state().given
    }

    pub fn closed(&self) -> bool {
        self.state().closed
    }

    /// Why the latest attempt to play this recording was refused.
    pub fn refusal(&self, track: SpotifyId) -> Option<Refusal> {
        self.state()
            .last
            .filter(|(id, _)| *id == track)
            .map(|(_, refusal)| refusal)
    }

    pub fn begin(&self) {
        self.state().last = None;
    }

    pub fn reset(&self) {
        *self.state() = State::default();
    }

    pub fn accept(&self) {
        *self.state() = State {
            given: true,
            ..State::default()
        };
    }

    // Two different recordings must be refused before the account counts as closed.
    fn refuse(&self, track: SpotifyId) {
        let mut state = self.state();
        let refusal = if state.given {
            Refusal::Now
        } else {
            state.closed |= state.refused.is_some_and(|id| id != track);
            state.refused.get_or_insert(track);
            Refusal::Account
        };
        state.last = Some((track, refusal));
    }

    async fn ask(&self, request: impl Future<Output = Answer>) -> Answer {
        let gap = if self.closed() { CLOSED_GAP } else { GAP };
        let mut previous = self.lane.lock().await;
        if let Some(at) = *previous {
            sleep_until(at + gap).await;
        }
        *previous = Some(Instant::now());
        request.await
    }

    /// Finds out why a recording did not play. A refusal can be momentary, so it is
    /// repeated after growing pauses unless the account is already known to be closed.
    pub async fn settle<F: Future<Output = Answer>>(
        &self,
        track: SpotifyId,
        request: impl Fn() -> F,
    ) -> Answer {
        let pauses = match (self.closed(), self.given()) {
            (true, _) => &[],
            (_, true) => PROVEN_PAUSES,
            _ => NEW_PAUSES,
        };
        let mut answer = self.ask(request()).await;
        for &pause in pauses {
            if answer != Answer::Refused {
                break;
            }
            sleep(pause).await;
            answer = self.ask(request()).await;
        }
        match answer {
            Answer::Given => self.accept(),
            Answer::Refused => self.refuse(track),
            Answer::Missing | Answer::Unclear => {}
        }
        answer
    }

    /// Checks the account without playing anything. Only a key or two plain refusals
    /// decide. Any other reply leaves the question open.
    pub async fn probe<F: Future<Output = Answer>>(
        &self,
        tracks: impl IntoIterator<Item = SpotifyId>,
        request: impl Fn(SpotifyId) -> F,
    ) {
        for track in tracks.into_iter().take(PROBES) {
            match self.ask(request(track)).await {
                Answer::Given => return self.accept(),
                Answer::Refused => self.refuse(track),
                Answer::Missing => continue,
                Answer::Unclear => return,
            }
            if self.closed() {
                return;
            }
        }
    }
}
