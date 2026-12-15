use super::media::Song;
use super::pages::Pages;
use super::transport::{INVALID, MISSING, field};
use super::{CatalogItem, CatalogKind, CatalogPage, Site, Track, valid_text};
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
    fn item(&self, kind: CatalogKind) -> Result<CatalogItem, String> {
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
        let release = self.release.as_ref();
        let artist = self
            .artist
            .as_deref()
            .or_else(|| release?.artist.as_deref())
            .filter(|s| valid_text(s));
        let year = release
            .and_then(|r| r.date.as_deref())
            .and_then(|date| date.get(..4))
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()));
        Ok(CatalogItem {
            id: self.id.to_string(),
            title: self.title.clone(),
            subtitle: [artist, year]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · "),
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

    pub(super) async fn search_tracks(
        &self,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Track>, String> {
        self.songs
            .find(self, "tracks", query, offset, limit, |_, _| {})
            .await?
            .into_iter()
            .map(|song| self.track(song, None))
            .collect()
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

    async fn discography(&self, id: u64, data: &str) -> Result<Vec<Album>, String> {
        if field::<u64>(data, r#""artistId":"#)? != id {
            return Err(INVALID.into());
        }
        let path = format!("/artists/{id}/albums");
        Pages::first(data, r#""list":"#)?
            .complete(self, &path, "getArtistItemAllReleaseList", id)
            .await
    }

    pub(super) async fn album_data(&self, id: u64, data: &str) -> Result<CatalogPage, String> {
        verify(data, "album", id)?;
        let path = format!("/album/{id}");
        let songs = Pages::<Song>::first(data, r#""tracks":"#)?
            .complete(self, &path, "getAlbumTrackList", id)
            .await?;
        let album = songs
            .iter()
            .flat_map(|song| &song.albums_list)
            .find(|album| album.id == id)
            .ok_or(INVALID)?
            .item(CatalogKind::Album)?;
        let tracks = songs
            .into_iter()
            .map(|song| self.track(song, Some(&album.title)))
            .collect::<Result<_, _>>()?;
        Ok(CatalogPage {
            title: album.title,
            subtitle: album.subtitle,
            tracks,
            ..Default::default()
        })
    }
}

fn verify(data: &str, entity: &str, id: u64) -> Result<(), String> {
    let source: Source = field(data, r#""source":"#)?;
    if source.entity != entity || source.id != id {
        return Err(INVALID.into());
    }
    Ok(())
}
