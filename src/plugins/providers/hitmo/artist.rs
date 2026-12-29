use super::catalog::{Album, verify};
use super::media::Song;
use super::pages::Pages;
use super::transport::MISSING;
use super::{ArtistTracks, CatalogItem, CatalogKind, Site, Track, identifier};
use futures::{StreamExt, stream};
use std::collections::HashSet;
use std::time::Duration;

const PARALLEL: usize = 4;
const ATTEMPTS: u64 = 3;

impl Site {
    /// The site's track list misses songs of some releases, so both sources are combined.
    pub(super) async fn artist_tracks(&self, id: u64) -> Result<ArtistTracks, String> {
        let (releases, songs) = tokio::try_join!(self.releases(id), self.track_list(id))?;
        if releases.is_empty() && songs.is_empty() {
            return Err(MISSING.into());
        }
        let mut found = Recordings::new(releases.iter().map(|item| item.title.as_str()));
        let mut skipped = 0;
        let mut albums = stream::iter(releases)
            .map(|item| self.release(item))
            .buffered(PARALLEL);
        while let Some(tracks) = albums.next().await {
            match tracks {
                Some(tracks) => found.extend(tracks),
                None => skipped += 1,
            }
        }
        for song in songs {
            found.extend([self.track(song, None)?]);
        }
        Ok(ArtistTracks {
            tracks: found.tracks,
            skipped,
        })
    }

    async fn releases(&self, id: u64) -> Result<Vec<CatalogItem>, String> {
        let url = self.url(&format!("/artists/{id}/albums"));
        let Some(data) = self.page(url).await? else {
            return Ok(Vec::new());
        };
        let albums: Vec<Album> = self.discography(id, &data).await?;
        albums.iter().map(|a| a.item(CatalogKind::Album)).collect()
    }

    async fn track_list(&self, id: u64) -> Result<Vec<Song>, String> {
        let path = format!("/artists/{id}/tracks");
        let Some(data) = self.page(self.url(&path)).await? else {
            return Ok(Vec::new());
        };
        verify(&data, "artist", id)?;
        Pages::first(&data, r#""tracks":"#)?
            .complete(self, &path, "getArtistTrackList", id)
            .await
    }

    async fn release(&self, item: CatalogItem) -> Option<Vec<Track>> {
        let id = identifier(&item.id).ok()?;
        for attempt in 0..ATTEMPTS {
            tokio::time::sleep(Duration::from_secs(attempt)).await;
            if let Ok(page) = self.album(id, item.clone()).await {
                return Some(page.tracks);
            }
        }
        None
    }
}

/// Keeps the first copy of every recording. The same song can have several file IDs.
pub(super) struct Recordings {
    releases: HashSet<String>,
    ids: HashSet<String>,
    seen: HashSet<(String, String, u64)>,
    pub(super) tracks: Vec<Track>,
}

impl Recordings {
    pub(super) fn new<'a>(releases: impl Iterator<Item = &'a str>) -> Self {
        Self {
            releases: releases.map(|title| title.trim().to_lowercase()).collect(),
            ids: HashSet::new(),
            seen: HashSet::new(),
            tracks: Vec::new(),
        }
    }

    pub(super) fn extend(&mut self, tracks: impl IntoIterator<Item = Track>) {
        for track in tracks {
            let title = track.title.trim().to_lowercase();
            let key = (
                track.artist.trim().to_lowercase(),
                self.song(&title).to_owned(),
                track.duration_ms,
            );
            if self.ids.insert(track.id.clone()) && self.seen.insert(key) {
                self.tracks.push(track);
            }
        }
    }

    /// Hitmo appends "(2025)" or "(Release 2025)" to titles in the general track list.
    fn song<'a>(&self, title: &'a str) -> &'a str {
        let Some((song, tag)) = title.strip_suffix(')').and_then(|t| t.rsplit_once(" (")) else {
            return title;
        };
        let name = tag.trim_end_matches(|c: char| c.is_ascii_digit());
        let release = name.trim_end();
        if tag.len() - name.len() == 4 && (release.is_empty() || self.releases.contains(release)) {
            song
        } else {
            title
        }
    }
}
