use super::super::{CatalogItem, CatalogKind, CatalogPage, sound::label};
use super::{Entities, INCOMPLETE, Page, SEARCH_SIZE, Url, links, lookup};
use crate::plugins::providers::release;

impl Entities {
    fn artist(&self, urn: &str) -> Option<CatalogItem> {
        let user = lookup(&self.users, urn).ok()?;
        let url = Url::parse(user.permalink_url.as_deref()?).ok()?;
        let id = links::path(&url).filter(|id| links::profile(id))?;
        (user.urn.as_deref() == Some(urn) && urn.starts_with("soundcloud:users:")).then_some(
            CatalogItem {
                kind: CatalogKind::Artist,
                id: id.into(),
                title: label(user.username.as_deref()?)?.into(),
                subtitle: String::new(),
                year: None,
            },
        )
    }

    fn album(&self, urn: &str) -> Option<CatalogItem> {
        let set = lookup(&self.playlists, urn).ok()?;
        let url = Url::parse(&set.permalink_url).ok()?;
        let id = links::path(&url).filter(|id| links::playlist(id))?;
        if set.kind != "playlist" || !set.public || set.sharing != "public" || set.urn != urn {
            return None;
        }
        let owner = lookup(&self.users, set.user.as_deref()?).ok()?;
        let mut subtitle = label(owner.username.as_deref()?)?.to_owned();
        let year = set
            .release_date
            .as_deref()
            .and_then(release::date)
            .map(|(year, ..)| year);
        if let Some(year) = year {
            subtitle.push_str(" · ");
            subtitle.push_str(&year.to_string());
        }
        Some(CatalogItem {
            kind: CatalogKind::Album,
            id: id.into(),
            title: label(set.title.as_deref()?)?.into(),
            subtitle,
            year,
        })
    }
}

impl Page {
    pub(in super::super) fn items(
        &self,
        key: &str,
        kind: CatalogKind,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<CatalogItem>, String> {
        let data = &self.initial_store_state.entities;
        let results = lookup(&data.search_results_collections, key)?;
        Ok(results
            .collection
            .iter()
            .take(SEARCH_SIZE)
            .skip(offset)
            .take(limit)
            .filter_map(|hit| match (kind, hit.schema.as_str()) {
                (CatalogKind::Artist, "user") => data.artist(&hit.id),
                (CatalogKind::Album, "playlist") => data.album(&hit.id),
                _ => None,
            })
            .collect())
    }

    pub(in super::super) fn artist(&self, id: &str) -> Result<CatalogPage, String> {
        let data = &self.initial_store_state.entities;
        let urn = self.user_urn.as_deref().ok_or(INCOMPLETE)?;
        let artist = data.artist(urn).filter(|a| a.id == id).ok_or(INCOMPLETE)?;
        let albums = data
            .albums_collections
            .get(urn)
            .and_then(|r| r.data.as_ref());
        let tracks = data
            .tracks_collections
            .get(urn)
            .and_then(|r| r.data.as_ref());
        Ok(CatalogPage {
            title: artist.title,
            subtitle: String::new(),
            items: albums
                .into_iter()
                .flat_map(|list| &list.collection)
                .filter_map(|key| data.album(key))
                .collect(),
            tracks: tracks
                .into_iter()
                .flat_map(|list| &list.collection)
                .filter_map(|key| data.listed(key))
                .collect(),
        })
    }

    pub(in super::super) fn album(&self, id: &str) -> Result<CatalogPage, String> {
        let urn = self.playlist_urn.as_deref().ok_or(INCOMPLETE)?;
        let album = self
            .initial_store_state
            .entities
            .album(urn)
            .ok_or(INCOMPLETE)?;
        Ok(CatalogPage {
            title: album.title,
            subtitle: album.subtitle,
            items: Vec::new(),
            tracks: self.playlist(id)?,
        })
    }
}
