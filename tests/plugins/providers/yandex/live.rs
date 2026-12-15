use futures::StreamExt;
use nightingale::core::PlaybackSource;
use nightingale::core::engine::{Control, NativePlaybackEngine, PlaybackEngine, PlaybackEvent};
use nightingale::plugins::providers::{MusicProvider, YandexMusicProvider};
use nightingale::storage::Storage;
use reqwest::Url;
use std::time::Duration;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), String> {
    tokio::time::timeout(Duration::from_secs(90), probe())
        .await
        .map_err(|_| "Yandex Music probe timed out")?
}

async fn probe() -> Result<(), String> {
    let client = nightingale::network::client()?;
    let provider = YandexMusicProvider::new(client.clone());
    let results = provider.search("Andy Hunter".into(), 0, 10).await?;
    let chart = provider.recommendations().await?;
    let playlist = provider.playlist("yamusic-top/1000".into()).await?;
    if results.is_empty() || chart.is_empty() || playlist.is_empty() {
        return Err("Missing guest catalog results".into());
    }
    println!(
        "Search {}, chart {}, playlist {}",
        results.len(),
        chart.len(),
        playlist.len()
    );
    for path in ["artist/36825", "album/4468564"] {
        let url = Url::parse(&format!("https://music.yandex.ru/{path}")).unwrap();
        let page = provider
            .browse(provider.catalog_link(&url).unwrap())
            .await?;
        if page.items.is_empty() && page.tracks.is_empty() {
            return Err("Empty catalog page".into());
        }
        println!(
            "{} releases, {} tracks",
            page.items.len(),
            page.tracks.len()
        );
    }
    let track = provider.metadata("10994777".into()).await?;
    let source = provider.sources(track).await?.pop().ok_or("No audio")?;
    println!("{} {}", source.format, source.quality);
    let preview = matches!(source.playback, PlaybackSource::Preview(..));
    let temp = tempfile::tempdir().map_err(|_| "Cannot create temporary library")?;
    let storage = Storage::at(temp.path().join("store"))?;
    let (player, events) = NativePlaybackEngine::new(storage, client, Default::default())?;
    let mut events = events.boxed();
    player.play(source.playback, 0, 0.0)?;
    let mut duration_ms = None;
    let mut position = 0;
    while let Some(event) = events.next().await {
        match event {
            PlaybackEvent::Started(duration) => {
                println!("Native playback started, duration {duration} ms");
                duration_ms = Some(duration);
            }
            PlaybackEvent::Position(ms) if duration_ms.is_some() => {
                position = ms;
                if ms >= 1000 && !preview {
                    println!("Position advanced to {ms} ms");
                    return player.control(Control::Stop);
                }
            }
            PlaybackEvent::Failed(error) => return Err(error),
            PlaybackEvent::Ended
                if preview
                    && position >= 1000
                    && duration_ms.is_some_and(|d| d.abs_diff(position) <= 1000) =>
            {
                println!("Preview completed, last position {position} ms");
                return Ok(());
            }
            PlaybackEvent::Ended => break,
            _ => {}
        }
    }
    Err("Playback ended prematurely".into())
}
