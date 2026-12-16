use super::sources::{Key, Lookup, resolve};
use super::*;
use iced::task::Handle;

// While the current recording is still streaming, defer work on the next one.
// Short-lived responses can only be handed off near the end of playback.
const RESOLVE_MS: u64 = 9 * 60_000;
const BUFFER_MS: u64 = 8_000;

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Resolving(Lookup),
    RetryAtEnd,
    Ready,
    Buffering {
        full_only: bool,
    },
    Done,
}

#[derive(Default)]
pub(super) struct Ahead {
    pub(super) ticket: u64,
    target: Option<Key>,
    phase: Phase,
    task: Option<Handle>,
    rules: Option<Handle>,
}

impl Ahead {
    pub fn matches(&self, track: &Track) -> bool {
        self.target.as_ref().is_some_and(|key| key.matches(track))
    }

    pub fn lookup(&self, track: &Track) -> Option<Lookup> {
        match &self.phase {
            Phase::Resolving(lookup) if self.matches(track) => Some(lookup.clone()),
            _ => None,
        }
    }

    pub fn cancel(&mut self) {
        self.ticket = self.ticket.wrapping_add(1);
        self.task = None;
        self.rules = None;
        self.target = None;
        self.phase = Phase::Idle;
    }

    fn resolve(&mut self, providers: ProviderRegistry, track: &Track) -> Task<Message> {
        let ticket = self.ticket;
        let lookup = resolve(providers, track.clone(), false);
        self.phase = Phase::Resolving(lookup.clone());
        let (task, handle) =
            Task::perform(lookup, move |r| Message::Prepared(ticket, r)).abortable();
        self.task = Some(handle.abort_on_drop());
        task
    }

    fn prepare_rules(&mut self, filters: &Filters, provider: &str) -> Task<Message> {
        if self.rules.is_some() || !filters.enabled(provider) {
            return Task::none();
        }
        let filters = filters.clone();
        let (task, handle) = Task::future(async move {
            if filters.refresh().await.is_err() {
                eprintln!(r#"{{"event":"filter_update_failed"}}"#);
            }
        })
        .abortable();
        self.rules = Some(handle.abort_on_drop());
        task.discard()
    }
}

impl Playback {
    fn can_handoff(&self) -> bool {
        self.duration != 0 && self.time_left(self.position) <= BUFFER_MS
    }

    pub(super) fn time_left(&self, position: u64) -> u64 {
        self.duration
            .saturating_sub(position)
            .saturating_mul(u64::from(NORMAL_SPEED))
            / u64::from(self.speed)
    }
}

impl Model {
    pub(super) fn cancel_prefetch(&mut self) {
        self.player.ahead.cancel();
        self.native.cancel_staged();
    }

    pub(in crate::app) fn clear_audio_cache(&mut self) {
        self.cancel_prefetch();
        self.player.sources = Sources::default();
        self.native.clear_cache();
    }

    pub(super) fn approaching_end(&mut self, previous: u64) -> Task<Message> {
        let before = self.player.time_left(previous);
        let left = self.player.time_left(self.player.position);
        let ready = match self.player.ahead.phase {
            Phase::Ready => self.native.current_cached(),
            Phase::RetryAtEnd => self.player.can_handoff(),
            _ => false,
        };
        if ready
            || [RESOLVE_MS, continuation::SEARCH_MS, BUFFER_MS]
                .iter()
                .any(|&ms| before > ms && left <= ms)
        {
            return self.prefetch();
        }
        Task::none()
    }

    pub(in crate::app) fn prefetch(&mut self) -> Task<Message> {
        Task::batch([self.plan_continuation(false), self.prefetch_audio()])
    }

    fn prefetch_audio(&mut self) -> Task<Message> {
        let player = &mut self.player;
        let left = player.time_left(player.position);
        let full_only = !player.can_handoff();
        let next = queue::upcoming(&player.queue, &self.providers).filter(|track| {
            self.config.auto_advance
                && self.config.preload_next
                && player.is_playing()
                && track.local_path.is_none()
                && track.provider != "radio101"
                && player
                    .queue
                    .current()
                    .is_none_or(|t| t.provider != "radio101")
        });
        let Some(next) = next else {
            if player.ahead.target.is_some() {
                self.cancel_prefetch();
            }
            return Task::none();
        };
        let ahead = &mut player.ahead;
        if !ahead.matches(next) || matches!(ahead.phase, Phase::RetryAtEnd) && !full_only {
            ahead.cancel();
            self.native.cancel_staged();
            ahead.target = Some(Key::new(next));
            ahead.phase = Phase::Ready;
        }
        if !matches!(ahead.phase, Phase::Ready) {
            return Task::none();
        }
        let cached = self.native.current_cached();
        if !cached && left > RESOLVE_MS {
            return Task::none();
        }
        let Some(source) = player
            .sources
            .get(next, |source| self.native.cached(source))
        else {
            return ahead.resolve(self.providers.clone(), next);
        };
        if full_only && !cached {
            return ahead.prepare_rules(&self.filters, &next.provider);
        }
        let ticket = ahead.ticket;
        let load = self.native.preload(source, full_only);
        let (task, handle) = Task::perform(load, move |result| {
            Message::Buffered(ticket, result.is_ok())
        })
        .abortable();
        ahead.task = Some(handle.abort_on_drop());
        ahead.phase = Phase::Buffering { full_only };
        task
    }

    pub(in crate::app) fn prepared(
        &mut self,
        ticket: u64,
        result: Result<PlaybackSource, String>,
    ) -> Task<Message> {
        let player = &mut self.player;
        let retry = result.is_err() && !player.can_handoff();
        let ahead = &mut player.ahead;
        if ticket != ahead.ticket || !matches!(ahead.phase, Phase::Resolving(_)) {
            return Task::none();
        }
        ahead.task = None;
        ahead.phase = Phase::Done;
        if retry {
            ahead.phase = Phase::RetryAtEnd;
            return Task::none();
        }
        if let Ok(source) = &result
            && let Some(next) = queue::upcoming(&player.queue, &self.providers)
            && ahead.matches(next)
            && next.local_path.is_none()
            && player.sources.remember(next, source)
        {
            ahead.phase = Phase::Ready;
            return self.prefetch();
        }
        Task::none()
    }

    pub(in crate::app) fn buffered(&mut self, ticket: u64, success: bool) {
        let player = &mut self.player;
        let ahead = &mut player.ahead;
        let Phase::Buffering { full_only } = ahead.phase else {
            return;
        };
        if ticket != ahead.ticket {
            return;
        }
        ahead.task = None;
        ahead.phase = Phase::Done;
        let Some(next) =
            queue::upcoming(&player.queue, &self.providers).filter(|t| ahead.matches(t))
        else {
            return;
        };
        let source = player.sources.peek(next);
        if full_only && (!success || source.is_none_or(|source| !self.native.cached(source))) {
            ahead.phase = Phase::RetryAtEnd;
        }
        // A segmented source can still serve validated chunks after a later read fails.
        if !success && !matches!(source, Some(PlaybackSource::Segments(_))) {
            player.sources.forget(next);
        }
    }
}
