use super::Session;
use reqwest::{StatusCode, Url};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;

const INVALID: &str = "Некорректная страница YouTube Data API";
const MAX_PAGES: usize = 100;

pub(super) enum Resource {
    Playlists,
    PlaylistItems,
    Videos,
    Search,
}

impl Resource {
    fn query(&self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Playlists => ("playlists", "snippet", "id,snippet/title"),
            Self::PlaylistItems => ("playlistItems", "contentDetails", "contentDetails/videoId"),
            Self::Videos => (
                "videos",
                "snippet,contentDetails",
                "id,snippet(title,channelTitle,liveBroadcastContent),contentDetails/duration",
            ),
            Self::Search => ("search", "snippet", "id/videoId"),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Page {
    items: Vec<Value>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
}

#[derive(Clone)]
pub(super) struct Pages {
    base: Url,
    seen: HashSet<String>,
    next: Option<String>,
    done: bool,
}

impl Pages {
    pub fn new(resource: Resource, params: &[(&str, &str)]) -> Self {
        let (endpoint, part, fields) = resource.query();
        let mut base =
            Url::parse("https://youtube.googleapis.com/youtube/v3/").expect("static URL");
        base.path_segments_mut()
            .expect("static URL")
            .pop_if_empty()
            .push(endpoint);
        base.query_pairs_mut()
            .append_pair("part", part)
            .append_pair("fields", &format!("nextPageToken,items({fields})"))
            .append_pair("maxResults", "50")
            .extend_pairs(params);
        Self {
            base,
            seen: HashSet::new(),
            next: None,
            done: false,
        }
    }

    pub fn url(&self) -> Url {
        let mut url = self.base.clone();
        if let Some(token) = &self.next {
            url.query_pairs_mut().append_pair("pageToken", token);
        }
        url
    }

    pub fn advance(&mut self, page: Page) -> Result<Vec<Value>, String> {
        if page.items.len() > 50 {
            return Err(INVALID.into());
        }
        if let Some(token) = &page.next {
            if token.len() > 1024 || token.is_empty() || !self.seen.insert(token.clone()) {
                return Err(INVALID.into());
            }
            if self.seen.len() >= MAX_PAGES {
                return Err("Список YouTube превышает 100 страниц".into());
            }
        }
        self.done = page.next.is_none();
        self.next = page.next;
        Ok(page.items)
    }

    pub async fn next(&mut self, session: &Session) -> Result<Option<Vec<Value>>, String> {
        if self.done {
            return Ok(None);
        }
        let url = self.url();
        let mut rejected = None;
        loop {
            let token = session.token(rejected.as_ref()).await?;
            let response = session
                .client
                .get(url.clone())
                .bearer_auth(&token)
                .timeout(Duration::from_secs(12))
                .send()
                .await
                .map_err(|_| "Нет связи с YouTube Data API")?;
            let status = response.status();
            if status == StatusCode::UNAUTHORIZED && rejected.is_none() {
                rejected = Some(token);
                continue;
            }
            let bytes = super::super::page::body(response, 512 * 1024).await?;
            session.check()?;
            if !status.is_success() {
                return Err(error(status, &bytes));
            }
            let page = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
            return self.advance(page).map(Some);
        }
    }
}

fn error(status: StatusCode, bytes: &[u8]) -> String {
    let response: Value = serde_json::from_slice(bytes).unwrap_or_default();
    match response["error"]["errors"][0]["reason"].as_str() {
        Some("quotaExceeded" | "dailyLimitExceeded" | "rateLimitExceeded") => {
            "Исчерпан лимит запросов YouTube Data API. Попробуйте позже".into()
        }
        Some("accessNotConfigured") => "Включите YouTube Data API v3 в Google Cloud".into(),
        _ if status == StatusCode::UNAUTHORIZED => "Войдите в Google ещё раз".into(),
        _ if status == StatusCode::NOT_FOUND => "Запись или плейлист YouTube недоступны".into(),
        _ => format!("Запрос YouTube Data API отклонён · HTTP {status}"),
    }
}
