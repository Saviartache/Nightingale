use iced::futures::StreamExt;
use nightingale::content_blocker::{ContentBlocker, PublicResolver};
use nightingale::core::{MusicProvider, ProviderRegistry};
use nightingale::database::Database;
use nightingale::downloads::{Download, DownloadEvent, DownloadManager, Status};
use nightingale::engine::{Control, NativePlaybackEngine, PlaybackEngine, PlaybackEvent};
use nightingale::providers::YouTubeMusicProvider;
use nightingale::storage::Storage;
use std::{error::Error, sync::Arc, time::Duration};
use tokio::time::timeout;

// Big Buck Bunny, Blender Foundation, CC BY 3.0. No user library or credentials.
const TRACK: &str = "aqz-KE-bpKQ";

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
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
    let provider = YouTubeMusicProvider::new(client.clone());
    let results = provider.search("Big Buck Bunny".into(), 0, 5).await?;
    println!("Search returned {} results", results.len());
    let track = provider.metadata(TRACK.into()).await?;
    assert_eq!(track.source_id, TRACK);
    println!("Metadata received, duration = {} ms", track.duration_ms);
    let mut registry = ProviderRegistry::default();
    registry.register(provider)?;
    if std::env::args().nth(1).as_deref() == Some("--download") {
        let db = Database::open(&storage)?;
        let job = Download::temporary(registry.bookmark(&track))?;
        let (manager, events) = DownloadManager::new(storage, db, client, blocker, 1, registry);
        manager.enqueue(vec![job])?;
        let mut events = events.boxed();
        loop {
            match timeout(Duration::from_secs(75), events.next()).await? {
                Some(DownloadEvent::Completed(saved)) => {
                    assert!(saved.local_path.is_some());
                    println!("Verified and registered {}", saved.format);
                    manager.shutdown()?;
                }
                Some(DownloadEvent::Stopped) => break,
                Some(DownloadEvent::Progress(p)) => {
                    if let Status::Failed(error) = p.status {
                        return Err(error.into());
                    }
                }
                Some(DownloadEvent::Error(error)) => return Err(error.into()),
                _ => return Err("Unexpected end of download".into()),
            }
        }
    } else {
        let source = registry.resolve(track, false).await?;
        let (player, events) = NativePlaybackEngine::new(storage, client, blocker)?;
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
        println!("Native playback verified");
    }
    Ok(())
}
