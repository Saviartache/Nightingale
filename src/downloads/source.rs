use crate::core::{PlaybackSource, Segments, Track, supports_format};
use crate::network::{public_url, stream_url};
use crate::plugins::providers::{AudioSource, MusicProvider};

use super::{Context, Download, Failure, Job};

const FORBIDDEN: &str = "Провайдер не разрешает скачивание";
const NO_AUDIO: &str = "Нет разрешённого аудиофайла в поддерживаемом формате";

impl Download {
    pub(crate) async fn sources(
        provider: &dyn MusicProvider,
        track: Track,
    ) -> Result<Vec<AudioSource>, String> {
        let caps = provider.capabilities();
        if !caps.download || provider.id() != track.provider {
            return Err(FORBIDDEN.into());
        }
        let mut sources = provider.downloads(track).await.map_err(|error| {
            if caps.temporary_urls
                && (error.len() > 512
                    || error.contains(['/', '\\', '?', '%', '='])
                    || error.chars().any(char::is_control))
            {
                "Не удалось получить доступные варианты загрузки".to_owned()
            } else {
                error
            }
        })?;
        sources.retain_mut(|source| {
            if matches!(source.playback, PlaybackSource::Preview(..)) {
                return false;
            }
            let Some(url) = source.download.as_deref() else {
                return false;
            };
            if let PlaybackSource::Segments(segments) = &source.playback
                && (segments.0.provider() != provider.id() || segments.0.url() != url)
            {
                return false;
            }
            source.format.make_ascii_lowercase();
            if !supports_format(&source.format) || source.quality.contains("://") {
                return false;
            }
            if caps.temporary_urls {
                stream_url(url).is_ok()
            } else {
                public_url(url).is_ok()
            }
        });
        if sources.is_empty() {
            return Err(NO_AUDIO.into());
        }
        Ok(sources)
    }
}

impl Job {
    pub(super) async fn resolve(
        &mut self,
        ctx: &Context,
    ) -> Result<(String, Option<Segments>), Failure> {
        if ctx.providers.is_disabled(&self.spec.track.provider) {
            return Err("Провайдер отключён в настройках".into());
        }
        if let Some(url) = &self.spec.url {
            return Ok((url.clone(), None));
        }
        let track = &self.spec.track;
        let provider = ctx.providers.get(&track.provider)?;
        if !provider.capabilities().temporary_urls {
            return Err("Провайдер не выдаёт временные ссылки".into());
        }
        let sources =
            Download::sources(provider, track.clone())
                .await
                .map_err(|error| match error.as_str() {
                    FORBIDDEN | NO_AUDIO => Failure::from(error),
                    _ => Failure::transient(error),
                })?;
        let auto = track.format.is_empty();
        let selected = sources
            .into_iter()
            .find(|s| auto || (track.format == s.format && track.quality == s.quality))
            .ok_or("Выбранный формат или качество больше недоступны")?;
        if auto {
            self.spec.track.format = selected.format;
            self.spec.track.quality = selected.quality;
            self.spec.validate()?;
            ctx.save([&*self]).await?;
        }
        let url = selected.download.ok_or("Загрузка недоступна")?;
        let segments = match selected.playback {
            PlaybackSource::Segments(source) => Some(source),
            _ => None,
        };
        Ok((url, segments))
    }
}
