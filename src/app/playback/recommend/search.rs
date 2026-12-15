use super::{Artist, BATCH, ProviderRegistry, Seen, Track, identity, relevance};
use crate::plugins::providers::MusicProvider;
use futures::{StreamExt, stream};
use std::collections::HashSet;
use std::time::Duration;
use tokio::time::{Instant, timeout_at};

const LIMIT: usize = 15;

pub(super) fn safe(raw: &str) -> bool {
    raw.len() <= 160
        && raw
            .chars()
            .all(|c| c.is_alphanumeric() || " '-_&.,;’()".contains(c))
}

fn valid(track: &Track, provider: &str) -> bool {
    track.provider == provider
        && track.local_path.is_none()
        && [&track.id, &track.source_id, &track.title]
            .iter()
            .all(|s| !s.trim().is_empty() && s.len() <= 8192 && !s.contains('\0'))
        && track.artist.len() <= 4096
        && track.album.len() <= 4096
        && track.duration_ms <= i64::MAX as u64
        && track
            .artwork
            .as_ref()
            .is_none_or(|a| a.starts_with("https://"))
}

async fn by_artist(
    provider: &dyn MusicProvider,
    artist: &Artist,
    seen: &Seen,
    deadline: Instant,
) -> (Vec<Track>, bool) {
    let mut songs = Vec::new();
    let mut unique = HashSet::new();
    let mut offset = 0;
    for _ in 0..2 {
        let query = provider.search(artist.name.clone(), offset, LIMIT);
        let Ok(Ok(items)) = timeout_at(deadline, query).await else {
            return (songs, true);
        };
        let more = items.len() >= LIMIT;
        for mut track in items.into_iter().take(LIMIT) {
            if !valid(&track, provider.id())
                || seen.ids.contains(&track.id)
                || relevance(&track, std::slice::from_ref(artist)) == 0
            {
                continue;
            }
            let key = identity(&track.artist, &track.title);
            if !seen.songs.contains(&key) && unique.insert(key) {
                track.favorite = false;
                songs.push(track);
            }
        }
        if !more || songs.len() >= BATCH || offset != 0 {
            break;
        }
        let played = seen
            .songs
            .iter()
            .filter(|(key, _)| key == &artist.key)
            .count();
        offset = (played / LIMIT).clamp(1, 4) * LIMIT;
    }
    (songs, false)
}

pub(super) async fn fetch(
    providers: &ProviderRegistry,
    artists: &[Artist],
    seen: &Seen,
) -> Result<Vec<Track>, String> {
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut calls = Vec::new();
    let provider = seen.provider.as_deref();
    for service in providers.remote() {
        if provider.is_some_and(|id| service.id() != id) {
            continue;
        }
        let caps = service.capabilities();
        if !caps.search || !caps.playback {
            continue;
        }
        for artist in artists.iter().filter(|a| a.searchable) {
            calls.push(by_artist(service, artist, seen, deadline));
        }
    }
    let mut results = stream::iter(calls).buffered(4);
    let mut found = Vec::new();
    let mut failed = false;
    while let Some((items, error)) = results.next().await {
        failed |= error;
        found.extend(items);
    }
    if failed && found.is_empty() {
        return Err("Не удалось найти продолжение очереди у провайдеров".into());
    }
    Ok(found)
}
