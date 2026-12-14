use super::page;
use reqwest::{Client, header};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::time::Duration;

const INVALID: &str = "YouTube вернул некорректное продолжение списка";
const MAX_PAGES: usize = 16;
const MAX_RESPONSE: usize = 8 * 1024 * 1024;

pub(super) struct Pages {
    endpoint: &'static str,
    version: Option<String>,
    target: Option<String>,
    seen: HashSet<String>,
}

impl Pages {
    pub fn new(data: &Value, endpoint: &'static str) -> Self {
        Self {
            endpoint,
            version: page::version(data).map(str::to_owned),
            target: None,
            seen: HashSet::new(),
        }
    }

    pub fn for_target(mut self, id: &str) -> Self {
        self.target = Some(id.to_owned());
        self
    }

    pub fn marker(&self, item: &Value) -> Result<Option<String>, String> {
        let command = match (
            item.get("continuationItemRenderer"),
            item.get("continuationItemViewModel"),
        ) {
            (None, None) => return Ok(None),
            (Some(old), None) => &old["continuationEndpoint"],
            (None, Some(new)) => &new["continuationCommand"]["innertubeCommand"],
            _ => return Err(INVALID.into()),
        };
        let meta = &command["commandMetadata"]["webCommandMetadata"];
        if meta.get("sendPost").is_some_and(|v| v != true)
            || meta.get("apiUrl").is_some_and(|v| {
                v.as_str()
                    .and_then(|path| path.strip_prefix("/youtubei/v1/"))
                    != Some(self.endpoint)
            })
        {
            return Err(INVALID.into());
        }
        let cursor = command["continuationCommand"]["token"]
            .as_str()
            .filter(|s| (1..=8192).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_graphic()))
            .ok_or(INVALID)?;
        if self.seen.contains(cursor) {
            return Err(INVALID.into());
        }
        Ok(Some(cursor.to_owned()))
    }

    pub async fn next(&mut self, client: &Client, cursor: String) -> Result<Vec<Value>, String> {
        let request = self.request(client, cursor)?;
        let response = crate::network::get(request)
            .await
            .map_err(|_| "Не удалось получить следующую страницу YouTube")?;
        if !response.status().is_success() {
            return Err(format!(
                "Страница YouTube недоступна · HTTP {}",
                response.status()
            ));
        }
        let bytes = page::body(response, MAX_RESPONSE).await?;
        let target = self.target.clone();
        tokio::task::spawn_blocking(move || {
            let data = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
            items(data, target.as_deref())
        })
        .await
        .map_err(|_| INVALID)?
    }

    pub(super) fn request(
        &mut self,
        client: &Client,
        cursor: String,
    ) -> Result<reqwest::RequestBuilder, String> {
        let url = match self.endpoint {
            "browse" => "https://www.youtube.com/youtubei/v1/browse",
            "search" => "https://www.youtube.com/youtubei/v1/search",
            _ => return Err(INVALID.into()),
        };
        let version = self.version.as_deref().ok_or(INVALID)?;
        if self.seen.len() >= MAX_PAGES || self.seen.contains(&cursor) {
            return Err(INVALID.into());
        }
        // Only the public page version and the opaque pagination cursor are needed.
        let body = json!({
            "context": {"client": {"clientName": "WEB", "clientVersion": version}},
            "continuation": cursor,
        });
        self.seen.insert(cursor);
        Ok(client
            .post(url)
            .header(header::CONTENT_TYPE, "application/json")
            .timeout(Duration::from_secs(12))
            .body(body.to_string()))
    }
}

pub(super) fn items(mut data: Value, target: Option<&str>) -> Result<Vec<Value>, String> {
    let mut actions = data
        .as_object_mut()
        .ok_or(INVALID)?
        .iter_mut()
        .filter(|(key, _)| {
            matches!(
                key.as_str(),
                "onResponseReceivedActions"
                    | "onResponseReceivedEndpoints"
                    | "onResponseReceivedCommands"
            )
        })
        .filter_map(|(_, value)| value.as_array_mut())
        .flatten()
        .filter_map(|action| action.get_mut("appendContinuationItemsAction"));
    let action = actions.next().ok_or(INVALID)?;
    if actions.next().is_some() || target.is_some_and(|id| action["targetId"] != id) {
        return Err(INVALID.into());
    }
    let list = action
        .get_mut("continuationItems")
        .and_then(Value::as_array_mut)
        .filter(|list| !list.is_empty())
        .ok_or(INVALID)?;
    Ok(std::mem::take(list))
}
