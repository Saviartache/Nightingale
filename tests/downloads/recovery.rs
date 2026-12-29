use std::fs;
use std::time::Duration;

use futures::{StreamExt, channel::mpsc};
use reqwest::Client;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::time::timeout;

use crate::database::Database;
use crate::downloads::{
    Context, Download, DownloadEvent, DownloadManager, Job, Status, files, transfer,
};
use crate::library::tests::wav;
use crate::network::{Filters, RequestFilter};
use crate::storage::{Storage, hex};

const LIMIT: Duration = Duration::from_secs(5);

struct RejectMedia;

impl RequestFilter for RejectMedia {
    fn blocked(&self, provider: &str, url: &str, _source: &str, kind: &str) -> bool {
        provider == "direct" && url == "https://example.org/song.wav" && kind == "media"
    }
}

pub(super) fn setup(storage: Storage) -> (Context, mpsc::Receiver<DownloadEvent>) {
    let client = Client::builder().no_proxy().timeout(LIMIT).build().unwrap();
    let (events, receiver) = mpsc::channel(16);
    let db = Database::open(&storage).unwrap();
    let context = Context {
        storage,
        db,
        client,
        filters: Filters::default(),
        providers: Default::default(),
        events,
    };
    (context, receiver)
}

#[tokio::test]
async fn plugin_veto_stops_the_download_before_the_transfer() {
    let temp = tempfile::tempdir().unwrap();
    let (mut ctx, _events) = setup(Storage::at(temp.path().to_owned()).unwrap());
    ctx.filters = Filters::default().with(RejectMedia);
    let mut job = Job::new(Download::direct("https://example.org/song.wav").unwrap());
    let (_sender, stop) = watch::channel(None);
    let error = transfer::run(&mut ctx, &mut job, stop).await.unwrap_err();
    assert_eq!(error.message, "Источник заблокирован правилами фильтрации");
    assert!(!job.part(&ctx.storage).unwrap().exists());
    assert!(!ctx.storage.root.join("downloads").exists());
}

async fn serve(listener: TcpListener, data: &[u8]) {
    let (mut socket, _) = listener.accept().await.unwrap();
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        request.push(socket.read_u8().await.unwrap());
        assert!(request.len() < 4096);
    }
    let headers = String::from_utf8(request).unwrap().to_lowercase();
    assert!(headers.contains("range: bytes=32-\r\n"));
    assert!(headers.contains("if-range: \"test\"\r\n"));
    let response = format!(
        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 32-{}/{}\r\n\
         Content-Length: {}\r\nETag: \"test\"\r\nConnection: close\r\n\r\n",
        data.len() - 1,
        data.len(),
        data.len() - 32
    );
    socket.write_all(response.as_bytes()).await.unwrap();
    socket.write_all(&data[32..]).await.unwrap();
}

#[tokio::test]
async fn resumes_with_if_range_and_registers_exactly_one_local_copy() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().to_owned()).unwrap();
    let (mut ctx, _events) = setup(storage);
    let audio = wav();
    let expected = hex(&Sha256::digest(&audio));
    let spec = Download::direct("https://example.org/song.wav")
        .unwrap()
        .with_sha256(&expected)
        .unwrap();
    let mut job = Job::new(spec);
    let part = job.part(&ctx.storage).unwrap();
    ctx.storage.ensure_dir("downloads").unwrap();
    fs::write(&part, &audio[..32]).unwrap();
    job.etag = Some("\"test\"".into());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    job.spec.url = Some(format!(
        "http://{}/song.wav",
        listener.local_addr().unwrap()
    ));
    let (_sender, stop) = watch::channel(None);
    let (_, outcome) = timeout(LIMIT, async {
        tokio::join!(
            serve(listener, &audio),
            transfer::run(&mut ctx, &mut job, stop)
        )
    })
    .await
    .unwrap();
    let (track, size) = outcome.unwrap().unwrap();
    assert_eq!(size, audio.len() as u64);
    assert!(!part.exists());
    let path = ctx
        .storage
        .resolve(track.local_path.as_ref().unwrap())
        .unwrap();
    assert_eq!(fs::read(path).unwrap(), audio);
    assert_eq!(ctx.db.downloaded().await.unwrap(), [track]);
    let (_sender, stop) = watch::channel(None);
    assert!(
        transfer::run(&mut ctx, &mut job, stop)
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        fs::read_dir(ctx.storage.root.join("music"))
            .unwrap()
            .count(),
        1
    );
}

