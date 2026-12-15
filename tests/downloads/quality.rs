use super::*;
use crate::core::PlaybackSource;
use crate::plugins::providers::{AudioSource, Call, MusicProvider, ProviderCapabilities};

struct Lazy;

impl MusicProvider for Lazy {
    fn id(&self) -> &'static str {
        "album"
    }

    fn name(&self) -> &'static str {
        "Test"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            temporary_urls: true,
            download: true,
            ..Default::default()
        }
    }

    fn bookmark(&self, track: &Track) -> Track {
        let mut local = track.clone();
        local.artwork = None;
        local
    }

    fn downloads(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        assert_eq!(track.source_id, "single", "unexpected batch lookup");
        Box::pin(async {
            Ok(["256", "128"]
                .into_iter()
                .map(|rate| {
                    let url = format!("https://cdn.example.org/audio/{rate}.m4a");
                    AudioSource {
                        playback: PlaybackSource::Direct("album", url.clone()),
                        download: Some(url),
                        format: "m4a".into(),
                        quality: rate.into(),
                    }
                })
                .collect())
        })
    }
}

#[tokio::test]
async fn temporary_batch_needs_no_network_and_stores_only_bookmarks() {
    let mut providers = ProviderRegistry::default();
    providers.register(Lazy).unwrap();
    let mut track = source("mp3", "128").track;
    track.artwork = Some("https://example.org/art.png".into());
    let selection = Selection::resolve(providers, vec![track; 512])
        .await
        .unwrap();
    assert!(selection.common.is_empty());
    let batch = selection.batch(None).unwrap();
    assert_eq!(batch.len(), 512);
    for item in batch {
        assert!(item.track.format.is_empty());
        assert!(item.track.quality.is_empty());
        assert!(item.track.artwork.is_none());
    }
}

#[tokio::test]
async fn temporary_single_preserves_selected_variant_and_discards_url() {
    let mut providers = ProviderRegistry::default();
    providers.register(Lazy).unwrap();
    let mut track = source("mp3", "320").track;
    track.source_id = "single".into();
    track.artwork = Some("https://example.org/art.png".into());
    let selection = Selection::resolve(providers, vec![track]).await.unwrap();
    assert_eq!(selection.common.len(), 2);
    let batch = selection.batch(Some(1)).unwrap();
    assert_eq!(batch[0].track.format, "m4a");
    assert_eq!(batch[0].track.quality, "128");
    assert!(batch[0].track.artwork.is_none());
    assert!(!serde_json::to_string(&batch).unwrap().contains("https://"));
}

#[cfg(feature = "hitmo")]
#[tokio::test]
async fn hitmo_album_preserves_catalog_artwork_and_queues_only_stable_ids() {
    let mut providers = ProviderRegistry::default();
    providers
        .register(crate::plugins::providers::HitmoProvider::new(
            reqwest::Client::new(),
        ))
        .unwrap();
    let tracks = [52, 18].map(|id| {
        let link = format!("https://music.hitmo.net/track/{id}");
        let mut track = providers.track_link(&link).unwrap();
        track.artwork = Some("https://s1.hitmo.net/cover.jpg".into());
        assert_eq!(providers.bookmark(&track).artwork, track.artwork);
        track
    });
    let selection = Selection::resolve(providers, tracks.into()).await.unwrap();
    let batch = selection.batch(None).unwrap();
    assert_eq!(batch[0].track.id, "hitmo:52");
    assert_eq!(batch[1].track.id, "hitmo:18");
    assert!(!serde_json::to_string(&batch).unwrap().contains("https://"));
}

fn source(format: &str, quality: &str) -> Download {
    let url = format!("https://example.org/song-{quality}.{format}");
    let track = Track {
        id: "album:1".into(),
        provider: "album".into(),
        source_id: "1".into(),
        title: "Test".into(),
        format: format.into(),
        quality: quality.into(),
        ..Track::default()
    };
    Download::new(track, &url).unwrap()
}

#[test]
fn download_offers_only_common_variants_and_preserves_bytes_format() {
    let all = vec![source("flac", "lossless"), source("mp3", "320")];
    let tracks = vec![all, vec![source("mp3", "320"), source("mp3", "128")]];
    let selection = Selection::new(tracks);
    assert_eq!(selection.common.len(), 1);
    assert!(selection.batch(Some(1)).is_err());
    let batch = selection.batch(Some(0)).unwrap();
    assert_eq!(batch[0].track.format, "mp3");
    assert_eq!(batch[1].track.quality, "320");
    assert_eq!(selection.batch(None).unwrap()[0].track.format, "flac");
}
