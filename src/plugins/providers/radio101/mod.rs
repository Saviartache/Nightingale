use super::{
    Call, Details, INCOMPLETE, Playback, Provider, Site, Track, UNAVAILABLE, Url, html, links,
};
use serde_json::Value;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/services/radio101.rs"]
mod tests;

pub(super) const SITE: Site = Site {
    aliases: &["www.101.ru"],
    artwork: &["cdnec3.101.ru", "cdnec5.101.ru"],
    icon: '\u{f0439}',
    playback: Playback::Full,
    load,
    list: Some(list),
    search: true,
    chart: true,
    ..Site::new(
        "radio101",
        "101.ru",
        "101.ru",
        |url| links::numeric(url, "radio/channel/"),
        [241, 97, 33],
    )
};

fn server(row: &Value, id: &str) -> Option<(u16, Url)> {
    let codec = match row["format"].as_str()? {
        "AAC" => "aac",
        "MP3" => "mp3",
        _ => return None,
    };
    let kbps = u16::try_from(row["quality"].as_u64()?).ok()?;
    let url = crate::network::stream_url(row["urlStream"].as_str()?).ok()?;
    (url.query().is_some() && url.path() == format!("/stream/pro/{codec}/{kbps}/{id}"))
        .then_some((kbps, url))
}

fn station(mut track: Track, data: &Value) -> Result<Details, String> {
    let id = track
        .source_id
        .strip_prefix("radio/channel/")
        .ok_or(INCOMPLETE)?;
    let rows = data["result"].as_array().ok_or(UNAVAILABLE)?;
    // Keep the first mirror for equally rated streams.
    let (row, (rate, url)) = rows
        .iter()
        .take(32)
        .filter_map(|row| Some((row, server(row, id)?)))
        .min_by_key(|(_, (rate, _))| std::cmp::Reverse(*rate))
        .ok_or(UNAVAILABLE)?;
    track.title = row["titleChannel"]
        .as_str()
        .and_then(html::label)
        .ok_or(INCOMPLETE)?;
    track.artist = "Прямой эфир".into();
    track.duration_ms = 0;
    track.quality = format!("{rate} кбит/с");
    track.format = row["format"]
        .as_str()
        .ok_or(INCOMPLETE)?
        .to_ascii_lowercase();
    Ok(Details {
        track,
        audio: Some(url),
    })
}

fn load(p: &Provider, track: Track, _: Url) -> Call<'_, Details> {
    Box::pin(async move {
        let id = track
            .source_id
            .strip_prefix("radio/channel/")
            .ok_or(INCOMPLETE)?;
        let path = format!("https://101.ru/api/channel/getListServersChannel/{id}");
        let body = p.get(Url::parse(&path).map_err(|_| INCOMPLETE)?).await?;
        let data = serde_json::from_str(&body).map_err(|_| INCOMPLETE)?;
        station(track, &data)
    })
}

fn channel(base: &Url, block: &str) -> Option<Track> {
    let (tag, text) = block.split_once('>')?;
    let url = base.join(html::attr(tag, "href")?).ok()?;
    let mut track = SITE.track(SITE.key(&url)?);
    let (_, label) = text.split_once("itemprop=\"name broadcastDisplayName\">")?;
    track.title = html::label(label.split_once('<')?.0)?;
    track.artist = "Прямой эфир".into();
    Some(track)
}

fn list(p: &Provider, query: Option<String>, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
    Box::pin(async move {
        let mut base = Url::parse("https://101.ru/radio-top").expect("static URL");
        if let Some(q) = query {
            if matches!(q.as_str(), "." | "..") {
                return Ok(Vec::new());
            }
            base.path_segments_mut()
                .map_err(|_| INCOMPLETE)?
                .clear()
                .extend(["search", "q", &q]);
        }
        let body = p.get(base.clone()).await?;
        Ok(body
            .split("class=\"grid__title noajax\"")
            .skip(1)
            .filter_map(|part| channel(&base, part))
            .skip(offset)
            .take(limit)
            .collect())
    })
}
