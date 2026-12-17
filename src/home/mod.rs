#[cfg(test)]
#[path = "../../tests/home/mod.rs"]
mod tests;

use crate::artists;
use crate::core::Track;
use crate::database::{ArtistHistory, Database, ListeningProfile};
use crate::plugins::providers::{MusicProvider, ProviderRegistry, valid_search_hit};
use futures::{StreamExt, stream};
use std::cmp::Reverse;
use std::collections::HashSet;
use std::time::{Duration, SystemTime};
use tokio::time::{Instant, timeout_at};

const FREQUENT_PLAYS: usize = 10;
const ARTISTS: usize = 8;
const PER_ARTIST: usize = 4;
const SEARCH_SIZE: usize = 20;

fn select(profile: &ListeningProfile, day: usize) -> Vec<(&str, &ArtistHistory)> {
    let mut ranked: Vec<_> = profile
        .artists
        .iter()
        .filter(|(_, a)| a.saved > 0 || a.plays >= FREQUENT_PLAYS)
        .map(|(key, a)| (key.as_str(), a))
        .collect();
    ranked.sort_unstable_by_key(|&(key, a)| {
        (Reverse((a.saved > 0, a.plays, a.saved, a.recent)), key)
    });
    if ranked.len() > ARTISTS {
        // Keep the strongest matches and give the rest of the library a daily turn.
        let rotating = &mut ranked[ARTISTS / 2..];
        rotating.rotate_left((day * (ARTISTS / 2)) % rotating.len());
        ranked.truncate(ARTISTS);
        ranked.sort_by_key(|(_, a)| a.saved == 0);
    }
    ranked
}

fn candidate(track: &Track, key: &str, profile: &ListeningProfile) -> Option<String> {
    if profile.ids.contains(&track.id) {
        return None;
    }
    let (credits, title) = artists::recording(&track.provider, &track.artist, &track.title);
    let title = title.trim().to_lowercase();
    let mut matches = false;
    for name in artists::names(credits) {
        let artist = artists::key(name);
        matches |= artist == key;
        if profile
            .artists
            .get(&artist)
            .is_some_and(|a| a.titles.contains(&title))
        {
            return None;
        }
    }
    matches.then_some(title)
}

async fn search_artist(
    key: &str,
    artist: &ArtistHistory,
    services: &[&dyn MusicProvider],
    profile: &ListeningProfile,
    deadline: Instant,
) -> Result<Vec<Track>, ()> {
    let preferred = services.iter().copied().find(|p| p.id() == artist.provider);
    let others = services
        .iter()
        .copied()
        .filter(|p| p.id() != artist.provider);
    let mut songs = Vec::new();
    let mut titles = HashSet::new();
    let mut received = false;
    let mut sources = preferred.into_iter().chain(others);
    let mut next_page = None;
    for _ in 0..2 {
        if Instant::now() >= deadline {
            break;
        }
        let Some((provider, offset)) = next_page.take().or_else(|| sources.next().map(|p| (p, 0)))
        else {
            break;
        };
        let call = provider.discover(artist.name.clone(), offset, SEARCH_SIZE);
        let until = deadline.min(Instant::now() + Duration::from_secs(4));
        let Ok(Ok(items)) = timeout_at(until, call).await else {
            continue;
        };
        received = true;
        let full = items.len() >= SEARCH_SIZE;
        for mut track in items.into_iter().take(SEARCH_SIZE) {
            if !valid_search_hit(&track, provider.id())
                || provider.collection_link(&track).is_some()
                || !candidate(&track, key, profile).is_some_and(|title| titles.insert(title))
            {
                continue;
            }
            track.favorite = false;
            songs.push(track);
            if songs.len() == PER_ARTIST {
                return Ok(songs);
            }
        }
        if songs.is_empty() && full {
            next_page = Some((provider, SEARCH_SIZE));
        }
    }
    received.then_some(songs).ok_or(())
}

pub(crate) fn services(providers: &ProviderRegistry) -> impl Iterator<Item = &dyn MusicProvider> {
    providers.remote().filter(|p| {
        let caps = p.capabilities();
        caps.search && caps.playback && !caps.file_links
    })
}

/// Find unheard songs by artists the listener saved or plays frequently.
pub async fn discover(db: &Database, providers: &ProviderRegistry) -> Result<Vec<Track>, String> {
    let services: Vec<_> = services(providers).collect();
    if services.is_empty() {
        return Ok(Vec::new());
    }
    let profile = db.listening_profile().await?;
    let day = SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs()
        / 86_400;
    let artists = select(&profile, day as usize);
    let deadline = Instant::now() + Duration::from_secs(8);
    let calls: Vec<_> = artists
        .iter()
        .enumerate()
        .map(|(rank, &(key, artist))| {
            let work = search_artist(key, artist, &services, &profile, deadline);
            async move { (rank, work.await) }
        })
        .collect();
    let mut results = stream::iter(calls).buffer_unordered(4);
    let mut batches = Vec::new();
    while let Some((rank, result)) = results.next().await {
        if let Ok(songs) = result {
            batches.push((rank, songs.into_iter()));
        }
    }
    if batches.is_empty() && !artists.is_empty() {
        return Err(
            "Не удалось обновить подборку. Проверьте подключение и повторите попытку".into(),
        );
    }
    let songs = mix(providers, batches);
    let mut songs = db.merge_saved(songs).await?;
    songs.retain(|t| !t.favorite && t.local_path.is_none());
    Ok(songs)
}

fn mix(
    providers: &ProviderRegistry,
    mut batches: Vec<(usize, std::vec::IntoIter<Track>)>,
) -> Vec<Track> {
    // Interleave artists in preference order regardless of which request completed first.
    batches.sort_unstable_by_key(|(rank, _)| *rank);
    let mut ids = HashSet::new();
    let mut titles = HashSet::new();
    let mut songs = Vec::new();
    for _ in 0..PER_ARTIST {
        for track in batches.iter_mut().filter_map(|(_, batch)| batch.next()) {
            if !providers.can_stream(&track) || !ids.insert(track.id.clone()) {
                continue;
            }
            let (credits, title) = artists::recording(&track.provider, &track.artist, &track.title);
            let title = title.to_lowercase();
            let keys = || artists::names(credits).map(|name| (artists::key(name), title.clone()));
            if keys().any(|key| titles.contains(&key)) {
                continue;
            }
            titles.extend(keys());
            songs.push(track);
        }
    }
    songs
}
