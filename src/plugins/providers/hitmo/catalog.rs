use super::media::Song;
use super::pages::Pages;
use super::transport::{INVALID, MISSING, field};
use super::{CatalogItem, CatalogKind, CatalogPage, Site, Track, valid_text};
use crate::plugins::providers::release;
use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub(super) struct Artist {
    #[serde(rename = "entityId")]
    id: u64,
    title: String,
}

#[derive(Clone, Deserialize)]
pub(super) struct Album {
    id: u64,
    pub(super) title: String,
    artist: Option<String>,
    release: Option<Release>,
    #[serde(rename = "artistCollection")]
    artist_collection: Option<Artist>,
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Clone, Deserialize)]
struct Release {
    artist: Option<String>,
    date: Option<String>,
}

#[derive(Deserialize)]
struct Source {
    id: u64,
    entity: String,
}

// Hitmo can put a partial name before an exact artist. Rank before slicing into UI pages.
pub(super) fn rank(rows: &mut [Album], query: &str) {
    rows.sort_by_cached_key(|row| row.title.trim().to_lowercase() != query);
}

impl Album {
    pub(super) fn item(&self, kind: CatalogKind) -> Result<CatalogItem, String> {
        let expected = match kind {
            CatalogKind::Artist => "artists",
            CatalogKind::Album => "albums",
        };
        if self.id == 0
            || !valid_text(&self.title)
            || self.kind.as_deref().is_some_and(|s| s != expected)
        {
            return Err(INVALID.into());
        }
        let issue = self.release.as_ref();
        let artist = self
            .artist
            .as_deref()
            .or_else(|| issue?.artist.as_deref())
            .filter(|s| valid_text(s));
        let year = issue
            .and_then(|r| r.date.as_deref())
            .and_then(release::date)
            .map(|(year, ..)| year);
        Ok(CatalogItem {
            id: self.id.to_string(),
            title: self.title.clone(),
            subtitle: [artist.map(str::to_owned), year.map(|y| y.to_string())]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · "),
            year,
            kind,
        })
    }
}

