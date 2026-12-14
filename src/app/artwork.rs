use super::*;
use iced::futures::{StreamExt, stream};
use iced::widget::image::Handle;
use image::{ImageReader, Limits};
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};

const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Artwork {
    cache: HashMap<String, Option<Handle>>,
    pending: HashSet<String>,
}

impl Artwork {
    pub(super) fn idle(&self) -> bool {
        self.pending.is_empty()
    }

    pub(super) fn get(&self, track: &Track) -> Option<Handle> {
        self.cache.get(track.artwork.as_ref()?)?.clone()
    }

    pub(super) fn insert(&mut self, path: String, image: Option<Handle>) {
        self.pending.remove(&path);
        self.cache.insert(path, image);
    }
}

impl Model {
    pub(super) fn load_art(&mut self) -> Task<Message> {
        let visible: HashSet<_> = self.rows()[self.range()]
            .iter()
            .chain(self.player.queue.current())
            .filter_map(|t| t.artwork.clone())
            .collect();
        let art = &mut self.artwork;
        if art.cache.len() > 96 {
            art.cache.retain(|name, _| visible.contains(name));
        }
        let jobs: Vec<_> = visible
            .into_iter()
            .filter(|name| !art.cache.contains_key(name) && !art.pending.contains(name))
            .take(32usize.saturating_sub(art.pending.len()))
            .collect();
        if jobs.is_empty() {
            return Task::none();
        }
        art.pending.extend(jobs.iter().cloned());
        let storage = self.storage.clone();
        let client = self.client.clone();
        let jobs = stream::iter(jobs)
            .map(move |name| read(storage.clone(), client.clone(), name))
            .buffer_unordered(3);
        Task::run(jobs, |(name, handle)| Message::Art(name, handle))
    }
}

async fn read(storage: Storage, client: reqwest::Client, name: String) -> (String, Option<Handle>) {
    let remote = if name.starts_with("https://i.ytimg.com/") {
        match fetch(client, &name).await {
            Some(data) => Some(data),
            None => return (name, None),
        }
    } else {
        None
    };
    let path = name.clone();
    let decoded = tokio::task::spawn_blocking(move || {
        let data = match remote {
            Some(data) => data,
            None if path.starts_with("artwork/") => {
                let file = std::fs::File::open(storage.resolve(&path).ok()?).ok()?;
                let mut data = Vec::new();
                file.take(MAX_BYTES as u64 + 1)
                    .read_to_end(&mut data)
                    .ok()?;
                data
            }
            None => return None,
        };
        thumbnail(data)
    })
    .await
    .ok()
    .flatten();
    (name, decoded)
}

fn thumbnail(data: Vec<u8>) -> Option<Handle> {
    if data.len() > MAX_BYTES {
        return None;
    }
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let rgba = reader.decode().ok()?.thumbnail(160, 160).into_rgba8();
    Some(Handle::from_rgba(
        rgba.width(),
        rgba.height(),
        rgba.into_raw(),
    ))
}

async fn fetch(client: reqwest::Client, name: &str) -> Option<Vec<u8>> {
    let mut response = client
        .get(name)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}
