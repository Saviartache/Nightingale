use super::{BAD_ID, INVALID, SERVICE, Site, Track, Url, links, web};
use serde::Deserialize;
use serde_json::Value;

const MAX_BYTES: usize = 4 * 1024 * 1024;
const DATA: &str = r#"<script id="__NEXT_DATA__" type="application/json">"#;

#[derive(Deserialize)]
struct Page {
    props: Props,
}

#[derive(Deserialize)]
struct Props {
    #[serde(rename = "initialReduxState")]
    state: Value,
}

fn extract(html: &str) -> Result<Value, String> {
    let (_, body) = html.split_once(DATA).ok_or(INVALID)?;
    let (json, _) = body.split_once("</script>").ok_or(INVALID)?;
    let page: Page = serde_json::from_str(json).map_err(|_| INVALID)?;
    Ok(page.props.state)
}

impl Site {
    pub(super) async fn state(&self, url: Url) -> Result<Value, String> {
        let html = web::fetch(self.client.get(url), SERVICE, MAX_BYTES).await?;
        tokio::task::spawn_blocking(move || extract(&html))
            .await
            .map_err(|_| "Ошибка разбора страницы Zaycev.net")?
    }

    pub(super) async fn metadata(&self, id: u64) -> Result<Track, String> {
        let state = self.state(self.original(id)).await?;
        metadata(self, &state, id)
    }

    pub(super) async fn playlist(&self, id: &str) -> Result<Vec<Track>, String> {
        let slug = links::musicset(id).ok_or(BAD_ID)?;
        let url = self.url(&format!("/musicset/{id}.shtml"));
        let state = self.state(url).await?;
        let key = format!("musicset_{slug}");
        if state["musicsets"]["currentMusicset"] != slug
            || state["playlist"]["status"][&key]["pagesCount"] != 1
        {
            return Err("Не удалось получить весь сборник Zaycev.net".into());
        }
        tracks(self, &state, &key)
    }
}

fn metadata(site: &Site, state: &Value, id: u64) -> Result<Track, String> {
    let info = &state["track"]["info"];
    if info["id"].as_str().and_then(links::number) != Some(id) {
        return Err(INVALID.into());
    }
    if info["notAvailable"] == true {
        return Err("Трек недоступен на Zaycev.net".into());
    }
    track(site, id, info)
}

pub(super) fn tracks(site: &Site, state: &Value, key: &str) -> Result<Vec<Track>, String> {
    let list = &state["playlist"];
    let ids = list["trackIds"][key].as_array().ok_or(INVALID)?;
    if ids.len() > 500 {
        return Err("Список Zaycev.net содержит больше 500 треков".into());
    }
    ids.iter()
        .map(|value| {
            let id = value.as_u64().filter(|n| *n > 0).ok_or(INVALID)?;
            track(site, id, &list["info"][id.to_string()])
        })
        .collect()
}

pub(super) fn text(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| (1..=512).contains(&s.len()) && !s.chars().any(char::is_control))
}

fn track(site: &Site, id: u64, info: &Value) -> Result<Track, String> {
    let artwork = ["bigImageWebp", "bigImageJpg", "imageWebp", "imageJpg"]
        .iter()
        .filter_map(|&key| info[key].as_str())
        .find(|raw| site.artwork(raw))
        .map(str::to_owned);
    let quality = info["bitrate"]
        .as_u64()
        .filter(|v| (1..=9999).contains(v))
        .map(|v| format!("{v} кбит/с"))
        .unwrap_or_default();
    Ok(Track {
        artist: text(&info["artistName"]).ok_or(INVALID)?.into(),
        duration_ms: duration(info).unwrap_or_default(),
        artwork,
        quality,
        ..links::track(id, text(&info["track"]).ok_or(INVALID)?.into())
    })
}

fn duration(info: &Value) -> Option<u64> {
    let seconds = info["durationTime"].as_u64().or_else(|| {
        let (minutes, seconds) = info["duration"].as_str()?.split_once(':')?;
        let minutes = minutes.parse::<u32>().ok()?;
        let seconds = seconds.parse::<u32>().ok()?;
        (seconds < 60).then(|| u64::from(minutes) * 60 + u64::from(seconds))
    })?;
    seconds.checked_mul(1000)
}

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/zaycev/catalog.rs"]
mod tests;
