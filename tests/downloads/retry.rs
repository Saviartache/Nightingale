use std::pin::Pin;
use std::time::Duration;

use futures::{Stream, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;

use super::recovery::setup;
use super::temporary::{Expiring, track};
use crate::core::Track;
use crate::downloads::{
    Bulk, CAPACITY, Context, Download, DownloadEvent, DownloadManager, Failure, Job, Progress,
    RETRIES, Status, files, response, transfer,
};
use crate::storage::Storage;

const OFFLINE: &str = "Провайдер недоступен";

fn job(id: &str, source: &str) -> Download {
    Download::temporary(Track {
        id: id.into(),
        source_id: source.into(),
        ..track()
    })
    .unwrap()
}

fn context(temp: &tempfile::TempDir) -> Context {
    let (mut ctx, _) = setup(Storage::at(temp.path().to_owned()).unwrap());
    ctx.providers.register(Expiring::default()).unwrap();
    ctx
}

type Events = Pin<Box<dyn Stream<Item = DownloadEvent> + Send>>;

fn start(ctx: &Context) -> (DownloadManager, Events) {
    let (manager, stream) = DownloadManager::new(
        ctx.storage.clone(),
        ctx.db.clone(),
        ctx.client.clone(),
        ctx.filters.clone(),
        1,
        ctx.providers.clone(),
    );
    (manager, Box::pin(stream))
}

async fn progress(events: &mut Events) -> Progress {
    match events.next().await {
        Some(DownloadEvent::Progress(progress)) => progress,
        event => panic!("expected progress, received {event:?}"),
    }
}

async fn stop(manager: &DownloadManager, events: &mut Events) {
    manager.shutdown().unwrap();
    while !matches!(events.next().await, Some(DownloadEvent::Stopped)) {}
}

#[tokio::test(start_paused = true)]
async fn temporary_failures_retry_a_bounded_number_of_times_and_survive_a_restart() {
    let temp = tempfile::tempdir().unwrap();
    let ctx = context(&temp);
    let (manager, mut events) = start(&ctx);
    manager.enqueue(vec![job("catalog:1", "offline")]).unwrap();
    assert_eq!(progress(&mut events).await.status, Status::Queued);
    for attempt in 1..=RETRIES {
        assert_eq!(progress(&mut events).await.status, Status::Running);
        let status = progress(&mut events).await.status;
        assert_eq!(status, Status::Retrying(attempt, OFFLINE.into()));
    }
    assert_eq!(progress(&mut events).await.status, Status::Running);
    let failed = Status::Failed(OFFLINE.into());
    assert_eq!(progress(&mut events).await.status, failed);
    stop(&manager, &mut events).await;

    let (manager, mut events) = start(&ctx);
    assert_eq!(progress(&mut events).await.status, failed);
    manager.all(Bulk::Resume).unwrap();
    manager.all(Bulk::Retry).unwrap();
    assert_eq!(progress(&mut events).await.status, Status::Queued);
    assert_eq!(progress(&mut events).await.status, Status::Running);
    let status = progress(&mut events).await.status;
    assert_eq!(status, Status::Retrying(1, OFFLINE.into()));
    stop(&manager, &mut events).await;

    let (manager, mut events) = start(&ctx);
    assert_eq!(progress(&mut events).await.status, Status::Queued);
    stop(&manager, &mut events).await;
}

#[tokio::test]
async fn permanent_failures_wait_for_the_user_and_adding_the_track_again_restarts_it() {
    let temp = tempfile::tempdir().unwrap();
    let ctx = context(&temp);
    let (manager, mut events) = start(&ctx);
    let mut spec = job("catalog:1", "1");
    spec.track.format = "m4a".into();
    spec.track.quality = "999".into();
    manager.enqueue(vec![spec.clone()]).unwrap();
    for _ in 0..2 {
        assert_eq!(progress(&mut events).await.status, Status::Queued);
        assert_eq!(progress(&mut events).await.status, Status::Running);
        let status = progress(&mut events).await.status;
        assert!(matches!(status, Status::Failed(_)), "{status:?}");
        manager.enqueue(vec![spec.clone(), spec.clone()]).unwrap();
    }
    stop(&manager, &mut events).await;
    assert_eq!(ctx.db.downloads().await.unwrap().len(), 1);
}

#[tokio::test]
async fn bulk_actions_reach_running_and_waiting_downloads() {
    let temp = tempfile::tempdir().unwrap();
    let ctx = context(&temp);
    let (manager, mut events) = start(&ctx);
    let ids = ["catalog:1", "catalog:2", "catalog:3"];
    manager
        .enqueue(ids.map(|id| job(id, "pending")).into())
        .unwrap();
    for _ in ids {
        assert_eq!(progress(&mut events).await.status, Status::Queued);
    }
    for (action, expected) in [
        (Bulk::Pause, Status::Paused),
        (Bulk::Resume, Status::Queued),
    ] {
        if action == Bulk::Pause {
            assert_eq!(progress(&mut events).await.status, Status::Running);
        }
        manager.all(action).unwrap();
        for _ in ids {
            assert_eq!(progress(&mut events).await.status, expected);
        }
    }
    assert_eq!(progress(&mut events).await.status, Status::Running);
    manager.all(Bulk::Cancel).unwrap();
    let mut removed = Vec::new();
    while removed.len() < ids.len() {
        let Some(DownloadEvent::Removed(id)) = events.next().await else {
            panic!("expected every download to be removed")
        };
        removed.push(id);
    }
    removed.sort();
    assert_eq!(removed, ids);
    stop(&manager, &mut events).await;
    assert!(ctx.db.downloads().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_batch_that_does_not_fit_leaves_the_queue_unchanged() {
    let temp = tempfile::tempdir().unwrap();
    let ctx = context(&temp);
    let (manager, mut events) = start(&ctx);
    manager.enqueue(vec![job("catalog:0", "pending")]).unwrap();
    assert_eq!(progress(&mut events).await.status, Status::Queued);
    assert_eq!(progress(&mut events).await.status, Status::Running);
    let batch: Vec<_> = (1..=CAPACITY)
        .map(|n| job(&format!("catalog:{n}"), "pending"))
        .collect();
    manager.enqueue(batch).unwrap();
    assert!(matches!(events.next().await, Some(DownloadEvent::Error(_))));
    stop(&manager, &mut events).await;
    assert_eq!(ctx.db.downloads().await.unwrap().len(), 1);
}

async fn respond(listener: TcpListener, response: &str) {
    let (mut socket, _) = listener.accept().await.unwrap();
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        request.push(socket.read_u8().await.unwrap());
    }
    socket.write_all(response.as_bytes()).await.unwrap();
}

async fn refusal(ctx: &Context, spec: Download, status: &str) -> Failure {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/song.wav", listener.local_addr().unwrap());
    let response = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let job = Job::new(spec);
    let (_, result) = tokio::join!(
        respond(listener, &response),
        response::open(&ctx.client, &job, 0, &url)
    );
    result.err().expect("the server refused the request")
}

#[tokio::test]
async fn retries_follow_the_http_status_and_the_server_pause() {
    let temp = tempfile::tempdir().unwrap();
    let ctx = context(&temp);
    let direct = || Download::direct("https://example.org/song.wav").unwrap();

    let missing = refusal(&ctx, direct(), "404 Not Found").await;
    assert_eq!(missing.delay(0), None);
    let stale = refusal(&ctx, job("catalog:1", "1"), "404 Not Found").await;
    assert!(stale.delay(0).is_some());

    let busy = refusal(&ctx, direct(), "429 Too Many Requests\r\nRetry-After: 90").await;
    assert_eq!(busy.cooldown(), Some(Duration::from_secs(90)));
    assert_eq!(busy.delay(0), Some(Duration::from_secs(90)));
    assert_eq!(busy.delay(RETRIES - 1), Some(Duration::from_secs(300)));
    assert_eq!(busy.delay(RETRIES), None);

    let broken = refusal(&ctx, direct(), "500 Internal Server Error").await;
    assert_eq!(broken.cooldown(), None);
    assert!(broken.delay(0) < broken.delay(1));
}

#[tokio::test]
async fn an_interrupted_transfer_keeps_the_received_prefix_for_the_next_attempt() {
    let temp = tempfile::tempdir().unwrap();
    let mut ctx = context(&temp);
    let (events, _receiver) = futures::channel::mpsc::channel(16);
    ctx.events = events;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut job = Job::new(Download::direct("https://example.org/song.wav").unwrap());
    job.spec.url = Some(format!(
        "http://{}/song.wav",
        listener.local_addr().unwrap()
    ));
    let response = "HTTP/1.1 200 OK\r\nContent-Length: 100\r\nETag: \"test\"\r\n\r\nprefix";
    let (_sender, stop) = watch::channel(None);
    let (_, result) = tokio::join!(
        respond(listener, response),
        transfer::run(&mut ctx, &mut job, stop)
    );
    assert!(result.unwrap_err().delay(0).is_some());
    assert_eq!(job.etag.as_deref(), Some("\"test\""));
    let part = job.part(&ctx.storage).unwrap();
    assert_eq!(files::part_size(&part).await.unwrap(), 6);
}
