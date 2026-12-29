use std::sync::atomic::{AtomicUsize, Ordering};

use crate::core::{PlaybackSource, Track};
use crate::downloads::{Download, DownloadEvent, DownloadManager, Job, Status};
use crate::plugins::providers::{AudioSource, Call, MusicProvider, ProviderCapabilities};
use crate::storage::Storage;

use super::recovery::setup;

#[path = "segments.rs"]
mod segments;

#[derive(Default)]
pub(super) struct Expiring(AtomicUsize);

fn temporary_url(revision: usize) -> String {
    if cfg!(feature = "youtube") {
        format!("https://rr1.googlevideo.com/videoplayback?x={revision}")
    } else {
        format!("https://cdn.example.org/videoplayback/{revision}")
    }
}

pub(super) fn track() -> Track {
    Track {
        id: "catalog:1".into(),
        source_id: "1".into(),
        provider: "catalog".into(),
        title: "Test".into(),
        ..Default::default()
    }
}

fn variant(url: &str, quality: &str, allowed: bool) -> AudioSource {
    AudioSource {
        playback: PlaybackSource::Direct("catalog", url.to_owned()),
        download: allowed.then(|| url.to_owned()),
        format: "m4a".into(),
        quality: quality.to_owned(),
    }
}

impl MusicProvider for Expiring {
    fn id(&self) -> &'static str {
        "catalog"
    }

    fn name(&self) -> &'static str {
        "Test"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            download: true,
            temporary_urls: true,
            ..Default::default()
        }
    }

    fn downloads(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        let n = self.0.fetch_add(1, Ordering::Relaxed);
        Box::pin(async move {
            let url = temporary_url(n);
            match track.source_id.as_str() {
                "pending" => return std::future::pending().await,
                "expired" => return Err(format!("Источник недоступен {url}")),
                "offline" => return Err("Провайдер недоступен".into()),
                _ => {}
            }
            let mut list = vec![
                variant(&url, "play-only", false),
                variant("https://127.0.0.1/song.m4a", "local", true),
                variant("file:///song.m4a", "file", true),
                variant("https://cdn.example.org/file?x=1", "unknown", true),
            ];
            if n > 0 {
                list.push(variant(&url, "128", true));
            }
            if n < 2 {
                list.push(variant(&url, "256", true));
            }
            Ok(list)
        })
    }
}

#[tokio::test]
async fn disabling_provider_pauses_active_and_waiting_jobs_and_keeps_resume_available() {
    use futures::StreamExt;
    use std::time::Duration;

    let temp = tempfile::tempdir().unwrap();
    let (mut ctx, _events) = setup(Storage::at(temp.path().to_owned()).unwrap());
    ctx.providers
        .register(Expiring(AtomicUsize::new(0)))
        .unwrap();
    let (manager, stream) = DownloadManager::new(
        ctx.storage,
        ctx.db.clone(),
        ctx.client,
        ctx.filters,
        1,
        ctx.providers.clone(),
    );
    let batch = ["catalog:1", "catalog:2"].map(|id| {
        Download::temporary(Track {
            id: id.into(),
            source_id: "pending".into(),
            ..track()
        })
        .unwrap()
    });
    manager.enqueue(batch.into()).unwrap();
    let mut events = std::pin::pin!(stream);
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut paused = std::collections::BTreeSet::new();
        while paused.len() < 2 {
            let Some(DownloadEvent::Progress(progress)) = events.next().await else {
                panic!("expected download progress")
            };
            match progress.status {
                Status::Queued => {}
                Status::Running => {
                    ctx.providers.apply_disabled(&["catalog".into()].into());
                    manager.pause_provider("catalog").unwrap();
                }
                Status::Paused => assert!(paused.insert(progress.id)),
                status => panic!("unexpected status {status:?}"),
            }
        }
        ctx.providers.apply_disabled(&Default::default());
        manager.resume("catalog:1".into()).unwrap();
        for expected in [Status::Queued, Status::Running] {
            let Some(DownloadEvent::Progress(progress)) = events.next().await else {
                panic!("expected resumed download")
            };
            assert_eq!(progress.status, expected);
        }
        manager.shutdown().unwrap();
        assert!(matches!(events.next().await, Some(DownloadEvent::Stopped)));
    })
    .await
    .unwrap();
    assert_eq!(ctx.db.downloads().await.unwrap().len(), 2);
}

#[tokio::test]
async fn provider_errors_keep_the_reason_without_exposing_urls() {
    let provider = Expiring(AtomicUsize::new(0));
    let mut request = track();
    request.source_id = "offline".into();
    let result = Download::sources(&provider, request.clone()).await;
    assert_eq!(result.unwrap_err(), "Провайдер недоступен");
    request.source_id = "expired".into();
    let error = Download::sources(&provider, request).await.unwrap_err();
    assert!(!error.contains("googlevideo"));
    assert!(!error.contains("videoplayback"));
    assert!(!error.contains("?x="));
}

#[tokio::test]
async fn resume_rechecks_permissions_keeps_quality_and_never_stores_the_temporary_url() {
    let temp = tempfile::tempdir().unwrap();
    let (mut ctx, _events) = setup(Storage::at(temp.path().to_owned()).unwrap());
    ctx.providers
        .register(Expiring(AtomicUsize::new(0)))
        .unwrap();
    let mut job = Job::new(Download::temporary(track()).unwrap());
    let source = job.resolve(&ctx).await.unwrap();
    assert_eq!(source, (temporary_url(0), None));
    assert!(Download::new(track(), "https://rr1.googlevideo.com/videoplayback?x=0").is_err());
    let records = ctx.db.downloads().await.unwrap();
    assert_eq!(records.len(), 1);
    assert!(!records[0].contains("https://"));
    assert!(!records[0].contains("videoplayback"));
    let mut restored: Job = serde_json::from_str(&records[0]).unwrap();
    assert_eq!(restored.spec.track.quality, "256");
    assert_eq!(restored.spec.track.format, "m4a");
    assert_eq!(
        restored.resolve(&ctx).await.unwrap(),
        (temporary_url(1), None)
    );
    assert!(restored.resolve(&ctx).await.is_err());
    assert_eq!(restored.spec.track.quality, "256");
}

#[test]
fn temporary_jobs_reject_remote_identifiers_and_covers() {
    let mut remote = track();
    remote.source_id = "https://example.org/song?x=1".into();
    assert!(Download::temporary(remote).is_err());
    let mut remote = track();
    remote.artwork = Some("https://example.org/cover.png?x=1".into());
    assert!(Download::temporary(remote).is_err());
}
