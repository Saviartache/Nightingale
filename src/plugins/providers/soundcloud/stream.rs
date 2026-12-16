use super::{AudioSource, SoundCloudProvider, UNAVAILABLE, feed, hls};
use crate::core::PlaybackSource;
use reqwest::Url;

impl SoundCloudProvider {
    pub(super) async fn audio(&self, media: &feed::Media, id: &str) -> Result<AudioSource, String> {
        let mut failed = if self.api.configured() {
            match self.aac(media).await {
                Ok(source) => return Ok(source),
                Err(error) => Some(error),
            }
        } else {
            None
        };
        for variant in &media.variants {
            let result = async {
                let url = variant.playlist(&self.client).await?;
                self.hls(url, variant.rate, media.duration_ms).await
            };
            match result.await {
                Ok(source) => return Ok(source),
                Err(error) => failed = Some(error),
            }
        }
        match feed::resolve(&self.client, media, id).await {
            Ok(Some(url)) => Ok(mp3(url)),
            Ok(None) | Err(_) => Err(failed.unwrap_or_else(|| UNAVAILABLE.into())),
        }
    }

    async fn aac(&self, media: &feed::Media) -> Result<AudioSource, String> {
        let variants = self.api.streams(&self.client, media.track).await?;
        let mut failure = None;
        for (url, rate) in variants {
            match self.hls(url, rate, media.duration_ms).await {
                Ok(source) => return Ok(source),
                Err(error) => failure = Some(error),
            }
        }
        Err(failure.unwrap_or_else(|| UNAVAILABLE.into()))
    }

    async fn hls(&self, url: Url, rate: u16, duration: u64) -> Result<AudioSource, String> {
        Ok(AudioSource {
            playback: hls::source(&self.client, url, duration).await?,
            format: "m4a".into(),
            quality: format!("{rate} кбит/с"),
            download: None,
        })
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
