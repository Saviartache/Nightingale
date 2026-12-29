use futures::StreamExt;
use nightingale::core::engine::{Control, NativePlaybackEngine, PlaybackEngine, PlaybackEvent};
use nightingale::core::{PlaybackSource, Track};
use nightingale::database::Database;
use nightingale::downloads::{Download, DownloadEvent, DownloadManager, Status};
use nightingale::network::Filters;
use nightingale::plugins::providers::{
    DirectProvider, MusicProvider, ProviderRegistry, YouTubeMusicProvider,
};
use nightingale::storage::Storage;
use std::{error::Error, time::Duration};
use tokio::time::timeout;

#[cfg(all(feature = "soundcloud", feature = "spotify"))]
mod services;

#[cfg(feature = "zaycev")]
#[path = "zaycev/live.rs"]
mod zaycev;

#[cfg(feature = "hitmo")]
mod discovery;

// Big Buck Bunny, Blender Foundation, CC BY 3.0. No user library or credentials.
const TRACK: &str = "aqz-KE-bpKQ";
// Openly licensed recording: https://commons.wikimedia.org/wiki/File:Example.ogg
const DIRECT: &str = "https://upload.wikimedia.org/wikipedia/commons/c/c8/Example.ogg";

struct Probe {
    storage: Storage,
    client: reqwest::Client,
    filters: Filters,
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
    let mode = std::env::args().nth(1);
    if mode.as_deref() == Some("--startup") {
        return timeout(Duration::from_secs(240), startup(storage)).await?;
    }
    let mut probe = Probe::new(storage)?;
    #[cfg(feature = "hitmo")]
    if mode.as_deref() == Some("--home") {
        return timeout(Duration::from_secs(30), discovery::home(probe)).await?;
    }
    #[cfg(feature = "hitmo")]
    if mode.as_deref() == Some("--artist") {
        return timeout(Duration::from_secs(120), discovery::artist(probe)).await?;
    }
    if mode.as_deref() == Some("--services") {
        #[cfg(all(feature = "soundcloud", feature = "spotify"))]
        return timeout(Duration::from_secs(540), services::check(probe)).await?;
        #[cfg(not(all(feature = "soundcloud", feature = "spotify")))]
        return Err("Enable soundcloud and spotify for --services".into());
    }
    if mode.as_deref() == Some("--zaycev") {
        #[cfg(feature = "zaycev")]
        return timeout(Duration::from_secs(90), zaycev::check(probe)).await?;
        #[cfg(not(feature = "zaycev"))]
        return Err("Enable the zaycev feature for --zaycev".into());
    }
    if mode.as_deref() == Some("--discovery") {
        #[cfg(feature = "hitmo")]
        return timeout(Duration::from_secs(120), discovery::check(probe)).await?;
        #[cfg(not(feature = "hitmo"))]
        return Err("Enable the hitmo feature for --discovery".into());
    }
    if mode.as_deref() == Some("--direct") {
        probe.registry.register(DirectProvider)?;
        let job = Download::direct(DIRECT)?;
        probe.play(job.track.clone(), false).await?;
        let saved = probe.download(job).await?;
        return probe.play(saved, false).await;
    }
    let provider = YouTubeMusicProvider::new(probe.client.clone());
    if mode.as_deref() == Some("--playlist") {
        let id = std::env::args()
            .nth(2)
            .ok_or("Missing public playlist ID")?;
        let tracks = provider.playlist(id).await?;
        if tracks.is_empty()
            || tracks
                .iter()
                .any(|t| t.artist.is_empty() || t.title.is_empty())
        {
            return Err("Missing playlist metadata".into());
        }
        println!("Verified {} tracks from a public playlist", tracks.len());
        return Ok(());
    }
    if mode.as_deref() == Some("--pages") {
        let query = "Daft Punk";
        let mut ids = std::collections::HashSet::new();
        for offset in [0, 10, 20] {
            let tracks = provider.search(query.into(), offset, 10).await?;
            if tracks.len() != 10
                || tracks
                    .into_iter()
                    .any(|t| t.artist.is_empty() || t.duration_ms == 0 || !ids.insert(t.id))
            {
                return Err("Missing or repeated music results".into());
            }
        }
        println!("Verified {} distinct music results across pages", ids.len());
        return Ok(());
    }
    if mode.as_deref() == Some("--catalog") {
        let tracks = provider.recommendations().await?;
        if tracks.is_empty()
            || tracks
                .iter()
                .any(|t| t.artist.is_empty() || t.title.is_empty())
        {
            return Err("Missing music results or metadata".into());
        }
        println!("Music catalog returned {} tracks", tracks.len());
        return Ok(());
    }
    let full = mode.as_deref() == Some("--full-music");
    let query = match mode.as_deref() {
        Some("--full-music") => "Kevin MacLeod Monkeys Spinning Monkeys",
        Some("--music") => "YouTube Audio Library Creative Commons",
        _ => "Big Buck Bunny",
    };
    let results = provider.search(query.into(), 0, 5).await?;
    println!("Search returned {} results", results.len());
    let id: &str = if full {
        &results
            .iter()
            .find(|t| (75_000..=240_000).contains(&t.duration_ms))
            .ok_or("Missing short music result")?
            .source_id
    } else if mode.as_deref() == Some("--music") {
        &results.first().ok_or("Missing music results")?.source_id
    } else {
        TRACK
    };
    let track = provider.metadata(id.into()).await?;
    if track.source_id != id {
        return Err("Unexpected track ID".into());
    }
    if full && !(75_000..=240_000).contains(&track.duration_ms) {
        return Err("Missing or inconsistent playback duration".into());
    }
    println!("Metadata received, duration = {} ms", track.duration_ms);
    if mode.as_deref() == Some("--streams") {
        let sources = provider.sources(track).await?;
        println!("Available audio streams: {}", sources.len());
        let source = &sources.first().ok_or("Missing source")?.playback;
        if let PlaybackSource::Segments(stream) = source {
            let init = timeout(Duration::from_secs(30), stream.0.chunk(0)).await??;
            if init.offset != 0 || init.data.get(4..8) != Some(b"ftyp") {
                return Err("Missing MP4 header".into());
            }
            let next = init.data.len() as u64;
            let media = timeout(Duration::from_secs(30), stream.0.chunk(next)).await??;
            println!(
                "Received MP4 initialization and {} media bytes",
                media.data.len()
            );
        } else {
            let (player, _events) = NativePlaybackEngine::new(
                probe.storage.clone(),
                probe.client.clone(),
                probe.filters.clone(),
            )?;
            player.prefetch(source.clone()).await?;
            println!("Received first audio bytes");
        }
        return Ok(());
    }
    probe.registry.register(provider)?;
    if mode.as_deref() == Some("--download") {
        let saved = probe
            .download(Download::temporary(probe.registry.bookmark(&track))?)
            .await?;
        probe.play(saved, false).await?;
    } else {
        timeout(Duration::from_secs(360), probe.play(track, full)).await??;
    }
    Ok(())
}

