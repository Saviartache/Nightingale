use super::{CatalogItem, CatalogKind, CatalogPage, Site, catalog::text, tracks};
use crate::core::Track;
use futures::{StreamExt, stream};
use serde_json::Value;
use std::collections::HashSet;

const SIZE: usize = 10;
const MAX_PAGES: u64 = 50;
const INVALID: &str = "Zaycev.net вернул неполные данные исполнителя";

impl Site {
    pub(super) async fn artists(
        &self,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<CatalogItem>, String> {
        let end = offset.saturating_add(limit).min(200);
        if offset >= end {
            return Ok(Vec::new());
        }
        let mut results = Vec::new();
        for index in offset / SIZE..end.div_ceil(SIZE) {
            let page = index + 1;
            let mut url = self.url("/search");
            url.query_pairs_mut()
                .append_pair("query_search", query)
                .append_pair("type", "artist")
                .append_pair("artists-page", &page.to_string());
            let state = self.state(url).await?;
            let (ids, more) = search_results(&state, page)?;
            let skip = offset.saturating_sub(index * SIZE);
            for value in ids.iter().skip(skip).take(end - offset - results.len()) {
                let id = value.as_u64().filter(|n| *n > 0).ok_or(INVALID)?;
                results.push(item(&state, id.to_string())?);
            }
            if !more {
                break;
            }
        }
        Ok(results)
    }

    pub(super) async fn artist(&self, id: u64) -> Result<CatalogPage, String> {
        let url = self.url(&format!("/artist/{id}.shtml"));
        let first = self.state(url.clone()).await?;
        let header = item(&first, id.to_string())?;
        if first["artist"]["currentArtist"] != header.id {
            return Err(INVALID.into());
        }
        let mut main = Section::first(self, &first, format!("artist_{id}-popularity"))?;
        let mut feats = Section::first(self, &first, format!("artist-feat_{id}-popularity"))?;
        drop(first);

        let (songs, joint) = (main.pages, feats.pages);
        let mut next = stream::iter(2..=songs.max(joint))
            .map(|page| {
                let mut url = url.clone();
                for (key, pages) in [("tracks-page", songs), ("feats-page", joint)] {
                    if page <= pages {
                        url.query_pairs_mut().append_pair(key, &page.to_string());
                    }
                }
                self.state(url)
            })
            .buffered(2);
        let mut page = 1;
        while let Some(state) = next.next().await {
            page += 1;
            let state = state?;
            main.append(self, &state, page)?;
            feats.append(self, &state, page)?;
        }
        Ok(finish(header, main, feats))
    }
}

fn search_results(state: &Value, page: usize) -> Result<(&[Value], bool), String> {
    // The site substitutes popular artists for empty and out-of-range searches.
    if state["search"]["popularInSearch"]
        .as_bool()
        .ok_or(INVALID)?
    {
        return Ok((&[], false));
    }
    let search = &state["artist"]["onPage"]["search"];
    let data = &search["relatedMetadata"];
    let ids = data["list"].as_array().ok_or(INVALID)?;
    let pages = data["pagesCount"].as_u64().ok_or(INVALID)?;
    if search["limit"] != SIZE || data["page"] != page || ids.len() > SIZE {
        return Err(INVALID.into());
    }
    Ok((ids, (page as u64) < pages))
}

fn item(state: &Value, id: String) -> Result<CatalogItem, String> {
    let info = &state["artist"]["info"][&id];
    Ok(CatalogItem {
        kind: CatalogKind::Artist,
        id,
        title: text(&info["name"]).ok_or(INVALID)?.into(),
        subtitle: text(&info["genres"][0]["name"]).unwrap_or_default().into(),
        year: None,
    })
}

struct Section {
    key: String,
    pages: u64,
    tracks: Vec<Track>,
}

impl Section {
    fn first(site: &Site, state: &Value, key: String) -> Result<Self, String> {
        let pages = state["playlist"]["status"][&key]["pagesCount"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or(INVALID)?;
        if pages > MAX_PAGES {
            return Err("Слишком много страниц у исполнителя на Zaycev.net".into());
        }
        let mut section = Self {
            key,
            pages,
            tracks: Vec::new(),
        };
        section.append(site, state, 1)?;
        Ok(section)
    }

    fn append(&mut self, site: &Site, state: &Value, page: u64) -> Result<(), String> {
        if page > self.pages {
            return Ok(());
        }
        let status = &state["playlist"]["status"][&self.key];
        let ids = state["playlist"]["trackIds"][&self.key]
            .as_array()
            .ok_or(INVALID)?;
        if status["page"] != page
            || status["pagesCount"] != self.pages
            || ids.len() > SIZE
            || (page < self.pages && ids.len() < SIZE)
            || (page > 1 && ids.is_empty())
        {
            return Err(INVALID.into());
        }
        if !ids.is_empty() {
            self.tracks.extend(tracks(site, state, &self.key)?);
        }
        Ok(())
    }
}

fn finish(header: CatalogItem, main: Section, feats: Section) -> CatalogPage {
    let mut tracks = main.tracks;
    tracks.extend(feats.tracks);
    let mut seen = HashSet::with_capacity(tracks.len());
    tracks.retain(|track| seen.insert(track.source_id.clone()));
    CatalogPage {
        title: header.title,
        subtitle: header.subtitle,
        tracks,
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/zaycev/artists.rs"]
mod tests;
