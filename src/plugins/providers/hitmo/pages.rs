use super::Site;
use super::transport::{INVALID, field, scripts};
use reqwest::Url;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_SEARCH: usize = 200;
const MAX_PAGES: usize = 32;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pagination {
    page: usize,
    last_page: usize,
    items_per_page: usize,
    total_items: usize,
}

impl Pagination {
    fn check(&self, page: usize, received: usize) -> Result<(), String> {
        let size = self.items_per_page;
        if self.total_items == 0
            && self.page == 1
            && page == 1
            && self.last_page <= 1
            && received == 0
        {
            return Ok(());
        }
        if !(1..=200).contains(&size)
            || self.page != page
            || self.last_page != self.total_items.div_ceil(size).max(1)
            || self.last_page < page
            || received != self.total_items.saturating_sub((page - 1) * size).min(size)
        {
            return Err(INVALID.into());
        }
        Ok(())
    }
}

pub(super) struct Pages<T> {
    rows: Vec<T>,
    info: Pagination,
    scripts: Vec<String>,
}

impl<T: DeserializeOwned> Pages<T> {
    pub(super) fn first(data: &str, key: &str) -> Result<Self, String> {
        let rows: Vec<T> = field(data, key)?;
        let info: Pagination = if key == r#""items":"# {
            field(data, r#""paginationInfo":"#)?
        } else {
            field(data, r#""pagination":"#)?
        };
        info.check(1, rows.len())?;
        Ok(Self {
            rows,
            scripts: if info.last_page > 1 {
                scripts(data)
            } else {
                Vec::new()
            },
            info,
        })
    }

    pub(super) async fn complete(
        mut self,
        site: &Site,
        path: &str,
        name: &str,
        id: u64,
    ) -> Result<Vec<T>, String> {
        let url = site.url(path);
        self.extend(site, &url, name, json!({"id": id}), self.info.total_items)
            .await?;
        Ok(self.rows)
    }

    async fn extend(
        &mut self,
        site: &Site,
        url: &Url,
        name: &str,
        mut params: Value,
        end: usize,
    ) -> Result<(), String> {
        let end = end.min(self.info.total_items);
        if self.rows.len() >= end {
            return Ok(());
        }
        if end > MAX_PAGES * self.info.items_per_page {
            return Err("Слишком большой список Hitmo".into());
        }
        let action = site.action(&self.scripts, name).await?;
        params["limit"] = self.info.items_per_page.into();
        while self.rows.len() < end {
            let page = self.info.page + 1;
            params["page"] = page.into();
            let data = site.next(url, &action, params.clone()).await?;
            let rows: Vec<T> = field(&data, r#""items":"#)?;
            let info: Pagination = field(&data, r#""paginationInfo":"#)?;
            if info.total_items != self.info.total_items
                || info.items_per_page != self.info.items_per_page
            {
                return Err(INVALID.into());
            }
            info.check(page, rows.len())?;
            self.rows.extend(rows);
            self.info = info;
        }
        Ok(())
    }
}

pub(super) struct Search<T>(Mutex<Option<(Url, Instant, Pages<T>)>>);

impl<T> Default for Search<T> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<T: DeserializeOwned + Clone> Search<T> {
    pub(super) async fn find(
        &self,
        site: &Site,
        kind: &str,
        query: &str,
        offset: usize,
        limit: usize,
        rank: fn(&mut [T], &str),
    ) -> Result<Vec<T>, String> {
        let query = query.trim();
        if query.is_empty() || limit == 0 || offset >= MAX_SEARCH {
            return Ok(Vec::new());
        }
        if query.len() > 1024
            || query.chars().any(char::is_control)
            || query.contains("//")
            || matches!(query, "." | "..")
        {
            return Err("Недопустимый поисковый запрос Hitmo".into());
        }
        let query = query.to_lowercase();
        let mut url = site.url("/search");
        url.path_segments_mut().map_err(|_| INVALID)?.push(&query);
        url.query_pairs_mut().append_pair("type", kind);
        let cached = self.0.lock().map_err(|_| INVALID)?.take();
        let mut pages = match cached {
            Some((key, created, pages))
                if offset > 0 && key == url && created.elapsed() < Duration::from_secs(300) =>
            {
                pages
            }
            _ => {
                let Some(data) = site.page(url.clone()).await? else {
                    return Ok(Vec::new());
                };
                let key = if kind == "tracks" {
                    r#""items":"#
                } else {
                    r#""list":"#
                };
                let mut first = Pages::first(&data, key)?;
                rank(&mut first.rows, &query);
                first
            }
        };
        let end = offset.saturating_add(limit).min(MAX_SEARCH);
        let action = match kind {
            "artists" => "getSearchArtistList",
            "albums" => "getSearchAlbumList",
            _ => "getSearchTrackList",
        };
        pages
            .extend(site, &url, action, json!({"query":query}), end)
            .await?;
        let rows = pages
            .rows
            .get(offset..pages.rows.len().min(end))
            .unwrap_or_default()
            .to_vec();
        if end <= pages.info.total_items && end < MAX_SEARCH {
            *self.0.lock().map_err(|_| INVALID)? = Some((url, Instant::now(), pages));
        }
        Ok(rows)
    }
}
