use super::Model;
use crate::core::{Track, engine::NORMAL_SPEED, queue::Repeat};
use crate::i18n::Language;
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use serde::Serialize;
use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;
use tokio::sync::{OnceCell, Semaphore};
use uikit::widgets::image::Handle;

#[derive(Clone, Serialize)]
pub(in crate::app) struct Snapshot {
    #[serde(flatten)]
    playback: Playback,
    position_ms: u64,
    track: Option<Arc<Metadata>>,
}

#[derive(Clone, PartialEq, Serialize)]
struct Playback {
    language: Language,
    state: &'static str,
    duration_ms: u64,
    speed: f32,
    volume: f32,
    shuffle: bool,
    repeat: &'static str,
    streaming: bool,
}

impl Playback {
    fn read(model: &Model) -> Self {
        let player = &model.player;
        let state = if player.queue.current().is_none() {
            "idle"
        } else if model.buffering() || player.starting() {
            "buffering"
        } else if !player.active {
            "stopped"
        } else if player.playing {
            "playing"
        } else {
            "paused"
        };
        Self {
            language: model.config.language,
            state,
            duration_ms: if state == "idle" { 0 } else { player.duration },
            speed: f32::from(player.speed) / f32::from(NORMAL_SPEED),
            volume: model.config.volume,
            shuffle: player.queue.shuffle,
            repeat: match player.queue.repeat_mode() {
                Repeat::Off => "off",
                Repeat::One => "one",
                Repeat::All => "all",
            },
            streaming: player.streaming,
        }
    }
}

impl Snapshot {
    pub(super) fn new(model: &Model) -> Self {
        let mut snapshot = Self {
            playback: Playback::read(model),
            position_ms: 0,
            track: None,
        };
        snapshot.update(model);
        snapshot
    }

    pub(super) fn update(&mut self, model: &Model) -> bool {
        let playback = Playback::read(model);
        let track = model.player.queue.current();
        let image = track.and_then(|t| model.artwork.get(t));
        let changed = match (&self.track, track) {
            (Some(old), Some(t)) => {
                self.playback.language != playback.language || !old.matches(t, image.as_ref())
            }
            (None, None) => false,
            _ => true,
        };
        if changed {
            let previous = self.track.as_ref().and_then(|t| t.cover.as_ref());
            let cover = image.map(|handle| match previous {
                Some(cover) if cover.handle.id() == handle.id() => cover.clone(),
                _ => Arc::new(Cover::new(handle)),
            });
            self.track = track.map(|t| Arc::new(Metadata::new(model, t, cover)));
        }
        let position = track.map_or(0, |_| model.player.position);
        if !changed && playback == self.playback && self.position_ms == position {
            return false;
        }
        self.playback = playback;
        self.position_ms = position;
        true
    }

    pub(super) fn cover(&self, path: &str) -> Option<Arc<Cover>> {
        let cover = self.track.as_ref()?.cover.as_ref()?;
        (cover.url == path).then(|| cover.clone())
    }
}

// Keep playback sources, provider URLs and filesystem paths outside the wire format.
#[derive(Serialize)]
struct Metadata {
    title: String,
    artist: String,
    album: String,
    provider_id: String,
    provider: String,
    format: String,
    quality: String,
    #[serde(skip)]
    original_quality: String,
    bitrate_kbps: Option<u32>,
    sample_rate_hz: Option<u32>,
    favorite: bool,
    accent: Option<String>,
    cover: Option<Arc<Cover>>,
}

impl Metadata {
    fn new(model: &Model, track: &Track, cover: Option<Arc<Cover>>) -> Self {
        let lang = model.config.language;
        let name = model.providers.badge(track).name;
        Self {
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            provider_id: track.provider.clone(),
            provider: lang.provider(name).to_owned(),
            format: track.format.clone(),
            quality: lang.quality(&track.quality).to_string(),
            original_quality: track.quality.clone(),
            bitrate_kbps: track.bitrate_kbps(),
            sample_rate_hz: track.sample_rate_hz(),
            favorite: track.favorite,
            accent: model.artwork.accent(track).map(|color| {
                let [r, g, b, _] = color.into_rgba8();
                format!("#{r:02x}{g:02x}{b:02x}")
            }),
            cover,
        }
    }

    fn matches(&self, track: &Track, image: Option<&Handle>) -> bool {
        self.title == track.title
            && self.artist == track.artist
            && self.album == track.album
            && self.provider_id == track.provider
            && self.format == track.format
            && self.original_quality == track.quality
            && self.favorite == track.favorite
            && self.cover.as_ref().map(|c| c.handle.id()) == image.map(Handle::id)
    }
}

#[derive(Serialize)]
#[serde(transparent)]
pub(super) struct Cover {
    url: String,
    #[serde(skip)]
    handle: Handle,
    #[serde(skip)]
    encoded: OnceCell<Option<Vec<u8>>>,
}

impl Cover {
    fn new(handle: Handle) -> Self {
        let id = RandomState::new().hash_one(handle.id());
        Self {
            url: format!("/cover/{id:016x}"),
            handle,
            encoded: OnceCell::new(),
        }
    }

    pub(super) async fn png(&self) -> Option<&[u8]> {
        self.encoded
            .get_or_init(|| encode(self.handle.clone()))
            .await
            .as_deref()
    }
}

async fn encode(handle: Handle) -> Option<Vec<u8>> {
    static ENCODER: Semaphore = Semaphore::const_new(1);
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = handle
    else {
        return None;
    };
    let slot = ENCODER.acquire().await.ok()?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(&pixels, width, height, ExtendedColorType::Rgba8)
            .ok()?;
        Some(png)
    })
    .await
    .ok()?
}
