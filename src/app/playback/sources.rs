use super::*;
use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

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
    pub fn get(&mut self, track: &Track) -> Option<PlaybackSource> {
        let now = Instant::now();
        self.0.retain(|entry| entry.expires > now);
        let index = self.0.iter().position(|entry| entry.key.matches(track))?;
        let entry = self.0.remove(index)?;
        let source = entry.source.clone();
        self.0.push_front(entry);
        Some(source)
    }

    pub fn forget(&mut self, track: &Track) {
        self.0.retain(|entry| !entry.key.matches(track));
    }

    pub fn remember(&mut self, track: &Track, source: &PlaybackSource) -> bool {
        self.forget(track);
        if let PlaybackSource::Direct(provider, url) = source
            && *provider == track.provider
            && url.len() <= 8192
        {
            self.0.truncate(CAPACITY - 1);
            self.0.push_front(Entry {
                key: Key::new(track),
                source: source.clone(),
                expires: Instant::now() + MAX_AGE,
            });
            return true;
        }
        false
    }
}

impl Model {
    pub(super) fn open(&mut self, track: Track, online: bool) -> Task<Message> {
        let player = &mut self.player;
        let planned = !online && track.local_path.is_none() && player.ahead.matches(&track);
        let pending = planned.then(|| player.ahead.lookup(&track)).flatten();
        player.ahead.cancel();
        if !planned {
            self.native.cancel_staged();
        }
        player.retry_cached = false;
        if !online {
            if let Some(path) = track.local_path {
                return self.play(PlaybackSource::Local(path));
            }
            if let Some(source) = player.sources.get(&track)
                && self.providers.can_stream(&track)
            {
                player.retry_cached = true;
                return self.play(source);
            }
        }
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
            Err(error) => {
                #[cfg(feature = "youtube")]
                if let Some(track) = self.player.queue.current().filter(|t| self.can_embed(t)) {
                    return self.play_web(&track.clone(), None);
                }
                self.error(error)
            }
        }
    }

    fn play(&mut self, source: PlaybackSource) -> Task<Message> {
        let streaming = matches!(source, PlaybackSource::Direct(..));
        if let Err(error) = self
            .native
            .play(source, self.player.position, self.config.volume)
        {
            return self.error(error);
        }
        self.player.active = true;
        self.player.streaming = streaming;
        self.player.playing = true;
        Task::none()
    }
}
