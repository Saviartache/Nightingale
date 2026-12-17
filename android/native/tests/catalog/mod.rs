mod browsing;
mod providers;
mod transfer;

use super::*;
use nightingale::plugins::providers::{Call, MusicProvider, ProviderCapabilities};
use serde_json::Value;
use std::time::Duration;
use tokio::time::timeout;

struct TestProvider;

impl MusicProvider for TestProvider {
    fn id(&self) -> &'static str {
        "test"
    }

    fn name(&self) -> &'static str {
        "Test"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            playback: true,
            search: true,
            ..Default::default()
        }
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            match query.as_str() {
                "slow" => return std::future::pending().await,
                "empty" => return Ok(Vec::new()),
                "error" => return Err("Не удалось загрузить".into()),
                "spoof" => {
                    return Ok(vec![Track {
                        id: "test:1".into(),
                        source_id: "1".into(),
                        provider: "test".into(),
                        title: "Test".into(),
                        local_path: Some("music/other.mp3".into()),
                        ..Track::default()
                    }]);
                }
                "songs" => {}
                _ => panic!("a URL must not be sent to a search provider"),
            }
            Ok((offset..(offset + limit).min(12))
                .map(|n| Track {
                    id: format!("test:{n}"),
                    provider: "test".into(),
                    source_id: n.to_string(),
                    title: format!("Song {n}"),
                    artist: "songs".into(),
                    ..Track::default()
                })
                .collect())
        })
    }
}

struct App {
    commands: mpsc::Sender<Command>,
    player: mpsc::Receiver<Selection>,
    events: mpsc::Receiver<String>,
    temp: tempfile::TempDir,
}

impl App {
    async fn start() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let (events, rx) = mpsc::channel(32);
        let mut services = Services::new(temp.path().join("store"), events).unwrap();
        services.providers.register(TestProvider).unwrap();
        let (commands, inbox) = mpsc::channel(16);
        let (output, player) = mpsc::channel(16);
        tokio::spawn(run(services, inbox, output));
        Self {
            commands,
            player,
            events: rx,
            temp,
        }
    }

    async fn send(&self, action: &str, value: &str, number: i64) {
        self.commands
            .send(Command {
                action: action.to_owned(),
                value: value.to_owned(),
                number,
            })
            .await
            .unwrap();
    }

    async fn expect(&mut self, matches: impl Fn(&Value) -> bool) -> Value {
        timeout(Duration::from_secs(3), async {
            loop {
                let event = serde_json::from_str(&self.events.recv().await.unwrap()).unwrap();
                if matches(&event) {
                    return event;
                }
            }
        })
        .await
        .expect("catalog event")
    }

    async fn start_search(&mut self) -> i64 {
        let library = self.expect(|e| e["type"] == "library").await;
        let providers = library["providers"].as_array().unwrap();
        self.expect(|e| e["type"] == "busy" && e["busy"] == false)
            .await;
        providers.iter().position(|p| p == "Test").unwrap() as i64 + 1
    }
}

#[tokio::test]
async fn search_cancels_stale_requests_and_queues_only_selected_track() {
    let mut app = App::start().await;
    let provider = app.start_search().await;
    app.send("search", "slow", provider).await;
    app.send("search", "songs", provider).await;
    app.expect(|e| e["page"] == "search" && e["more"] == true)
        .await;
    app.send("more", "", 0).await;
    app.expect(|e| e["page"] == "search" && e["tracks"][11]["id"] == "test:11")
        .await;
    app.send("select", "test:11", 0).await;
    let item = timeout(Duration::from_secs(3), app.player.recv()).await;
    let Ok(Some(Selection::Play {
        tracks,
        index,
        append,
    })) = item
    else {
        panic!("no playback selection");
    };
    assert!(!append);
    assert_eq!(index, 0);
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].id, "test:11");
}

#[tokio::test]
async fn busy_finishes_on_empty_result_error_and_rejected_link() {
    let mut app = App::start().await;
    let provider = app.start_search().await;
    for query in ["empty", "error", "https://example.net/?private=example"] {
        app.send("search", query, provider).await;
        app.expect(|e| e["type"] == "busy" && e["busy"] == false)
            .await;
    }
}

#[tokio::test]
async fn playlist_and_favorites_share_the_same_catalog() {
    let mut app = App::start().await;
    app.start_search().await;
    app.send("link", "https://example.org/song.mp3", 0).await;
    let result = app.expect(|e| e["tracks"][0]["title"] == "song").await;
    let id = result["tracks"][0]["id"].as_str().unwrap();
    app.send("favorite", id, 0).await;
    app.expect(|e| e["tracks"][0]["favorite"] == true).await;
    let item = timeout(Duration::from_secs(3), app.player.recv()).await;
    assert!(matches!(item, Ok(Some(Selection::Change(t))) if t.favorite && t.id == id));
    app.send("create", "Songs", 0).await;
    let library = app.expect(|e| e["playlists"][0]["name"] == "Songs").await;
    let playlist = library["playlists"][0]["id"].as_i64().unwrap();
    app.send("add", id, playlist).await;
    let added = app.expect(|e| e["type"] == "message").await;
    assert_eq!(added["message"], "Трек добавлен в плейлист");
    assert_eq!(added["messageEn"], "Track added to playlist");
    app.send("add", id, playlist).await;
    let duplicate = app.expect(|e| e["type"] == "message").await;
    assert_eq!(duplicate["message"], "Трек уже есть в плейлисте");
    assert_eq!(
        duplicate["messageEn"],
        "This track is already in the playlist"
    );
    app.send("browse", "playlist", playlist).await;
    app.expect(|e| e["page"] == "playlist" && e["tracks"][0]["id"] == id)
        .await;
    app.send("remove", id, playlist).await;
    app.expect(|e| e["page"] == "playlist" && e["tracks"] == json!([]))
        .await;
    app.send("delete", "", playlist).await;
    app.expect(|e| e["playlists"] == json!([])).await;
    app.send("browse", "favorites", 0).await;
    app.expect(|e| e["page"] == "favorites" && e["tracks"][0]["id"] == id)
        .await;
}

#[tokio::test]
async fn import_validates_paths_and_removes_only_the_assigned_temporary_file() {
    let mut app = App::start().await;
    app.start_search().await;
    let root = app.temp.path().join("store");
    let token = "b2345678-89ab-4cde-8fed-0123456789ab";
    let dir = root.join("temp").join(token);
    std::fs::create_dir_all(&dir).unwrap();
    let mut wav = b"RIFF\xA4\x00\x00\x00WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x80\0\0\0".to_vec();
    wav.resize(172, 0);
    std::fs::write(dir.join("Song.wav"), wav).unwrap();
    app.send("import", "../config.json", 0).await;
    app.send("import", &format!("{token}/../../config.json"), 0)
        .await;
    app.send("import", &format!("{token}/Song.wav"), 0).await;
    app.expect(|e| e["page"] == "all" && e["tracks"][0]["title"] == "Song")
        .await;
    assert!(root.join("config.json").exists());
    assert!(!dir.exists());
}
