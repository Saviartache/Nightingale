use super::{AudioSource, SoundCloudProvider, UNAVAILABLE, feed, hls};
use crate::core::PlaybackSource;
use reqwest::Url;

const ACCESS: &str =
    "У автора нет этой записи в RSS. Для прослушивания нужен доступ к API SoundCloud";

impl SoundCloudProvider {
    pub(super) async fn audio(&self, media: &feed::Media, id: &str) -> Result<AudioSource, String> {
        let failed = if self.api.configured() {
            match self.aac(media).await {
                Ok(source) => return Ok(source),
                Err(error) => Some(error),
            }
        } else {
            None
        };
        match feed::resolve(&self.client, media, id).await {
            Ok(Some(url)) => Ok(mp3(url)),
            Ok(None) => Err(failed.unwrap_or_else(|| ACCESS.into())),
            Err(error) => Err(failed.unwrap_or(error)),
        }
    }

    async fn aac(&self, media: &feed::Media) -> Result<AudioSource, String> {
        let variants = self.api.streams(&self.client, media.track).await?;
        let mut failure = None;
        for (url, rate) in variants {
            match hls::source(&self.client, url, media.duration_ms).await {
                Ok(playback) => {
                    return Ok(AudioSource {
                        playback,
                        format: "m4a".into(),
                        quality: format!("{rate} кбит/с"),
                        download: None,
                    });
                }
                Err(error) => failure = Some(error),
            }
        }
        Err(failure.unwrap_or_else(|| UNAVAILABLE.into()))
    }
}

fn mp3(url: String) -> AudioSource {
    let standard = Url::parse(&url).is_ok_and(|u| u.path().ends_with(".128.mp3"));
    AudioSource {
        playback: PlaybackSource::Direct("soundcloud", url),
        format: "mp3".into(),
        quality: if standard {
            "128 кбит/с".into()
        } else {
            String::new()
        },
        download: None,
    }
}