async fn startup(storage: Storage) -> Result<(), Box<dyn Error>> {
    for offset in [0, 12_000, 120_000] {
        // Recreate every in-memory playback resource. Only the on-disk rules survive.
        let mut probe = Probe::new(storage.clone())?;
        probe
            .registry
            .register(YouTubeMusicProvider::new(probe.client.clone()))?;
        let track = probe
            .registry
            .track_link(&format!("https://youtu.be/{TRACK}"))?;
        println!("Starting at {offset} ms");
        probe.start(track, false, offset).await?;
    }
    Ok(())
}

impl Probe {
    fn new(storage: Storage) -> Result<Self, String> {
        let client = nightingale::network::client()?;
        Ok(Self {
            filters: nightingale::plugins::filters(&storage, &client),
            storage,
            client,
            registry: ProviderRegistry::default(),
        })
    }

    async fn download(&self, job: Download) -> Result<Track, Box<dyn Error>> {
        let db = Database::open(&self.storage)?;
        let (manager, events) = DownloadManager::new(
            self.storage.clone(),
            db.clone(),
            self.client.clone(),
            self.filters.clone(),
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

    async fn play(&self, track: Track, full: bool) -> Result<(), Box<dyn Error>> {
        self.start(track, full, 0).await
    }

    async fn start(&self, track: Track, full: bool, offset: u64) -> Result<(), Box<dyn Error>> {
        let started = std::time::Instant::now();
        let mut duration = track.duration_ms;
        let seek = matches!(track.provider.as_str(), "soundcloud" | "spotify")
            && duration > 12_000
            && !full;
        let local = track.local_path.clone();
        if local.is_none() {
            self.filters.prepare(&track.provider);
        }
        let source = self.registry.resolve(track, false).await?;
        println!("Source resolved in {:?}", started.elapsed());
        let mode = match (&source, local) {
            (
                PlaybackSource::Direct(..)
                | PlaybackSource::Segments(_)
                | PlaybackSource::Fragments(_)
                | PlaybackSource::Pcm(_),
                None,
            ) => "online",
            (PlaybackSource::Local(path), Some(saved)) if path == &saved => "offline",
            _ => return Err("Unexpected playback source".into()),
        };
        let (player, events) = NativePlaybackEngine::new(
            self.storage.clone(),
            self.client.clone(),
            self.filters.clone(),
        )?;
        let mut events = events.boxed();
        player.play(source, offset, 0.0)?;
        let mut position = 0;
        let mut seek_sent = false;
        loop {
            match timeout(Duration::from_secs(75), events.next()).await? {
                Some(PlaybackEvent::Position(ms)) => {
                    if position == 0 && offset != 0 && ms != offset {
                        return Err(format!("Resumed at {ms} ms instead of {offset} ms").into());
                    }
                    position = ms;
                    if seek && !seek_sent && ms >= 500 {
                        player.control(Control::Seek(10_000))?;
                        seek_sent = true;
                    } else if !full && ms >= if seek { 10_500 } else { offset + 500 } {
                        break;
                    }
                }
                Some(PlaybackEvent::Started(ms)) => {
                    println!("Started in {:?}", started.elapsed());
                    if duration == 0 {
                        duration = ms;
                    }
                }
                Some(PlaybackEvent::Ended)
                    if full && duration > 0 && duration.abs_diff(position) <= 1500 =>
                {
                    break;
                }
                Some(PlaybackEvent::Buffering(_)) => continue,
                Some(PlaybackEvent::OutputUnavailable) => {
                    return Err("Audio output unavailable".into());
                }
                Some(PlaybackEvent::Interrupted) => {
                    return Err(format!("Interrupted audio ({position} ms)").into());
                }
                Some(PlaybackEvent::Failed(error)) => {
                    return Err(format!("{error} ({position} ms)").into());
                }
                _ => {
                    return Err(
                        format!("Unexpected end of audio ({position}/{duration} ms)").into(),
                    );
                }
            }
        }
        player.control(Control::Stop)?;
        println!("Native {mode} playback verified ({position} ms)");
        Ok(())
    }
}