#[tokio::test]
async fn disabled_provider_pauses_recovered_direct_downloads_before_network_access() {
    let temp = tempfile::tempdir().unwrap();
    let (mut ctx, _events) = setup(Storage::at(temp.path().to_owned()).unwrap());
    ctx.providers
        .register(crate::plugins::providers::DirectProvider)
        .unwrap();
    ctx.providers.apply_disabled(&["direct".into()].into());
    let job = Job::new(Download::direct("https://example.org/song.wav").unwrap());
    ctx.save([&job]).await.unwrap();
    let (manager, stream) = DownloadManager::new(
        ctx.storage,
        ctx.db.clone(),
        ctx.client,
        ctx.filters,
        1,
        ctx.providers,
    );
    let mut events = std::pin::pin!(stream);
    timeout(LIMIT, async {
        let Some(DownloadEvent::Progress(progress)) = events.next().await else {
            panic!("expected persisted download")
        };
        assert_eq!(progress.status, Status::Paused);
        assert_eq!(progress.provider, "direct");
        manager.resume(progress.id).unwrap();
        assert!(matches!(events.next().await, Some(DownloadEvent::Error(_))));
        manager.shutdown().unwrap();
        assert!(matches!(events.next().await, Some(DownloadEvent::Stopped)));
    })
    .await
    .unwrap();
    let saved = ctx.db.downloads().await.unwrap();
    assert!(serde_json::from_str::<Job>(&saved[0]).unwrap().paused);
}

#[tokio::test]
async fn recovered_paused_job_can_be_cancelled_without_network() {
    let temp = tempfile::tempdir().unwrap();
    let (ctx, _events) = setup(Storage::at(temp.path().to_owned()).unwrap());
    let mut job = Job::new(Download::direct("https://example.org/song.wav").unwrap());
    let part = job.part(&ctx.storage).unwrap();
    ctx.storage.ensure_dir("downloads").unwrap();
    fs::write(&part, &wav()[..32]).unwrap();
    job.paused = true;
    ctx.save([&job]).await.unwrap();
    let (manager, stream) = DownloadManager::new(
        ctx.storage,
        ctx.db.clone(),
        ctx.client,
        ctx.filters,
        1,
        Default::default(),
    );
    assert!(manager.set_limit(0).is_err());
    assert!(manager.set_limit(9).is_err());
    manager.set_limit(2).unwrap();
    let mut events = std::pin::pin!(stream);
    timeout(LIMIT, async {
        let Some(DownloadEvent::Progress(progress)) = events.next().await else {
            panic!("expected persisted download")
        };
        assert_eq!(progress.status, Status::Paused);
        assert_eq!(progress.downloaded, 32);
        manager.cancel(progress.id).unwrap();
        assert!(matches!(
            events.next().await,
            Some(DownloadEvent::Removed(_))
        ));
        manager.shutdown().unwrap();
        assert!(matches!(events.next().await, Some(DownloadEvent::Stopped)));
        assert!(events.next().await.is_none());
    })
    .await
    .unwrap();
    assert!(!part.exists());
    assert!(ctx.db.downloads().await.unwrap().is_empty());
}

#[tokio::test]
async fn bad_checksum_does_not_publish_a_valid_audio_container() {
    let temp = tempfile::tempdir().unwrap();
    let (ctx, _events) = setup(Storage::at(temp.path().to_owned()).unwrap());
    let spec = Download::direct("https://example.org/song.wav")
        .unwrap()
        .with_sha256(&"0".repeat(64))
        .unwrap();
    let mut job = Job::new(spec);
    let part = job.part(&ctx.storage).unwrap();
    ctx.storage.ensure_dir("downloads").unwrap();
    fs::write(&part, wav()).unwrap();
    assert!(files::publish(&ctx, &mut job).await.is_err());
    assert!(part.is_file());
    assert!(ctx.db.downloaded().await.unwrap().is_empty());
    assert!(!ctx.storage.root.join("music").exists());
}

#[tokio::test]
async fn crash_after_atomic_rename_finishes_registration_without_network() {
    let temp = tempfile::tempdir().unwrap();
    let (ctx, _events) = setup(Storage::at(temp.path().to_owned()).unwrap());
    let audio = wav();
    let digest = hex(&Sha256::digest(&audio));
    let mut job = Job::new(Download::direct("https://example.org/song.wav").unwrap());
    let relative = format!("music/{digest}.wav");
    ctx.storage.ensure_dir("music").unwrap();
    fs::write(ctx.storage.resolve(&relative).unwrap(), &audio).unwrap();
    job.ready = Some(digest);
    ctx.save([&job]).await.unwrap();
    let (manager, stream) = DownloadManager::new(
        ctx.storage,
        ctx.db.clone(),
        ctx.client,
        ctx.filters,
        1,
        Default::default(),
    );
    let mut events = std::pin::pin!(stream);
    timeout(LIMIT, async {
        loop {
            match events.next().await {
                Some(DownloadEvent::Progress(progress)) => {
                    assert!(!matches!(progress.status, Status::Failed(_)));
                }
                Some(DownloadEvent::Completed(track)) => {
                    assert_eq!(track.local_path.as_ref(), Some(&relative));
                    manager.shutdown().unwrap();
                }
                Some(DownloadEvent::Stopped) => break,
                event => panic!("unexpected event {event:?}"),
            }
        }
    })
    .await
    .unwrap();
    assert!(ctx.db.downloads().await.unwrap().is_empty());
    assert_eq!(ctx.db.downloaded().await.unwrap().len(), 1);
}
