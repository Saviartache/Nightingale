use super::{AudioSource, SoundCloudProvider, UNAVAILABLE, api, feed, hls};
use crate::core::PlaybackSource;
use reqwest::Url;

impl SoundCloudProvider {
    pub(super) async fn audio(&self, media: &feed::Media, id: &str) -> Result<AudioSource, String> {
        let mut failed = None;
        let mut public = media.variants.iter().peekable();
        let mut configured = self.api.configured();
        let mut alternate = Vec::new().into_iter().peekable();
        loop {
            let rate = public.peek().map_or(0, |v| v.rate);
            // Avoid an account request when the public page offers equal or better audio.
            if configured && rate < api::BEST_RATE {
                configured = false;
                match self.api.streams(&self.client, media.track).await {
                    Ok(streams) => alternate = streams.into_iter().peekable(),
                    Err(error) => failed = Some(error),
                }
            }
            let (playlist, rate) = if let Some((url, rate)) = alternate.next_if(|v| v.1 > rate) {
                (Ok(url), rate)
            } else if let Some(variant) = public.next() {
                (variant.playlist(&self.client).await, variant.rate)
            } else {
                break;
            };
            let result = match playlist {
                Ok(url) => self.hls(url, rate, media.duration_ms).await,
                Err(error) => Err(error),
            };
            match result {
                Ok(source) => return Ok(source),
                Err(error) => failed = Some(error),
            }
        }
        match feed::resolve(&self.client, media, id).await {
            Ok(Some(url)) => Ok(mp3(url)),
            Ok(None) | Err(_) => Err(failed.unwrap_or_else(|| UNAVAILABLE.into())),
        }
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
