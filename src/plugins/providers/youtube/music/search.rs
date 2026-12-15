use super::{CatalogItem, CatalogKind, Cursors, INVALID, SEARCH, column, request, text, valid};
use reqwest::Client;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const LIMIT: usize = 200;

#[derive(Default)]
pub(in crate::plugins::providers::youtube) struct Search(Mutex<Option<Results>>);

struct Results {
    kind: CatalogKind,
    query: String,
    created: Instant,
    items: Vec<CatalogItem>,
    ids: HashSet<String>,
    cursors: Cursors,
    next: Option<String>,
}

impl Search {
    pub(in crate::plugins::providers::youtube) async fn find(
        &self,
        client: &Client,
        kind: CatalogKind,
        query: String,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<CatalogItem>, String> {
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
        if end < LIMIT && (results.next.is_some() || end <= results.items.len()) {
            *self.0.lock().map_err(|_| INVALID)? = Some(results);
        }
        Ok(found)
    }
}

impl Results {
    async fn first(client: &Client, kind: CatalogKind, query: &str) -> Result<Self, String> {
        let params = match kind {
            CatalogKind::Artist => "EgWKAQIgAWoMEA4QChADEAQQCRAF",
            CatalogKind::Album => "EgWKAQIYAWoMEA4QChADEAQQCRAF",
        };
        let page = request(client, SEARCH, json!({"query":query,"params":params})).await?;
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
            if let Some(item) = parse(row, self.kind)
                && self.ids.insert(item.id.clone())
            {
                self.items.push(item);
            }
        }
        self.next = self.cursors.next(shelf)?;
        Ok(())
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
    Some(CatalogItem {
        kind,
        id: id.into(),
        title: text(column(item, 0))?,
        subtitle: text(column(item, 1)).unwrap_or_default(),
    })
}
