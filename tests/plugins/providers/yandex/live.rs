use futures::StreamExt;
use nightingale::core::engine::{Control, NativePlaybackEngine, PlaybackEngine, PlaybackEvent};
use nightingale::core::{PlaybackSource, Track};
use nightingale::plugins::providers::{MusicProvider, YandexMusicProvider};
use nightingale::storage::Storage;
use reqwest::Url;
use std::io::{IsTerminal, Read};
use std::time::Duration;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), String> {
    tokio::time::timeout(Duration::from_secs(180), probe())
        .await
        .map_err(|_| "Yandex Music probe timed out")?
}

async fn probe() -> Result<(), String> {
    let client = nightingale::network::client()?;
    let provider = YandexMusicProvider::new(client.clone());
    let account = provider.account().ok_or("Missing account interface")?;
    let url = Url::parse("https://music.yandex.ru/track/10994777").unwrap();
    let track = provider.track_link(&url)?.ok_or("Missing track")?;
    check_signed_out(&provider, &track).await?;
    if std::env::args().nth(1).as_deref() != Some("--token-stdin") {
        println!("Guest playback blocked. Signed-in playback requires --token-stdin.");
        return Ok(());
    }
    account.sign_in(read_token()?).await?;
    let track = check_catalog(&provider).await?;
    let temp = tempfile::tempdir().map_err(|_| "Cannot create temporary library")?;
    let storage = Storage::at(temp.path().join("store"))?;
    let (player, events) = NativePlaybackEngine::new(storage, client, Default::default())?;
    let mut events = events.boxed();
    for attempt in 1..=2 {
        let source = provider.play(track.clone()).await?;
        if !matches!(source, PlaybackSource::Direct("yandex", _)) {
            return Err("Expected a complete Yandex MP3".into());
        }
        player.play(source, 0, 0.0)?;
        check_playback(&mut events, track.duration_ms).await?;
        player.control(Control::Stop)?;
        println!("Playback {attempt} passed the 30-second mark");
    }
    account.sign_out();
    check_signed_out(&provider, &track).await
}

fn read_token() -> Result<String, String> {
    let input = std::io::stdin();
    if input.is_terminal() {
        return Err("Provide the token via a secure pipe, not the terminal".into());
    }
    let mut token = String::new();
    let n = input
        .lock()
        .take(4099)
        .read_to_string(&mut token)
        .map_err(|_| "Cannot read token")?;
    if n > 4098 {
        return Err("Token too long".into());
    }
    Ok(token)
}

async fn check_signed_out(provider: &YandexMusicProvider, track: &Track) -> Result<(), String> {
    if !matches!(provider.play(track.clone()).await, Err(e) if e.contains("Войдите")) {
        return Err("Signed-out playback did not require login".into());
    }
    Ok(())
}

async fn check_catalog(provider: &YandexMusicProvider) -> Result<Track, String> {
    let results = provider.search("Andy Hunter".into(), 0, 10).await?;
    let chart = provider.recommendations().await?;
    let playlist = provider.playlist("yamusic-top/1000".into()).await?;
    if results.is_empty() || chart.is_empty() || playlist.is_empty() {
        return Err("Missing catalog results".into());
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
    provider.metadata("10994777".into()).await
}

async fn check_playback(
    events: &mut (impl futures::Stream<Item = PlaybackEvent> + Unpin),
    expected: u64,
) -> Result<(), String> {
    let mut started = false;
    while let Some(event) = events.next().await {
        match event {
            PlaybackEvent::Started(duration) => {
                println!("Native playback started, duration {duration} ms");
                if duration != 0 && duration.abs_diff(expected) > 2000 {
                    return Err("Stream duration differs from catalog".into());
                }
                started = true;
            }
            PlaybackEvent::Position(ms) if started && ms >= 31_000 => return Ok(()),
            PlaybackEvent::Failed(error) => return Err(error),
            PlaybackEvent::OutputUnavailable => return Err("Audio output unavailable".into()),
            PlaybackEvent::Interrupted => return Err("Audio stream interrupted".into()),
            PlaybackEvent::Ended => break,
            _ => {}
        }
    }
    Err("Playback ended prematurely".into())
}
