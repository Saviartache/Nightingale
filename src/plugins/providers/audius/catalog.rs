use super::{API, Client, INVALID, Track, UNAVAILABLE, Url, bookmark, valid_path, web};
use serde::Deserialize;

const BAD_DATA: &str = "Некорректный ответ каталога Audius";
const NODE: &str = "https://creatornode.audius.co/content/";

#[derive(Deserialize)]
struct Response<T> {
    data: T,
}

#[derive(Deserialize)]
struct Song {
    id: String,
    title: String,
    user: Artist,
    permalink: String,
    duration: u64,
    album_backlink: Option<Album>,
    cover_art_sizes: Option<String>,
    is_available: bool,
    is_stream_gated: bool,
    is_streamable: bool,
    #[serde(default)]
    is_unlisted: bool,
    #[serde(default)]
    is_delete: bool,
    #[serde(default)]
    is_scheduled_release: bool,
}

#[derive(Deserialize)]
struct Artist {
    name: String,
}

#[derive(Deserialize)]
struct Album {
    playlist_name: String,
}

#[derive(Deserialize)]
struct Playlist {
    permalink: String,
    track_count: usize,
    tracks: Vec<Song>,
    is_stream_gated: bool,
    is_delete: bool,
    is_private: bool,
}

fn cover_id(cid: &str) -> bool {
    (20..=96).contains(&cid.len()) && cid.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub(super) fn artwork(url: &Url) -> bool {
    url.as_str()
        .strip_prefix(NODE)
        .and_then(|s| s.strip_suffix("/480x480.jpg"))
        .is_some_and(cover_id)
}

fn canonical(path: &str) -> Option<String> {
    if path.len() > 1024 || !path.starts_with('/') || path.chars().any(char::is_control) {
        return None;
    }
    let url = Url::parse(&format!("https://audius.co{path}")).ok()?;
    (!path.contains(['?', '#', '\\'])).then(|| url.path().to_owned())
}

fn text(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 1024 && !value.chars().any(char::is_control)
}

impl Song {
    fn track(self) -> Option<Track> {
        if !self.is_available
            || !self.is_streamable
            || self.is_stream_gated
            || self.is_unlisted
            || self.is_delete
            || self.is_scheduled_release
            || !text(&self.title)
            || !text(&self.user.name)
            || !(1..=86400).contains(&self.duration)
        {
            return None;
        }
        let path = canonical(&self.permalink)?;
        if !valid_path(&path, false) {
            return None;
        }
        Some(Track {
            title: self.title,
            artist: self.user.name,
            duration_ms: self.duration * 1000,
            album: self
                .album_backlink
                .map(|album| album.playlist_name)
                .filter(|s| text(s))
                .unwrap_or_default(),
            artwork: self
                .cover_art_sizes
                .filter(|id| cover_id(id))
                .map(|id| format!("{NODE}{id}/480x480.jpg")),
            format: "mp3".into(),
            ..bookmark(&path)
        })
    }
}

pub(super) fn metadata(raw: &str, path: &str, key: &str) -> Result<Track, String> {
    let Response { data }: Response<Song> = serde_json::from_str(raw).map_err(|_| BAD_DATA)?;
    if data.id != key {
        return Err(BAD_DATA.into());
    }
    data.track()
        .filter(|t| t.source_id == path)
        .ok_or_else(|| UNAVAILABLE.to_owned())
}

pub(super) async fn read(client: &Client, path: &str, key: &str) -> Result<Track, String> {
    let request = client.get(format!("{API}/tracks/{key}"));
    let raw = web::fetch(request, "Audius", 512 * 1024).await?;
    metadata(&raw, path, key)
}

pub(super) fn tracks(raw: &str, limit: usize) -> Result<Vec<Track>, String> {
    let Response { data }: Response<Vec<Row>> = serde_json::from_str(raw).map_err(|_| BAD_DATA)?;
    let mut songs = Vec::with_capacity(data.len().min(limit));
    let mut malformed = 0;
    for row in data {
        if songs.len() == limit {
            break;
        }
        match row {
            Row::Song(song) => songs.extend(song.track()),
            Row::Invalid(_) => malformed += 1,
        }
    }
    if songs.is_empty() && malformed != 0 {
        return Err(BAD_DATA.into());
    }
    Ok(songs)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Row {
    Song(Song),
    Invalid(serde::de::IgnoredAny),
}

pub(super) async fn list(
    client: &Client,
    query: Option<String>,
    offset: usize,
    limit: usize,
) -> Result<Vec<Track>, String> {
    if offset >= 200 || limit == 0 {
        return Ok(Vec::new());
    }
    let limit = limit.min(200 - offset);
    let mut url = Url::parse(&format!("{API}/tracks/trending")).expect("static URL");
    if let Some(query) = query {
        let query = query.trim();
        if !text(query) || query.contains("//") || Url::parse(query).is_ok() {
            return Err("Недопустимый поисковый запрос Audius".into());
        }
        url.set_path("/v1/tracks/search");
        url.query_pairs_mut().append_pair("query", query);
    }
    url.query_pairs_mut()
        .append_pair("limit", &limit.to_string())
        .append_pair("offset", &offset.to_string());
    let raw = web::fetch(client.get(url), "Audius", 4 * 1024 * 1024).await?;
    tracks(&raw, limit)
}

pub(super) async fn playlist(client: &Client, path: String) -> Result<Vec<Track>, String> {
    if !valid_path(&path, true) {
        return Err(INVALID.into());
    }
    let (artist, tail) = path[1..].split_once('/').ok_or(INVALID)?;
    let (_, name) = tail.split_once('/').ok_or(INVALID)?;
    let request = client.get(format!("{API}/playlists/by_permalink/{artist}/{name}"));
    let raw = web::fetch(request, "Audius", 8 * 1024 * 1024).await?;
    tokio::task::spawn_blocking(move || collection(&raw, &path))
        .await
        .map_err(|_| BAD_DATA)?
}

pub(super) fn collection(raw: &str, path: &str) -> Result<Vec<Track>, String> {
    let Response { data }: Response<[Playlist; 1]> =
        serde_json::from_str(raw).map_err(|_| BAD_DATA)?;
    let [list] = data;
    if list.is_private
        || list.is_delete
        || list.is_stream_gated
        || canonical(&list.permalink).as_deref() != Some(path)
    {
        return Err(UNAVAILABLE.into());
    }
    if list.track_count != list.tracks.len() || list.track_count > 500 {
        return Err("Не удалось получить плейлист Audius целиком (до 500 треков)".into());
    }
    Ok(list.tracks.into_iter().filter_map(Song::track).collect())
}
