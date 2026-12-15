use super::{INVALID, Site, Track, Url, tracks};
use crate::plugins::providers::registry::parse_url;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SIZE: usize = 20;
const MAX: usize = 200;

pub(super) fn valid(query: &str, offset: usize, limit: usize) -> Result<bool, String> {
    if query.is_empty() || offset >= MAX || limit == 0 {
        return Ok(false);
    }
    if query.len() > 1024
        || query.chars().any(char::is_control)
        || query.contains("//")
        || Url::parse(query).is_ok()
    {
        return Err("Недопустимый поисковый запрос".into());
    }
    Ok(true)
}

// Nightingale requests ten results at a time, the site serves twenty.
#[derive(Default)]
pub(super) struct Cache(Mutex<Option<Arc<Page>>>);

struct Page {
    query: String,
    number: usize,
    created: Instant,
    items: Vec<Track>,
    more: bool,
}

impl Site {
    pub(super) async fn search(
        &self,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Track>, String> {
        if let Some(url) = parse_url(query)
            && let Some(track) = self.track_link(&url)
        {
            return Ok(if offset == 0 && limit > 0 {
                vec![track]
            } else {
                Vec::new()
            });
        }
        if !valid(query, offset, limit)? {
            return Ok(Vec::new());
        }
        let end = offset.saturating_add(limit).min(MAX);
        let mut result = Vec::with_capacity(end - offset);
        for index in offset / SIZE..end.div_ceil(SIZE) {
            let page = self.page(query, index + 1).await?;
            let skip = offset.saturating_sub(index * SIZE);
            let count = end - offset - result.len();
            result.extend(page.items.iter().skip(skip).take(count).cloned());
            if !page.more {
                break;
            }
        }
        Ok(result)
    }

    async fn page(&self, query: &str, number: usize) -> Result<Arc<Page>, String> {
        let cache = || self.search.0.lock().map_err(|_| "Ошибка поиска Zaycev.net");
        if let Some(page) = cache()?.as_ref()
            && page.number == number
            && page.query == query
            && page.created.elapsed() < Duration::from_secs(60)
        {
            return Ok(page.clone());
        }
        let mut url = self.url("/search");
        url.query_pairs_mut()
            .append_pair("query_search", query)
            .append_pair("type", "track")
            .append_pair("tracks-page", &number.to_string());
        let state = self.state(url).await?;
        let (items, more) = results(self, &state, number)?;
        let page = Arc::new(Page {
            query: query.into(),
            number,
            created: Instant::now(),
            items,
            more,
        });
        *cache()? = Some(page.clone());
        Ok(page)
    }
}

fn results(site: &Site, state: &Value, number: usize) -> Result<(Vec<Track>, bool), String> {
    if state["search"]["popularInSearch"]
        .as_bool()
        .ok_or(INVALID)?
    {
        return Ok((Vec::new(), false));
    }
    let (key, status) = state["playlist"]["status"]
        .as_object()
        .and_then(|lists| lists.iter().find(|(k, _)| k.starts_with("search_")))
        .ok_or(INVALID)?;
    let pages = status["pagesCount"].as_u64().ok_or(INVALID)?;
    if status["page"] != number || status["limit"] != SIZE {
        return Err(INVALID.into());
    }
    let items = tracks(site, state, key)?;
    let more = (number as u64) < pages;
    if items.len() > SIZE || (more && items.len() != SIZE) {
        return Err(INVALID.into());
    }
    Ok((items, more))
}

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/zaycev/search.rs"]
mod tests;
