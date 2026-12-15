use super::{AudioSource, Call, MusicProvider, ProviderBadge, ProviderCapabilities};
use crate::core::{PlaybackSource, Track, supports_format};
use crate::network::public_url;
use crate::storage::hex;
use reqwest::Url;
use sha2::{Digest, Sha256};

pub struct DirectProvider;

impl DirectProvider {
    pub fn track(url: &str) -> Result<Track, String> {
        let url = public_url(url)?;
        let name = url.path().rsplit('/').next().unwrap_or_default();
        let (title, format) = name.rsplit_once('.').ok_or("Укажите ссылку на аудиофайл")?;
        let format = format.to_ascii_lowercase();
        if title.trim().is_empty() || !supports_format(&format) {
            return Err("Укажите ссылку на аудиофайл в поддерживаемом формате".into());
        }
        Ok(Track {
            id: format!("direct:{}", hex(&Sha256::digest(url.as_str()))),
            provider: Self.id().into(),
            source_id: url.to_string(),
            title: title.into(),
            format,
            ..Track::default()
        })
    }
}

impl MusicProvider for DirectProvider {
    fn id(&self) -> &'static str {
        crate::config::DIRECT_LINK
    }

    fn name(&self) -> &'static str {
        "Прямые ссылки"
    }

    fn badge<'a>(&'a self, _: &'a Track) -> ProviderBadge<'a> {
        ProviderBadge {
            name: self.name(),
            label: "HTTPS",
            icon: Some('\u{f0c1}'),
            accent: Some([42, 110, 224]),
        }
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            file_links: true,
            playback: true,
            download: true,
            filtering: true,
            ..Default::default()
        }
    }

    fn track_link(&self, url: &Url) -> Result<Option<Track>, String> {
        Self::track(url.as_str()).map(Some)
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move {
            let url = track.source_id;
            if track.provider != self.id()
                || track.id.is_empty()
                || track.title.trim().is_empty()
                || !supports_format(&track.format.to_ascii_lowercase())
                || public_url(&url)?.as_str() != url
            {
                return Err("Некорректный источник аудио".into());
            }
            Ok(vec![AudioSource {
                playback: PlaybackSource::Direct(self.id(), url.clone()),
                download: Some(url),
                quality: track.quality,
                format: track.format,
            }])
        })
    }
}
