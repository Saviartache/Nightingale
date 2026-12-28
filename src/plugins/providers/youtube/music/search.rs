use super::{
    CatalogItem, CatalogKind, Cursors, INVALID, SEARCH, column, release_year, request, text, valid,
};
use reqwest::Client;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const LIMIT: usize = 200;

#[cfg(test)]
#[path = "../../../../../tests/plugins/providers/search.rs"]
mod tests;

pub(in crate::plugins::providers::youtube) trait Filter:
    Copy + Eq
{
    type Item: Clone;

    fn params(self) -> &'static str;
    fn parse(self, row: &Value) -> Option<(String, Self::Item)>;
}

pub(in crate::plugins::providers::youtube) struct Search<K: Filter>(Mutex<Option<Results<K>>>);

impl<K: Filter> Default for Search<K> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

struct Results<K: Filter> {
    kind: K,
    query: String,
    created: Instant,
    items: Vec<K::Item>,
    ids: HashSet<String>,
    cursors: Cursors,
    next: Option<String>,
}

impl<K: Filter> Search<K> {
    pub(in crate::plugins::providers::youtube) async fn find(
        &self,
        client: &Client,
        kind: K,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<K::Item>, String> {
        let query = query.trim();
        if query.is_empty() || limit == 0 || offset >= LIMIT {
            return Ok(Vec::new());
        }
        if query.len() > 1024 || query.chars().any(char::is_control) || query.contains("//") {
            return Err("Недопустимый поисковый запрос".into());
        }
        let cached = self.0.lock().map_err(|_| INVALID)?.take();
        let mut results = match cached {
            Some(data)
                if offset > 0
                    && data.kind == kind
                    && data.query == query
                    && data.created.elapsed() < Duration::from_secs(300) =>
            {
                data
            }
            _ => Results::first(client, kind, query).await?,
        };
        let end = offset.saturating_add(limit).min(LIMIT);
        while results.items.len() < end {
            let Some(token) = results.next.take() else {
                break;
            };
            let page = request(client, SEARCH, json!({"continuation":token})).await?;
            results.extend(&page["continuationContents"]["musicShelfContinuation"])?;
        }
        let found = results
            .items
            .get(offset..end.min(results.items.len()))
            .unwrap_or_default()
            .to_vec();
        if end < LIMIT && (results.next.is_some() || end < results.items.len()) {
            *self.0.lock().map_err(|_| INVALID)? = Some(results);
        }
        Ok(found)
    }
}

impl<K: Filter> Results<K> {
    async fn first(client: &Client, kind: K, query: &str) -> Result<Self, String> {
        let body = json!({"query":query,"params":kind.params()});
        let page = request(client, SEARCH, body).await?;
        Self::parse(kind, query, &page)
    }

    fn parse(kind: K, query: &str, page: &Value) -> Result<Self, String> {
        let sections = page["contents"]["tabbedSearchResultsRenderer"]["tabs"][0]["tabRenderer"]
            ["content"]["sectionListRenderer"]["contents"]
            .as_array()
            .ok_or(INVALID)?;
        let mut results = Self {
            kind,
            query: query.into(),
            created: Instant::now(),
            items: Vec::new(),
            ids: HashSet::new(),
            cursors: Cursors::default(),
            next: None,
        };
        if let Some(shelf) = sections.iter().find_map(|s| s.get("musicShelfRenderer")) {
            results.extend(shelf)?;
        } else if !sections.iter().any(|s| {
            s["itemSectionRenderer"]["contents"][0]
                .get("messageRenderer")
                .is_some()
        }) {
            return Err(INVALID.into());
        }
        Ok(results)
    }

    fn extend(&mut self, shelf: &Value) -> Result<(), String> {
        for row in shelf["contents"].as_array().ok_or(INVALID)? {
            if self.items.len() == LIMIT {
                break;
            }
            if let Some((id, item)) = self.kind.parse(row)
                && self.ids.insert(id)
            {
                self.items.push(item);
            }
        }
        self.next = self.cursors.next(shelf)?;
        Ok(())
    }
}

impl Filter for CatalogKind {
    type Item = CatalogItem;

    fn params(self) -> &'static str {
        match self {
            Self::Artist => "EgWKAQIgAWoMEA4QChADEAQQCRAF",
            Self::Album => "EgWKAQIYAWoMEA4QChADEAQQCRAF",
        }
    }

    fn parse(self, row: &Value) -> Option<(String, CatalogItem)> {
        let item = parse(row, self)?;
        Some((item.id.clone(), item))
    }
}

pub(super) fn parse(row: &Value, kind: CatalogKind) -> Option<CatalogItem> {
    let item = &row["musicResponsiveListItemRenderer"];
    let endpoint = &item["navigationEndpoint"]["browseEndpoint"];
    let id = endpoint["browseId"].as_str().filter(|id| valid(kind, id))?;
    let expected = match kind {
        CatalogKind::Artist => "MUSIC_PAGE_TYPE_ARTIST",
        CatalogKind::Album => "MUSIC_PAGE_TYPE_ALBUM",
    };
    if endpoint["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]
        .get("pageType")
        .is_some_and(|page| page != expected)
    {
        return None;
    }
    let subtitle = text(column(item, 1)).unwrap_or_default();
    let year = match kind {
        CatalogKind::Artist => None,
        CatalogKind::Album => release_year(&subtitle),
    };
    Some(CatalogItem {
        kind,
        id: id.into(),
        title: text(column(item, 0))?,
        subtitle,
        year,
    })
}
