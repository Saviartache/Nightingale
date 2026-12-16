use super::{
    Call, Details, INCOMPLETE, Playback, Playlists, Provider, Site, Track, Url, html, links,
};
use serde_json::Value;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/services/jiosaavn.rs"]
mod tests;

pub(super) const SITE: Site = Site {
    aliases: &["jiosaavn.com"],
    artwork: &["c.saavncdn.com"],
    icon: '\u{f025}',
    playback: Playback::Subscription,
    load,
    list: Some(list),
    search: true,
    chart: true,
    playlists: Some(&Playlists {
        parse: |url| link(url, &["album", "featured"]),
        load: playlist,
    }),
    ..Site::new(
        "jiosaavn",
        "JioSaavn",
        "www.jiosaavn.com",
        parse,
        [27, 187, 167],
    )
};

fn parse(url: &Url) -> Option<String> {
    link(url, &["song"])
}

fn link(url: &Url, kinds: &[&str]) -> Option<String> {
    let path = links::path(url);
    let (kind, path_tail) = path.split_once('/')?;
    let (title, token) = path_tail.split_once('/')?;
    let valid = (6..=32).contains(&token.len())
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_,".contains(&b));
    (kinds.contains(&kind) && links::slug(title) && valid).then(|| path.into())
}

async fn request(p: &Provider, call: &str, params: &[(&str, &str)]) -> Result<Value, String> {
    let mut url = Url::parse("https://www.jiosaavn.com/api.php").expect("static URL");
    url.query_pairs_mut()
        .append_pair("__call", call)
        .extend_pairs(params)
        .append_pair("_format", "json")
        .append_pair("_marker", "0")
        .append_pair("ctx", "web6dot0");
    serde_json::from_str(&p.get(url).await?).map_err(|_| INCOMPLETE.into())
}

fn song(p: &Provider, row: &Value) -> Option<Details> {
    let url = Url::parse(row["perma_url"].as_str()?).ok()?;
    let mut track = p.site.track(p.site.key(&url)?);
    track.title = html::label(row["song"].as_str()?)?;
    track.artist = html::label(row["primary_artists"].as_str()?)?;
    track.album = row["album"]
        .as_str()
        .and_then(html::label)
        .unwrap_or_default();
    track.artwork = row["image"].as_str().and_then(|s| p.artwork(s));
    track.duration_ms = row["duration"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&s| s <= 86400)
        .unwrap_or_default()
        * 1000;
    Some(Details { track, audio: None })
}

fn load(p: &Provider, track: Track, _: Url) -> Call<'_, Details> {
    Box::pin(async move {
        let token = track.source_id.rsplit('/').next().ok_or(INCOMPLETE)?;
        let data = request(p, "webapi.get", &[("token", token), ("type", "song")]).await?;
        song(p, &data["songs"][0])
            .filter(|item| item.track.id == track.id)
            .ok_or_else(|| INCOMPLETE.into())
    })
}

fn list(p: &Provider, query: Option<String>, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
    Box::pin(async move {
        let (data, key, start) = if let Some(q) = query {
            let size = limit.min(40);
            let page = (offset / size + 1).to_string();
            let n = size.to_string();
            let args = [("q", q.as_str()), ("p", &page), ("n", &n)];
            (
                request(p, "search.getResults", &args).await?,
                "results",
                offset % size,
            )
        } else {
            let charts = request(p, "content.getCharts", &[]).await?;
            let id = charts[0]["id"]
                .as_str()
                .filter(|s| links::number(s))
                .ok_or(INCOMPLETE)?;
            let result = request(p, "playlist.getDetails", &[("listid", id)]).await?;
            (result, "songs", offset)
        };
        let rows = data[key].as_array().ok_or(INCOMPLETE)?;
        Ok(rows
            .iter()
            .filter_map(|row| song(p, row).map(|item| item.track))
            .skip(start)
            .take(limit)
            .collect())
    })
}

fn playlist(p: &Provider, id: String, url: Url) -> Call<'_, Vec<Track>> {
    Box::pin(async move {
        let token = id.rsplit('/').next().ok_or(INCOMPLETE)?;
        let kind = if id.starts_with("album/") {
            "album"
        } else {
            "playlist"
        };
        let params = [("token", token), ("type", kind), ("n", "100")];
        let data = request(p, "webapi.get", &params).await?;
        let rows = data["songs"].as_array().ok_or(INCOMPLETE)?;
        if data["perma_url"] != url.as_str() || rows.len() > 100 {
            return Err(INCOMPLETE.into());
        }
        if kind == "playlist"
            && data["list_count"].as_str().and_then(|n| n.parse().ok()) != Some(rows.len())
        {
            return Err("Не удалось получить весь плейлист JioSaavn".into());
        }
        rows.iter()
            .map(|row| {
                song(p, row)
                    .map(|d| d.track)
                    .ok_or_else(|| INCOMPLETE.into())
            })
            .collect()
    })
}
