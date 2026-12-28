use super::{api::Api, catalog, links};
use crate::plugins::providers::{CatalogItem, CatalogKind, CatalogPage};
use reqwest::Url;
use serde_json::Value;
use std::collections::HashSet;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/yandex/browse.rs"]
mod tests;

const INVALID: &str = "Яндекс Музыка вернула неполные данные каталога";
const PAGE_SIZE: usize = 100;
const MAX_RELEASES: usize = 1_000;

pub(super) fn from_url(url: &Url) -> Option<CatalogItem> {
    if !links::music_url(url) {
        return None;
    }
    let path = url.path().trim_end_matches('/');
    let (kind, id) = if let Some(id) = path.strip_prefix("/artist/") {
        (
            CatalogKind::Artist,
            id.strip_suffix("/albums").unwrap_or(id),
        )
    } else {
        (CatalogKind::Album, path.strip_prefix("/album/")?)
    };
    links::valid_id(id).then(|| CatalogItem {
        kind,
        id: id.into(),
        title: String::new(),
        subtitle: String::new(),
        year: None,
    })
}

pub(super) async fn search(
    api: &Api,
    kind: CatalogKind,
    query: &str,
    offset: usize,
    limit: usize,
) -> Result<Vec<CatalogItem>, String> {
    match kind {
        CatalogKind::Artist => {
            catalog::search_by(api, query, offset, limit, "artist", artist_item).await
        }
        CatalogKind::Album => {
            catalog::search_by(api, query, offset, limit, "album", album_item).await
        }
    }
}

fn artist_item(data: &Value) -> Option<CatalogItem> {
    Some(CatalogItem {
        kind: CatalogKind::Artist,
        id: catalog::identifier(&data["id"])?,
        title: catalog::text(&data["name"])?.into(),
        subtitle: catalog::text(&data["genres"][0]).unwrap_or_default().into(),
        year: None,
    })
}

fn album_item(data: &Value) -> Option<CatalogItem> {
    let mut subtitle = catalog::artists(data)?;
    let year = data["year"]
        .as_u64()
        .filter(|n| (1..=9999).contains(n))
        .map(|n| n as u16);
    if let Some(year) = year {
        if !subtitle.is_empty() {
            subtitle.push_str(" · ");
        }
        subtitle.push_str(&year.to_string());
    }
    Some(CatalogItem {
        kind: CatalogKind::Album,
        id: catalog::identifier(&data["id"])?,
        title: catalog::text(&data["title"])?.into(),
        subtitle,
        year,
    })
}

pub(super) async fn browse(api: &Api, item: CatalogItem) -> Result<CatalogPage, String> {
    if !links::valid_id(&item.id) {
        return Err("Неверный идентификатор каталога Яндекс Музыки".into());
    }
    let id = &item.id;
    match item.kind {
        CatalogKind::Artist => {
            let path = format!("/artists/{id}/brief-info");
            let (info, items) = tokio::try_join!(api.get(&path, &[]), discography(api, id))?;
            artist_page(&info, id, items)
        }
        CatalogKind::Album => {
            let data = api.get(&format!("/albums/{id}/with-tracks"), &[]).await?;
            album_page(&data, id)
        }
    }
}

fn artist_page(data: &Value, id: &str, items: Vec<CatalogItem>) -> Result<CatalogPage, String> {
    let artist = artist_item(&data["artist"])
        .filter(|a| a.id == id)
        .ok_or(INVALID)?;
    let tracks = data["popularTracks"]
        .as_array()
        .into_iter()
        .flatten()
        .take(20)
        .filter_map(catalog::parse)
        .collect();
    Ok(CatalogPage {
        title: artist.title,
        subtitle: artist.subtitle,
        items,
        tracks,
    })
}

async fn discography(api: &Api, id: &str) -> Result<Vec<CatalogItem>, String> {
    let path = format!("/artists/{id}/direct-albums");
    let size = PAGE_SIZE.to_string();
    let mut list = Discography::default();
    for page in 0..MAX_RELEASES.div_ceil(PAGE_SIZE) {
        let params = [
            ("sort-by", "year"),
            ("page", &page.to_string()),
            ("page-size", &size),
        ];
        let data = api.get(&path, &params).await?;
        if list.append(&data, page, id)? {
            return Ok(list.albums);
        }
    }
    Err(INVALID.into())
}

#[derive(Default)]
struct Discography {
    albums: Vec<CatalogItem>,
    ids: HashSet<String>,
    total: Option<usize>,
}

impl Discography {
    fn append(&mut self, data: &Value, page: usize, id: &str) -> Result<bool, String> {
        let pager = &data["pager"];
        let rows = data["albums"].as_array().ok_or(INVALID)?;
        let total = pager["total"].as_u64().ok_or(INVALID)?;
        if total > MAX_RELEASES as u64 {
            return Err("У исполнителя больше 1000 релизов в Яндекс Музыке".into());
        }
        let total = total as usize;
        if pager["page"] != page
            || pager["perPage"] != PAGE_SIZE.min(total)
            || self.total.is_some_and(|n| n != total)
            || self.albums.len() != page * PAGE_SIZE
            || rows.len() != total.saturating_sub(self.albums.len()).min(PAGE_SIZE)
        {
            return Err(INVALID.into());
        }
        self.total = Some(total);
        for row in rows {
            let album = album_item(row).ok_or(INVALID)?;
            if !contains_id(&row["artists"], id) || !self.ids.insert(album.id.clone()) {
                return Err(INVALID.into());
            }
            self.albums.push(album);
        }
        Ok(self.albums.len() == total)
    }
}

fn contains_id(values: &Value, id: &str) -> bool {
    values.as_array().is_some_and(|rows| {
        rows.iter()
            .any(|row| catalog::identifier(&row["id"]).as_deref() == Some(id))
    })
}

fn album_page(data: &Value, id: &str) -> Result<CatalogPage, String> {
    let album = album_item(data).filter(|a| a.id == id).ok_or(INVALID)?;
    let count = data["trackCount"].as_u64().ok_or(INVALID)?;
    if count > 500 {
        return Err("В альбоме Яндекс Музыки больше 500 треков".into());
    }
    let mut tracks = Vec::with_capacity(count as usize);
    for disc in data["volumes"].as_array().ok_or(INVALID)? {
        for row in disc.as_array().ok_or(INVALID)? {
            if tracks.len() == count as usize || !contains_id(&row["albums"], id) {
                return Err(INVALID.into());
            }
            let mut track =
                catalog::parse(row).ok_or("Не все треки альбома доступны в Яндекс Музыке")?;
            track.album.clone_from(&album.title);
            tracks.push(track);
        }
    }
    if tracks.is_empty() || count as usize != tracks.len() {
        return Err(INVALID.into());
    }
    Ok(CatalogPage {
        title: album.title,
        subtitle: album.subtitle,
        tracks,
        ..Default::default()
    })
}
