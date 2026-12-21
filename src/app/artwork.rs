mod color;
mod decode;
mod jobs;
mod source;
mod trim;

#[cfg(test)]
#[path = "../../tests/app/artwork.rs"]
mod tests;

use super::*;
use decode::{Decoded, PREVIEW};
use jobs::Pending;
use source::Source;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use uikit::widgets::image::Handle;

const REQUEST_LIMIT: usize = 3;
const RETRY_AFTER: Duration = Duration::from_secs(60);

type Previews = Vec<(String, Option<Vec<u8>>)>;

#[derive(Clone)]
pub struct Event {
    ticket: u64,
    result: ResultKind,
}

#[derive(Clone)]
enum ResultKind {
    Previews(Previews),
    Image(String, Option<Box<Decoded>>),
}

#[derive(Default)]
struct Cover {
    preview: Option<Handle>,
    accent: Option<uikit::Color>,
    icon: Option<Handle>,
    failed: Option<Instant>,
}

impl Cover {
    fn set_preview(&mut self, pixels: Option<Vec<u8>>) {
        self.accent = pixels.as_deref().and_then(color::accent);
        self.preview = pixels.map(|rgba| Handle::from_rgba(PREVIEW, PREVIEW, rgba));
    }
}

#[derive(Default)]
pub(super) struct Artwork {
    cache: HashMap<String, Cover>,
    large: Option<(String, Handle)>,
    pending: HashMap<String, Pending>,
    lookup: Option<Pending>,
    serial: u64,
}

// Remote addresses may expire. Embedded files have an immutable content hash.
fn key(track: &Track) -> &str {
    local_artwork(track).unwrap_or(&track.id)
}

fn local_artwork(track: &Track) -> Option<&str> {
    track
        .artwork
        .as_deref()
        .filter(|s| s.starts_with("artwork/"))
}

impl Artwork {
    pub(super) fn clear(&mut self) {
        *self = Self {
            serial: self.serial,
            ..Self::default()
        };
    }

    pub(super) fn get(&self, track: &Track) -> Option<Handle> {
        let name = key(track);
        if let Some((id, full)) = &self.large
            && id == name
        {
            return Some(full.clone());
        }
        self.thumbnail(track)
    }

    pub(super) fn thumbnail(&self, track: &Track) -> Option<Handle> {
        let cover = self.cache.get(key(track))?;
        cover.icon.as_ref().or(cover.preview.as_ref()).cloned()
    }

    pub(super) fn accent(&self, track: &Track) -> Option<uikit::Color> {
        self.cache.get(key(track))?.accent
    }

    fn previews(&mut self, items: Previews) {
        for (name, pixels) in items {
            self.cache.entry(name).or_default().set_preview(pixels);
        }
    }

    fn loaded(&mut self, name: String, image: Option<Decoded>) {
        let Some(cover) = self.cache.get_mut(&name) else {
            return;
        };
        let Some(image) = image else {
            cover.failed = Some(Instant::now());
            return;
        };
        cover.failed = None;
        cover.icon = Some(image.icon);
        cover.set_preview(Some(image.preview));
        if let Some(full) = image.large {
            self.large = Some((name, full));
        }
    }

    fn visible<'a>(&mut self, model: &'a Model, current: Option<&str>) -> Vec<&'a Track> {
        let queue = &model.player.queue;
        let mut visible = HashMap::new();
        let hidden = model.fullscreen.open() || model.catalog.lyrics_open;
        let rows = if hidden || (!model.catalog.items.is_empty() && !model.catalog.show_tracks) {
            0..0
        } else {
            model.range()
        };
        let mut tracks = Vec::new();
        for track in queue
            .current()
            .into_iter()
            .chain(model.fullscreen.visible_tracks(queue))
            .chain(rows.map(|rank| &model.rows()[model.row_slot(rank)]))
        {
            let slot = *visible.entry(key(track)).or_insert(tracks.len());
            if slot == tracks.len() {
                tracks.push(track);
            } else if tracks[slot].artwork.is_none() && track.artwork.is_some() {
                // A fresh album row can supply the cover missing from a restored queue.
                tracks[slot] = track;
            }
        }
        self.pending.retain(|name, job| {
            visible.contains_key(name.as_str()) && job.large == (Some(name.as_str()) == current)
        });
        if self.cache.len() > 96 {
            self.cache
                .retain(|name, _| visible.contains_key(name.as_str()));
        }
        if self
            .large
            .as_ref()
            .is_some_and(|(id, _)| Some(id.as_str()) != current)
        {
            self.large = None;
        }
        tracks
    }

    fn schedule(&mut self, model: &Model) -> Task<Message> {
        let current = model.player.queue.current().map(key);
        let mut missing = Vec::new();
        let mut tasks = Vec::new();
        for track in self.visible(model, current) {
            let name = key(track);
            let large = current == Some(name);
            let offline =
                local_artwork(track).is_none() && model.providers.is_disabled(&track.provider);
            if offline {
                self.pending.remove(name);
            }
            let Some(cover) = self.cache.get(name) else {
                if self.lookup.is_none()
                    && (offline || Source::resolve(&model.providers, track, false).is_some())
                {
                    missing.push(name.to_owned());
                }
                continue;
            };
            if offline
                || self.pending.len() >= REQUEST_LIMIT
                || self.pending.contains_key(name)
                || cover.failed.is_some_and(|t| t.elapsed() < RETRY_AFTER)
                || cover.icon.is_some() && (!large || self.large.is_some())
            {
                continue;
            }
            if let Some(source) = Source::resolve(&model.providers, track, large) {
                tasks.push(self.load(model, source, name.to_owned(), large));
            }
        }
        if !missing.is_empty() {
            tasks.push(self.query(model.db.clone(), missing));
        }
        Task::batch(tasks)
    }
}

impl Model {
    pub(super) fn load_art(&mut self) -> Task<Message> {
        if !self.config.show_artwork {
            return Task::none();
        }
        let mut artwork = std::mem::take(&mut self.artwork);
        let task = artwork.schedule(self);
        self.artwork = artwork;
        task
    }

    pub(super) fn artwork_loaded(&mut self, event: Event) -> Task<Message> {
        let art = &mut self.artwork;
        let matches = |p: &Pending| p.ticket == event.ticket;
        match event.result {
            ResultKind::Previews(items) if art.lookup.as_ref().is_some_and(matches) => {
                art.lookup = None;
                art.previews(items);
            }
            ResultKind::Image(name, image) if art.pending.get(&name).is_some_and(matches) => {
                art.pending.remove(&name);
                art.loaded(name, image.map(|data| *data));
            }
            _ => return Task::none(),
        }
        self.load_art()
    }
}
