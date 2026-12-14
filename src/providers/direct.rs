use crate::core::{AudioSource, Call, MusicProvider, PlaybackSource, ProviderCapabilities, Track};
use crate::downloads::Download;

pub struct DirectProvider;

impl MusicProvider for DirectProvider {
    fn id(&self) -> &'static str {
        "direct"
    }

    fn name(&self) -> &'static str {
        "Прямые ссылки"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            playback: true,
            download: true,
            filtering: true,
            ..Default::default()
        }
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move {
            let url = track.source_id.clone();
            Download::new(track.clone(), &url)?;
            Ok(vec![AudioSource {
                playback: PlaybackSource::Direct(self.id(), url.clone()),
                download: Some(url),
                quality: track.quality,
                format: track.format,
            }])
        })
    }
}
