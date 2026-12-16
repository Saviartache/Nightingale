use super::*;
use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use std::collections::VecDeque;
use std::time::Duration;
use tokio::time::Instant;

const CAPACITY: usize = 5;
const MAX_AGE: Duration = Duration::from_secs(600);

pub(super) type Lookup = Shared<BoxFuture<'static, Result<PlaybackSource, String>>>;

pub(super) fn resolve(providers: ProviderRegistry, track: Track, online: bool) -> Lookup {
    async move { providers.resolve(track, online).await }
        .boxed()
        .shared()
}

pub(super) struct Key {
    provider: String,
    id: String,
    source: String,
    format: String,
    quality: String,
}

impl Key {
    pub fn new(track: &Track) -> Self {
        Self {
            provider: track.provider.clone(),
            id: track.id.clone(),
            source: track.source_id.clone(),
            format: track.format.clone(),
            quality: track.quality.clone(),
        }
    }

    pub fn matches(&self, track: &Track) -> bool {
        self.id == track.id
            && self.provider == track.provider
            && self.source == track.source_id
            && self.format == track.format
            && self.quality == track.quality
    }
}

struct Entry {
    key: Key,
    source: PlaybackSource,
    expires: Instant,
}

#[derive(Default)]
pub(super) struct Sources(VecDeque<Entry>);

impl Sources {
    pub fn peek(&self, track: &Track) -> Option<&PlaybackSource> {
        self.0
            .iter()
            .find(|entry| entry.key.matches(track))
            .map(|entry| &entry.source)
    }

    pub fn get(
        &mut self,
        track: &Track,
        cached: impl FnOnce(&PlaybackSource) -> bool,
    ) -> Option<PlaybackSource> {
        let index = self.0.iter().position(|entry| entry.key.matches(track))?;
        let entry = self.0.remove(index)?;
        // A signed URL can still identify a complete recording held by the engine.
        if entry.expires <= Instant::now() && !cached(&entry.source) {
            return None;
        }
        let source = entry.source.clone();
        self.0.push_front(entry);
        Some(source)
    }

    pub fn forget(&mut self, track: &Track) {
        self.0.retain(|entry| !entry.key.matches(track));
    }

    pub fn remember(&mut self, track: &Track, source: &PlaybackSource) -> bool {
        self.forget(track);
        let (provider, url) = match source {
            PlaybackSource::Direct(provider, url) | PlaybackSource::Preview(provider, url) => {
                (*provider, url.as_str())
            }
            PlaybackSource::Segments(stream) => (stream.0.provider(), stream.0.url()),
            PlaybackSource::Fragments(stream) => (stream.0.provider(), stream.0.url()),
            PlaybackSource::Local(_) | PlaybackSource::Pcm(_) => return false,
        };
        if provider != track.provider || url.len() > 8192 {
            return false;
        }
        self.0.truncate(CAPACITY - 1);
        self.0.push_front(Entry {
            key: Key::new(track),
            source: source.clone(),
            expires: Instant::now() + MAX_AGE,
        });
        true
    }
}

impl Model {
    pub(in crate::app) fn refresh_audio_origin(&mut self, provider: &str) -> Task<Message> {
        self.clear_audio_cache();
        let Some(track) = self.player.queue.current() else {
            return Task::none();
        };
        if self.player.request.is_none() || track.provider != provider {
            return Task::none();
        }
        // A late response from the previous site must not repopulate the source cache.
        let track = track.clone();
        self.interrupt();
        self.open(track, true)
    }

    pub(super) fn open(&mut self, track: Track, online: bool) -> Task<Message> {
        let player = &mut self.player;
        let planned = !online && track.local_path.is_none() && player.ahead.matches(&track);
        if !planned {
            self.native.cancel_staged();
        }
        player.retry_cached = false;
        if !online {
            if let Some(path) = track.local_path {
                player.ahead.cancel();
                return self.play(PlaybackSource::Local(path));
            }
            if let Some(source) = player
                .sources
                .get(&track, |source| self.native.cached(source))
                && self.providers.can_stream(&track)
            {
                player.retry_cached = true;
                // Claim an in-flight transfer before dropping the prefetch task.
                let task = self.play(source);
                self.player.ahead.cancel();
                return task;
            }
        }
        let pending = planned.then(|| player.ahead.lookup(&track)).flatten();
        player.ahead.cancel();
        let revision = player.revision;
        let lookup = pending.unwrap_or_else(|| resolve(self.providers.clone(), track, online));
        let (task, handle) =
            Task::perform(lookup, move |r| Message::Resolved(revision, r)).abortable();
        player.request = Some(handle.abort_on_drop());
        self.publish();
        task
    }

    pub(in crate::app) fn resolved(
        &mut self,
        revision: u64,
        result: Result<PlaybackSource, String>,
    ) -> Task<Message> {
        let player = &mut self.player;
        if revision != player.revision || player.request.take().is_none() {
            return Task::none();
        }
        match result {
            Ok(source) => {
                if let Some(track) = player.queue.current() {
                    player.sources.remember(track, &source);
                }
                self.play(source)
            }
            Err(error) => self.unavailable(error),
        }
    }

    fn play(&mut self, source: PlaybackSource) -> Task<Message> {
        let streaming = !matches!(source, PlaybackSource::Local(_));
        let preview = matches!(source, PlaybackSource::Preview(..));
        if let Err(error) = self.native.play_track(
            source,
            self.player.position,
            self.config.volume,
            self.player.duration,
        ) {
            return self.error(error);
        }
        self.player.active = true;
        self.player.streaming = streaming;
        self.player.preview = preview;
        self.player.playing = true;
        Task::none()
    }
}
