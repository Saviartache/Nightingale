use super::super::{continuation, page};
use super::{lockup, video};
use crate::core::Track;
use reqwest::{Client, Url};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[cfg(test)]
#[path = "../../../../../tests/plugins/providers/search.rs"]
mod tests;

const SEARCH_PATH: &str =
    "/contents/twoColumnSearchResultsRenderer/primaryContents/sectionListRenderer/contents";
const MAX_RESULTS: usize = 200;

#[derive(Default)]
pub(in crate::plugins::providers::youtube) struct Search(Mutex<Option<(String, Results)>>);

pub(super) struct Results {
    pub(super) tracks: Vec<Track>,
    ids: HashSet<String>,
    pages: continuation::Pages,
    next: Option<String>,
    created: Instant,
}

pub(super) async fn first(client: &Client, query: &str) -> Result<Results, String> {
    let mut url = Url::parse("https://www.youtube.com/results").expect("static URL");
    url.query_pairs_mut().append_pair("search_query", query);
    page::initial(client, url, Results::parse).await
}

impl Search {
    pub(in crate::plugins::providers::youtube) async fn find(
        &self,
        client: &Client,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Track>, String> {
        let cached = self.0.lock().map_err(|_| "Ошибка поиска")?.take();
        let mut results = match cached {
            Some((key, page))
                if offset > 0
                    && key == query
                    && page.created.elapsed() < Duration::from_secs(300) =>
            {
                page
            }
            _ => first(client, query).await?,
        };
        let end = offset.saturating_add(limit).min(MAX_RESULTS);
        while results.tracks.len() < end {
            let Some(cursor) = results.next.take() else {
                break;
            };
            let items = results.pages.next(client, cursor).await?;
            results.extend(&items)?;
        }
        let tracks = results.slice(offset, end).to_vec();
        if results.next.is_some() || end < results.tracks.len() {
            *self.0.lock().map_err(|_| "Ошибка поиска")? = Some((query.to_owned(), results));
        }
        Ok(tracks)
    }
}

impl Results {
    pub(super) fn parse(data: &Value) -> Result<Self, String> {
        let sections = data
            .pointer(SEARCH_PATH)
            .and_then(Value::as_array)
            .ok_or("YouTube не вернул страницу результатов")?;
        let mut results = Self {
            tracks: Vec::new(),
            ids: HashSet::new(),
            pages: continuation::Pages::new(data, "search"),
            next: None,
            created: Instant::now(),
        };
        results.extend(sections)?;
        Ok(results)
    }

    fn extend(&mut self, sections: &[Value]) -> Result<(), String> {
        for section in sections {
            let items = section["itemSectionRenderer"]["contents"]
                .as_array()
                .map_or(std::slice::from_ref(section), Vec::as_slice);
            for item in items {
                if self.tracks.len() == MAX_RESULTS {
                    return Ok(());
                }
                if let Some(cursor) = self.pages.marker(item)? {
                    self.next = Some(cursor);
                    continue;
                }
                if let Some(track) =
                    video(&item["videoRenderer"]).or_else(|| lockup(&item["lockupViewModel"]))
                    && self.ids.insert(track.source_id.clone())
                {
                    self.tracks.push(track);
                }
            }
        }
        Ok(())
    }

    pub(super) fn slice(&self, offset: usize, end: usize) -> &[Track] {
        self.tracks
            .get(offset..end.min(self.tracks.len()))
            .unwrap_or_default()
    }
}
