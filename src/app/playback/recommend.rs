mod search;

#[cfg(test)]
#[path = "../../../tests/app/playback/recommend.rs"]
mod tests;

use super::{Database, ProviderRegistry, Queue, Track, queue};
use crate::app::artists;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::sync::Arc;

const BATCH: usize = 5;
const ARTISTS: usize = 2;

pub(super) struct Seed {
    provider: Option<Arc<str>>,
    recent: Vec<String>,
    data: String,
    ends: Vec<[usize; 3]>,
}

impl Seed {
    pub(super) fn new(queue: &Queue) -> Self {
        let provider = queue.context.as_ref().and_then(|c| c.provider.as_deref());
        let context = queue.context.as_ref().map(|c| &c.list);
        let lists = std::iter::once(queue).chain(context);
        let recent = queue
            .search_end()
            .is_none()
            .then_some(queue)
            .into_iter()
            .chain(context)
            .flat_map(|list| {
                (0..=list.rank())
                    .rev()
                    .filter_map(move |rank| list.tracks.get(list.slot(rank)?))
            })
            .filter(|t| provider.is_none_or(|id| t.provider == id))
            .take(8)
            .map(|t| artists::primary(t).to_owned())
            .collect();
        let count = queue.tracks.len() + context.map_or(0, |list| list.tracks.len());
        let tracks = lists.flat_map(|list| &list.tracks);
        let mut bytes = 0;
        for track in tracks.clone() {
            bytes += track.id.len() + track.artist.len() + track.title.len();
        }
        // Pack exact values in two allocations on the UI thread, including embedded separators.
        let mut data = String::with_capacity(bytes);
        let mut ends = Vec::with_capacity(count);
        for track in tracks {
            data.push_str(&track.id);
            let id = data.len();
            data.push_str(&track.artist);
            let artist = data.len();
            data.push_str(&track.title);
            ends.push([id, artist, data.len()]);
        }
        Self {
            provider: provider.map(Arc::from),
            recent,
            data,
            ends,
        }
    }
}

fn identity(artist: &str, title: &str) -> (String, String) {
    let (artist, title) = artists::credited(title).unwrap_or((artist, title));
    (artists::key(artist), title.trim().to_lowercase())
}

struct Seen {
    provider: Option<Arc<str>>,
    ids: Arc<HashSet<String>>,
    songs: HashSet<(String, String)>,
}

impl Seen {
    fn new(seed: Seed) -> Self {
        let mut ids = HashSet::with_capacity(seed.ends.len());
        let mut songs = HashSet::with_capacity(seed.ends.len());
        let mut start = 0;
        for [id, artist, end] in seed.ends {
            ids.insert(seed.data[start..id].to_owned());
            songs.insert(identity(&seed.data[id..artist], &seed.data[artist..end]));
            start = end;
        }
        Self {
            provider: seed.provider,
            ids: Arc::new(ids),
            songs,
        }
    }
}

struct Artist {
    name: String,
    key: String,
    searchable: bool,
}

fn artists_for<'a>(names: impl Iterator<Item = &'a str>) -> Vec<Artist> {
    let mut list = Vec::<Artist>::new();
    let credits = names.flat_map(|raw| {
        let safe = search::safe(raw);
        artists::names(raw).map(move |name| (name, safe))
    });
    for (name, safe) in credits {
        let key = artists::key(name);
        if matches!(
            key.as_str(),
            "unknown" | "unknown artist" | "various artists" | "неизвестный исполнитель"
        ) || key.chars().any(char::is_control)
            || !key.chars().any(char::is_alphanumeric)
            || list.iter().any(|a| a.key == key)
        {
            continue;
        }
        list.push(Artist {
            name: name.to_owned(),
            key,
            searchable: safe && name.chars().any(char::is_alphabetic),
        });
        if list.len() == ARTISTS {
            break;
        }
    }
    list
}

fn relevance(track: &Track, artists: &[Artist]) -> usize {
    artists::performers(track)
        .filter_map(|name| {
            let key = artists::key(name);
            artists.iter().position(|a| a.key == key)
        })
        .min()
        .map_or(0, |position| ARTISTS - position)
}

fn select(
    mut tracks: Vec<Track>,
    seen: &Seen,
    artists: &[Artist],
    providers: &ProviderRegistry,
) -> Vec<Track> {
    tracks.sort_by_cached_key(|t| {
        Reverse((relevance(t, artists), t.favorite, t.local_path.is_some()))
    });
    let mut selected = Vec::with_capacity(BATCH);
    let mut keys = HashSet::with_capacity(BATCH);
    for track in tracks.into_iter().filter(queue::available(providers)) {
        if seen.ids.contains(&track.id) || selected.iter().any(|t: &Track| t.id == track.id) {
            continue;
        }
        let key = identity(&track.artist, &track.title);
        if seen.songs.contains(&key) || !keys.insert(key) {
            continue;
        }
        selected.push(track);
        if selected.len() == BATCH {
            break;
        }
    }
    selected
}

pub(super) async fn find(
    db: Database,
    providers: ProviderRegistry,
    seed: Seed,
    online: bool,
) -> Result<Vec<Track>, String> {
    if seed.ends.is_empty() {
        return Ok(Vec::new());
    }
    let mut artists = artists_for(seed.recent.iter().map(String::as_str));
    let seen = tokio::task::spawn_blocking(move || Seen::new(seed))
        .await
        .map_err(|_| "Не удалось обработать очередь")?;
    let registry = providers.clone();
    let provider = seen.provider.clone();
    let names = artists.iter().map(|a| a.name.clone()).collect();
    let tracks = db
        .suggestions(names, seen.ids.clone(), move |t| {
            provider.as_deref().is_none_or(|id| t.provider == id) && queue::available(&registry)(t)
        })
        .await?;
    if artists.is_empty() {
        artists = artists_for(tracks.iter().map(artists::primary));
    }
    let mut picks = select(tracks, &seen, &artists, &providers);
    if !online
        || artists.is_empty()
        || picks.len() == BATCH && relevance(&picks[BATCH - 1], &artists) == ARTISTS
    {
        return Ok(picks);
    }
    match search::fetch(&providers, &artists, &seen).await {
        Ok(found) if !found.is_empty() => {
            picks.extend(db.merge_saved(found).await?);
            Ok(select(picks, &seen, &artists, &providers))
        }
        Ok(_) => Ok(picks),
        Err(error) if picks.is_empty() => Err(error),
        Err(_) => {
            eprintln!(r#"{{"event":"smart_search_unavailable"}}"#);
            Ok(picks)
        }
    }
}
