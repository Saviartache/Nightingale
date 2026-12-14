use iced::futures::StreamExt;
use nightingale::content_blocker::{ContentBlocker, PublicResolver};
use nightingale::core::{MusicProvider, PlaybackSource, ProviderRegistry, Track};
use nightingale::database::Database;
use nightingale::downloads::{Download, DownloadEvent, DownloadManager, Status};
use nightingale::engine::{Control, NativePlaybackEngine, PlaybackEngine, PlaybackEvent};
use nightingale::providers::{DirectProvider, YouTubeMusicProvider};
use nightingale::storage::Storage;
use std::{error::Error, sync::Arc, time::Duration};
use tokio::time::timeout;

// Big Buck Bunny, Blender Foundation, CC BY 3.0. No user library or credentials.
const TRACK: &str = "aqz-KE-bpKQ";
// Openly licensed recording: https://commons.wikimedia.org/wiki/File:Example.ogg
const DIRECT: &str = "https://upload.wikimedia.org/wikipedia/commons/c/c8/Example.ogg";

struct Probe {
    storage: Storage,
    client: reqwest::Client,
    blocker: ContentBlocker,
    registry: ProviderRegistry,
}

fn safe_message(message: String) -> String {
    if message.contains('?') {
        "Network error (URL omitted)".into()
    } else {
        message
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), String> {
    run().await.map_err(|error| safe_message(error.to_string()))
}

async fn run() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let storage = Storage::at(temp.path().join("store"))?;
    let client = reqwest::Client::builder()
        .user_agent(concat!("Nightingale/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .no_proxy()
        .dns_resolver(Arc::new(PublicResolver))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(20))
        .build()?;
    let blocker = ContentBlocker::new(storage.clone(), client.clone());
    let mut probe = Probe {
        storage,
        client,
        blocker,
        registry: ProviderRegistry::default(),
    };
    let mode = std::env::args().nth(1);
    if mode.as_deref() == Some("--direct") {
        probe.registry.register(DirectProvider)?;
        let job = Download::direct(DIRECT)?;
        probe.play(job.track.clone()).await?;
        let saved = probe.download(job).await?;
        return probe.play(saved).await;
    }
    let provider = YouTubeMusicProvider::new(probe.client.clone());
    let results = provider.search("Big Buck Bunny".into(), 0, 5).await?;
    println!("Search returned {} results", results.len());
    let track = provider.metadata(TRACK.into()).await?;
    if track.source_id != TRACK {
        return Err("Unexpected track ID".into());
    }
    println!("Metadata received, duration = {} ms", track.duration_ms);
    probe.registry.register(provider)?;
    if mode.as_deref() == Some("--download") {
        probe
            .download(Download::temporary(probe.registry.bookmark(&track))?)
            .await?;
    } else {
        probe.play(track).await?;
    }
    Ok(())
}

impl Probe {
    async fn download(&self, job: Download) -> Result<Track, Box<dyn Error>> {
        let db = Database::open(&self.storage)?;
        let (manager, events) = DownloadManager::new(
            self.storage.clone(),
            db.clone(),
            self.client.clone(),
            self.blocker.clone(),
            1,
            self.registry.clone(),
        );
        let id = job.track.id.clone();
        manager.enqueue(vec![job])?;
        let mut events = events.boxed();
        let mut completed = false;
        loop {
            match timeout(Duration::from_secs(75), events.next()).await? {
                Some(DownloadEvent::Completed(saved)) => {
                    if saved.id != id || saved.local_path.is_none() {
                        return Err("Unexpected download result".into());
                    }
                    completed = true;
                    manager.shutdown()?;
                }
                Some(DownloadEvent::Stopped) if completed => break,
                Some(DownloadEvent::Progress(p)) => {
                    if let Status::Failed(error) = p.status {
                        return Err(error.into());
                    }
                }
                Some(DownloadEvent::Error(error)) => eprintln!("Warning: {}", safe_message(error)),
                _ => return Err("Unexpected end of download".into()),
            }
        }
        let saved = db.get(id).await?.ok_or("Missing track in SQLite")?;
        if saved.local_path.is_none() {
            return Err("No local file registered in SQLite".into());
        }
        println!("Verified and registered {}", saved.format);
        Ok(saved)
    }

    async fn play(&self, track: Track) -> Result<(), Box<dyn Error>> {
        let local = track.local_path.clone();
        let source = self.registry.resolve(track, false).await?;
        let mode = match (&source, local) {
            (PlaybackSource::Direct(..), None) => "online",
            (PlaybackSource::Local(path), Some(saved)) if path == &saved => "offline",
            _ => return Err("Unexpected playback source".into()),
        };
        let (player, events) = NativePlaybackEngine::new(
            self.storage.clone(),
            self.client.clone(),
            self.blocker.clone(),
        )?;
        let mut events = events.boxed();
        player.play(source, 0, 0.0)?;
        loop {
            match timeout(Duration::from_secs(75), events.next()).await? {
                Some(PlaybackEvent::Position(ms)) if ms >= 500 => break,
                Some(PlaybackEvent::Position(_) | PlaybackEvent::Started(_)) => {}
                Some(PlaybackEvent::Failed(error)) => return Err(error.into()),
                _ => return Err("Unexpected end of audio".into()),
            }
        }
        player.control(Control::Stop)?;
        println!("Native {mode} playback verified (500 ms)");
        Ok(())
    }
}