impl Site {
    pub(super) async fn search_items(
        &self,
        kind: CatalogKind,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<CatalogItem>, String> {
        let key = match kind {
            CatalogKind::Artist => "artists",
            CatalogKind::Album => "albums",
        };
        self.items
            .find(self, key, query, offset, limit, rank)
            .await?
            .iter()
            .map(|row| row.item(kind))
            .collect()
    }

    async fn search_songs(
        &self,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Song>, String> {
        self.songs
            .find(self, "tracks", query, offset, limit, |_, _| {})
            .await
    }

    pub(super) async fn search_tracks(
        &self,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Track>, String> {
        self.search_songs(query, offset, limit)
            .await?
            .into_iter()
            .map(|song| self.track(song, None))
            .collect()
    }

    pub(super) async fn discover(
        &self,
        artist: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Track>, String> {
        let songs = self.search_songs(artist, offset, limit).await?;
        let mut rows = Vec::with_capacity(songs.len());
        for song in songs {
            rows.push(self.dated_track(song)?);
        }
        Ok(release::newest_first(rows))
    }

    pub(super) fn dated_track(&self, song: Song) -> Result<release::DatedTrack, String> {
        let date = song
            .albums_list
            .first()
            .and_then(|a| a.release.as_ref()?.date.as_deref())
            .and_then(release::date);
        Ok((date, self.track(song, None)?))
    }

    pub(super) async fn top(&self) -> Result<Vec<Track>, String> {
        let data = self.page(self.url("/top")).await?.ok_or(MISSING)?;
        let songs: Vec<Song> = field(&data, r#""items":"#)?;
        songs
            .into_iter()
            .take(30)
            .map(|s| self.track(s, None))
            .collect()
    }

    pub(super) async fn artist(&self, id: u64, fallback: String) -> Result<CatalogPage, String> {
        let albums = self.page(self.url(&format!("/artists/{id}/albums")));
        let tracks = self.page(self.url(&format!("/artists/{id}/tracks")));
        let (albums, tracks) = tokio::try_join!(albums, tracks)?;
        let albums = match albums {
            Some(data) => self.discography(id, &data).await?,
            None => Vec::new(),
        };
        let songs = match tracks {
            Some(data) => {
                verify(&data, "artist", id)?;
                field::<Vec<Song>>(&data, r#""tracks":"#)?
            }
            None => Vec::new(),
        };
        if albums.is_empty() && songs.is_empty() {
            return Err(MISSING.into());
        }
        let title = albums
            .iter()
            .filter_map(|a| a.artist_collection.as_ref())
            .chain(songs.iter().filter_map(|s| s.artist_collection.as_ref()))
            .find(|a| a.id == id && valid_text(&a.title))
            .map(|a| a.title.clone())
            .unwrap_or(fallback);
        Ok(CatalogPage {
            title: if title.is_empty() {
                format!("Hitmo · {id}")
            } else {
                title
            },
            items: albums
                .iter()
                .map(|a| a.item(CatalogKind::Album))
                .collect::<Result<_, _>>()?,
            tracks: songs
                .into_iter()
                .map(|s| self.track(s, None))
                .collect::<Result<_, _>>()?,
            ..Default::default()
        })
    }

    pub(super) async fn discography(&self, id: u64, data: &str) -> Result<Vec<Album>, String> {
        if field::<u64>(data, r#""artistId":"#)? != id {
            return Err(INVALID.into());
        }
        let path = format!("/artists/{id}/albums");
        Pages::first(data, r#""list":"#)?
            .complete(self, &path, "getArtistItemAllReleaseList", id)
            .await
    }

    pub(super) async fn album(&self, id: u64, item: CatalogItem) -> Result<CatalogPage, String> {
        let url = self.url(&format!("/album/{id}"));
        let data = self.page(url).await?.ok_or(MISSING)?;
        let selected = (valid_text(&item.title)
            && (item.subtitle.is_empty() || valid_text(&item.subtitle)))
        .then_some(item);
        self.album_data(id, &data, selected).await
    }

    pub(super) async fn album_data(
        &self,
        id: u64,
        data: &str,
        selected: Option<CatalogItem>,
    ) -> Result<CatalogPage, String> {
        verify(data, "album", id)?;
        let path = format!("/album/{id}");
        let songs = Pages::<Song>::first(data, r#""tracks":"#)?
            .complete(self, &path, "getAlbumTrackList", id)
            .await?;
        if songs.is_empty() {
            return Err(INVALID.into());
        }
        // Hitmo omits singles from albumsList, even when the song lists other releases.
        let album = songs
            .iter()
            .flat_map(|song| &song.albums_list)
            .find(|album| album.id == id)
            .map(|album| album.item(CatalogKind::Album))
            .transpose()?
            .or(selected);
        let (title, subtitle) = match album {
            Some(item) => (item.title, item.subtitle),
            None => self.linked_album(data, &path)?,
        };
        let tracks = songs
            .into_iter()
            .map(|song| self.track(song, Some(&title)))
            .collect::<Result<_, _>>()?;
        Ok(CatalogPage {
            title,
            subtitle,
            tracks,
            ..Default::default()
        })
    }

    fn linked_album(&self, data: &str, path: &str) -> Result<(String, String), String> {
        let url = self.url(path);
        let album = data
            .split(r#""__html":"#)
            .skip(1)
            .filter_map(|value| {
                let mut decoder = serde_json::Deserializer::from_str(value);
                let json = String::deserialize(&mut decoder).ok()?;
                serde_json::from_str::<serde_json::Value>(&json).ok()
            })
            .find(|album| {
                album["@type"] == "MusicAlbum"
                    && album["url"].as_str().is_some_and(|link| {
                        link == url.as_str() || link.strip_prefix(super::BASE) == Some(path)
                    })
            })
            .ok_or(INVALID)?;
        let title = album["name"]
            .as_str()
            .filter(|s| valid_text(s))
            .ok_or(INVALID)?;
        let artist = album["byArtist"]["name"].as_str().filter(|s| valid_text(s));
        Ok((title.to_owned(), artist.unwrap_or_default().to_owned()))
    }
}

pub(super) fn verify(data: &str, entity: &str, id: u64) -> Result<(), String> {
    let source: Source = field(data, r#""source":"#)?;
    if source.entity != entity || source.id != id {
        return Err(INVALID.into());
    }
    Ok(())
}
