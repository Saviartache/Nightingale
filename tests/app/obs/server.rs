use super::*;
use reqwest::{Client, Response, StatusCode};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::time::timeout;

struct Live {
    origin: String,
    client: Client,
    task: tokio::task::JoinHandle<std::io::Result<()>>,
}

impl Live {
    async fn start(model: &mut Model) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let (sender, receiver) = watch::channel(Snapshot::new(model));
        model.obs = State::Running(sender);
        model.config.obs_enabled = true;
        let (styles, failed) = style::Styles::load(model.storage.clone()).await;
        assert!(!failed);
        let task = tokio::spawn(server::serve(listener, receiver, styles));
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        Self {
            origin,
            client,
            task,
        }
    }

    async fn get(&self, path: &str) -> Response {
        self.client
            .get(format!("{}{path}", self.origin))
            .send()
            .await
            .unwrap()
    }

    async fn state(&self) -> Value {
        let response = self.get("/api/state").await;
        serde_json::from_slice(&response.bytes().await.unwrap()).unwrap()
    }

    async fn save(&self, style: &Value, origin: &str) -> StatusCode {
        self.client
            .put(format!("{}/api/style", self.origin))
            .header("Content-Type", "application/json")
            .header("Origin", origin)
            .body(style.to_string())
            .send()
            .await
            .unwrap()
            .status()
    }
}

async fn event(stream: &mut Response) -> Value {
    let mut data = Vec::new();
    while !data.ends_with(b"\n\n") {
        data.extend_from_slice(&stream.chunk().await.unwrap().unwrap());
    }
    serde_json::from_slice(data.strip_prefix(b"data: ").unwrap()).unwrap()
}

#[tokio::test]
async fn server_reports_a_busy_port_and_recovers_after_release() {
    let (_temp, model) = player();
    let occupied = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = occupied.local_addr().unwrap().to_string();
    let (sender, receiver) = watch::channel(Snapshot::new(&model));
    let (mut output, mut events) = futures::channel::mpsc::channel(2);
    let storage = model.storage.clone();
    let failed = server::run(&address, storage.clone(), receiver.clone(), &mut output).await;
    assert_eq!(failed.unwrap_err().kind(), std::io::ErrorKind::AddrInUse);
    drop(occupied);
    let task =
        tokio::spawn(async move { server::run(&address, storage, receiver, &mut output).await });
    let ready = timeout(Duration::from_secs(2), events.next())
        .await
        .unwrap();
    assert_eq!(ready, Some(Event::Ready { style_error: false }));
    drop(sender);
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn streams_current_cover_timing_and_style_until_disabled() {
    let (_temp, mut model) = player();
    let server = Live::start(&mut model).await;
    let mut events = server.get("/events").await;
    assert_eq!(event(&mut events).await, server.state().await);
    load_cover(&mut model).await;
    model.player.active = true;
    model.player.playing = true;
    model.sync_obs();
    let latest = event(&mut events).await;
    assert_eq!(latest["state"], "playing");
    let cover = latest["track"]["cover"].as_str().unwrap();
    assert!(cover.starts_with("/cover/"));
    assert_eq!(latest["track"]["accent"], "#ff0000");
    let response = server.get(cover).await;
    assert_eq!(response.headers()["content-type"], "image/png");
    let image = image::load_from_memory(&response.bytes().await.unwrap()).unwrap();
    assert_eq!(image.to_rgba8().get_pixel(0, 0).0, [255, 0, 0, 255]);

    model.player.position = 16_000;
    model.player.queue.tracks[0].favorite = false;
    model.sync_obs();
    let clock = event(&mut events).await;
    assert_eq!(clock["position_ms"], 16_000);
    assert_eq!(clock["track"]["favorite"], false);
    assert_eq!(clock["track"]["cover"], cover);
    assert!(clock.get("style").is_none());
    model.player.queue.clear();
    model.sync_obs();
    assert!(event(&mut events).await["track"].is_null());
    assert_eq!(server.get(cover).await.status(), StatusCode::NOT_FOUND);

    let mut style = server.state().await["style"].take();
    style["html"] = json!("<section>{{artist}}</section>".repeat(512));
    style["customHtml"] = json!(true);
    style["htmlTransforms"] = json!({"ab127": [-12, 4, 125, 80]});
    style["titleScaleX"] = json!(120);
    style["durationY"] = json!(-24);
    assert_eq!(server.save(&style, &server.origin).await, 204);
    assert_eq!(event(&mut events).await["style"], style);
    let _ = model.set_obs_enabled(false);
    timeout(Duration::from_secs(2), server.task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(events.chunk().await.unwrap().is_none());
    let restored = Live::start(&mut model).await;
    assert_eq!(restored.state().await["style"], style);
}

#[tokio::test]
async fn only_serves_embedded_assets_and_rejects_foreign_or_invalid_edits() {
    let (_temp, mut model) = player();
    let server = Live::start(&mut model).await;
    for path in [
        "/",
        "/?preview",
        "/editor",
        "/editor.css",
        "/editor.js",
        "/widget.css",
        "/widget.js",
        "/template.js",
        "/controls.js",
        "/code.js",
        "/preview.js",
        "/selection.js",
        "/geometry.js",
        "/guides.js",
        "/schema.json",
        "/icon.svg",
    ] {
        let response = server.get(path).await;
        assert_eq!(response.status(), 200, "{path}");
        assert!(response.headers().contains_key("content-security-policy"));
        let headers = response.headers();
        assert!(!headers.contains_key("access-control-allow-origin"));
    }
    for path in ["/config.json", "/artwork/private.jpg", "/cover/unknown"] {
        assert_eq!(server.get(path).await.status(), 404);
    }
    let foreign_host = server
        .client
        .get(format!("{}/api/state", server.origin))
        .header("Host", "example.org")
        .send()
        .await
        .unwrap();
    assert_eq!(foreign_host.status(), 403);
    let original = server.state().await;
    let mut style = original["style"].clone();
    style["x"] = json!(10);
    assert_eq!(server.save(&style, "https://example.org").await, 403);
    style["x"] = json!(100_000);
    assert_eq!(server.save(&style, &server.origin).await, 400);
    assert_eq!(server.state().await, original);
}
