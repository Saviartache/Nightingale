use super::*;
use crate::core::{Chunk, SegmentError, SegmentSource, Segments};
use crate::downloads::{response, transfer};
use crate::library::tests::wav;
use crate::network::{Filters, RequestFilter};
use futures::future::BoxFuture;
use std::{fs, sync::Arc};
use tokio::sync::watch;

#[derive(Clone)]
struct Recording {
    provider: &'static str,
    url: String,
    allowed: Option<String>,
    chunks: Vec<Chunk>,
    size: u64,
    calls: Arc<AtomicUsize>,
}

impl Recording {
    fn new() -> Self {
        let audio = wav();
        Self {
            provider: "catalog",
            url: temporary_url(1),
            allowed: Some(temporary_url(1)),
            chunks: vec![
                Chunk {
                    offset: 0,
                    data: Arc::from(&audio[..64]),
                },
                Chunk {
                    offset: 48,
                    data: Arc::from(&audio[48..]),
                },
            ],
            size: audio.len() as u64,
            calls: Arc::default(),
        }
    }
}

impl SegmentSource for Recording {
    fn provider(&self) -> &'static str {
        self.provider
    }

    fn url(&self) -> &str {
        &self.url
    }

    fn size(&self) -> u64 {
        self.size
    }

    fn chunk(&self, _position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        let index = self.calls.fetch_add(1, Ordering::Relaxed);
        Box::pin(async move {
            self.chunks
                .get(index)
                .cloned()
                .ok_or_else(|| self.url.clone().into())
        })
    }
}

impl MusicProvider for Recording {
    fn id(&self) -> &'static str {
        "catalog"
    }

    fn name(&self) -> &'static str {
        "Segmented audio"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            download: true,
            temporary_urls: true,
            ..Default::default()
        }
    }

    fn downloads(&self, _: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move {
            Ok(vec![AudioSource {
                playback: PlaybackSource::Segments(Segments(Arc::new(self.clone()))),
                format: "wav".into(),
                quality: "original".into(),
                download: self.allowed.clone(),
            }])
        })
    }
}

#[tokio::test]
async fn first_download_prepares_staging_and_media_directories_on_demand() {
    let temp = tempfile::tempdir().unwrap();
    let (mut ctx, _events) = setup(Storage::at(temp.path().to_owned()).unwrap());
    ctx.providers.register(Recording::new()).unwrap();
    let mut job = Job::new(Download::temporary(track()).unwrap());
    let (_sender, stop) = watch::channel(None);
    let (saved, _) = transfer::run(&mut ctx, &mut job, stop)
        .await
        .unwrap()
        .unwrap();
    let local = ctx.storage.media_path(&saved.local_path.unwrap()).unwrap();
    assert_eq!(fs::read(local).unwrap(), wav());
    assert!(!job.part(&ctx.storage).unwrap().exists());
    assert!(!ctx.storage.root.join("artwork").exists());
}

#[tokio::test]
async fn fresh_segments_replace_unverified_prefix_and_publish_one_complete_copy() {
    let temp = tempfile::tempdir().unwrap();
    let (mut ctx, _events) = setup(Storage::at(temp.path().to_owned()).unwrap());
    let recording = Recording::new();
    ctx.providers.register(recording.clone()).unwrap();
    let mut job = Job::new(Download::temporary(track()).unwrap());
    let path = job.part(&ctx.storage).unwrap();
    ctx.storage.ensure_dir("downloads").unwrap();
    fs::write(&path, [0xff; 32]).unwrap();
    job.etag = Some("\"previous\"".into());
    let (_sender, stop) = watch::channel(None);
    let (saved, size) = transfer::run(&mut ctx, &mut job, stop)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(size, recording.size);
    assert_eq!(recording.calls.load(Ordering::Relaxed), 2);
    assert!(job.etag.is_none());
    assert!(!path.exists());
    let local = ctx
        .storage
        .resolve(saved.local_path.as_ref().unwrap())
        .unwrap();
    assert_eq!(fs::read(local).unwrap(), wav());
    assert_eq!(ctx.db.downloaded().await.unwrap(), [saved]);
    let records = ctx.db.downloads().await.unwrap();
    assert_eq!(records.len(), 1);
    assert!(!records[0].contains("https://"));
    assert!(!records[0].contains("previous"));
}

#[tokio::test]
async fn segments_require_an_explicit_matching_provider_and_url() {
    for bad in [
        Recording {
            allowed: None,
            ..Recording::new()
        },
        Recording {
            provider: "other",
            ..Recording::new()
        },
        Recording {
            url: temporary_url(2),
            ..Recording::new()
        },
    ] {
        assert!(Download::sources(&bad, track()).await.is_err());
        assert_eq!(bad.calls.load(Ordering::Relaxed), 0);
    }
}

struct Reject;

impl RequestFilter for Reject {
    fn blocked(&self, provider: &str, url: &str, _: &str, kind: &str) -> bool {
        provider == "catalog" && url == temporary_url(1) && kind == "media"
    }
}

#[tokio::test]
async fn filter_veto_precedes_segment_reads_and_file_writes() {
    let root = tempfile::tempdir().unwrap();
    let (mut ctx, _events) = setup(Storage::at(root.path().to_owned()).unwrap());
    let recording = Recording::new();
    ctx.providers.register(recording.clone()).unwrap();
    ctx.filters = Filters::default().with(Reject);
    let mut job = Job::new(Download::temporary(track()).unwrap());
    let (_sender, stop) = watch::channel(None);
    let error = transfer::run(&mut ctx, &mut job, stop).await.unwrap_err();
    assert!(error.message.contains("фильтрации"));
    assert!(!job.part(&ctx.storage).unwrap().exists());
    assert_eq!(recording.calls.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn segments_reject_invalid_sizes_gaps_and_empty_or_repeated_blocks() {
    let source = |item: Recording| response::Source::segments(Segments(Arc::new(item)));
    for size in [0, response::MAX_BYTES + 1] {
        assert!(
            source(Recording {
                size,
                ..Recording::new()
            })
            .is_err()
        );
    }
    for (offset, position, data) in [(1, 0, &[1][..]), (0, 0, &[]), (0, 1, &[1]), (0, 0, &[1, 2])] {
        let item = Recording {
            // A repeated block is invalid before EOF. At EOF no read is attempted.
            size: position + 1,
            chunks: vec![Chunk {
                offset,
                data: Arc::from(data),
            }],
            ..Recording::new()
        };
        assert!(source(item).unwrap().chunk(position).await.is_err());
    }
}

#[tokio::test]
async fn segments_stop_at_eof_without_contacting_the_provider() {
    let item = Recording::new();
    let mut source = response::Source::segments(Segments(Arc::new(item.clone()))).unwrap();
    assert!(source.chunk(item.size).await.unwrap().is_none());
    assert_eq!(item.calls.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn segment_failure_does_not_disclose_a_temporary_url() {
    let item = Recording {
        chunks: Vec::new(),
        ..Recording::new()
    };
    let mut source = response::Source::segments(Segments(Arc::new(item))).unwrap();
    let error = source.chunk(0).await.err().unwrap();
    assert!(!error.contains("https://"));
}
