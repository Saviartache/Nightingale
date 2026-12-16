use super::{Call, Details, INCOMPLETE, Provider, Site, Track, Url, html, links};
use std::time::Duration;

pub(super) const SITE: Site = Site {
    aliases: &["melon.com", "m2.melon.com"],
    artwork: &["cdnimg.melon.co.kr"],
    icon: '\u{f0c1b}',
    load,
    list: Some(list),
    search: true,
    chart: true,
    ..Site::new("melon", "Melon", "www.melon.com", parse, [36, 200, 72])
};

fn parse(url: &Url) -> Option<String> {
    let id = links::param(url, "songId")?;
    (links::path(url) == "song/detail.htm" && links::number(&id))
        .then(|| format!("song/detail.htm?songId={id}"))
}

// Only retain complete metadata tags or table rows, even if a chunk splits a UTF-8 character.
async fn prefix(p: &Provider, url: Url, marker: &[u8], count: usize) -> Result<String, String> {
    let request = p.client.get(url).timeout(Duration::from_secs(15));
    let mut response = crate::network::get(request)
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| "Не удалось получить страницу Melon")?;
    let mut data = Vec::new();
    let mut seen = 0;
    let mut end = 0;
    while let Some(bytes) = response.chunk().await.map_err(|_| INCOMPLETE)? {
        if bytes.len() > 2 * 1024 * 1024 - data.len() {
            return Err(INCOMPLETE.into());
        }
        let mut start = data.len().saturating_sub(marker.len() - 1);
        data.extend_from_slice(&bytes);
        while let Some(i) = data[start..]
            .windows(marker.len())
            .position(|v| v == marker)
        {
            end = start + i + marker.len();
            seen += 1;
            if seen == count {
                break;
            }
            start = end;
        }
        if seen == count {
            break;
        }
    }
    data.truncate(end);
    String::from_utf8(data).map_err(|_| INCOMPLETE.into())
}

fn load(p: &Provider, mut track: Track, mut url: Url) -> Call<'_, Details> {
    Box::pin(async move {
        url.set_host(Some("m2.melon.com")).map_err(|_| INCOMPLETE)?;
        let head = prefix(p, url, b"</head>", 1).await?;
        let link = html::meta(&head, "og:url").ok_or(INCOMPLETE)?;
        let canonical = Url::parse(&link).map_err(|_| INCOMPLETE)?;
        if p.site.key(&canonical).as_deref() != Some(&track.source_id) {
            return Err(INCOMPLETE.into());
        }
        let title = html::meta(&head, "og:title").ok_or(INCOMPLETE)?;
        let (song, artist) = title.rsplit_once(" - ").ok_or(INCOMPLETE)?;
        track.title = song.into();
        track.artist = artist.into();
        track.artwork = html::meta(&head, "og:image").and_then(|s| p.artwork(&s));
        Ok(Details { track, audio: None })
    })
}

fn song(p: &Provider, row: &str) -> Option<Track> {
    let (key, tail) = row.split_once("goSongDetail('")?.1.split_once("')")?;
    if !links::number(key) {
        return None;
    }
    let title = tail
        .split_once("class=\"odd_span\">")?
        .1
        .split_once("</span>")?
        .0;
    let artist = tail
        .split_once("goArtistDetail(")?
        .1
        .split_once("title=\"")?
        .1;
    let mut track = p.site.track(format!("song/detail.htm?songId={key}"));
    track.title = html::label(title.strip_suffix(" 상세정보 페이지 이동")?)?.replace('\u{a0}', " ");
    track.artist = html::label(artist.split_once(" - 페이지 이동\"")?.0)?.replace('\u{a0}', " ");
    Some(track)
}

fn chart(p: &Provider, row: &str) -> Option<Track> {
    let (id, rest) = row
        .split_once("href=\"/song/detail.htm?songId=")?
        .1
        .split_once('"')?;
    if !links::number(id) {
        return None;
    }
    let mut track = p.site.track(format!("song/detail.htm?songId={id}"));
    let title = html::attr(rest.split_once('>')?.0, "title")?;
    track.title = html::label(title.strip_suffix(" 곡정보")?)?;
    let artist = rest.split_once("class=\"ellipsis rank02\"")?.1;
    let text = artist.split_once("<a ")?.1.split_once('>')?.1;
    track.artist = html::label(text.split_once('<')?.0)?;
    Some(track)
}

fn list(p: &Provider, query: Option<String>, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
    Box::pin(async move {
        let mut url = Url::parse("https://www.melon.com/chart/index.htm").expect("static URL");
        let parse = if let Some(q) = query {
            url.set_path("/search/song/index.htm");
            url.query_pairs_mut().append_pair("q", &q);
            song
        } else {
            chart
        };
        let page = prefix(p, url, b"</tr>", offset + limit + 2).await?;
        Ok(page
            .split("</tr>")
            .filter_map(|row| parse(p, row))
            .skip(offset)
            .take(limit)
            .collect())
    })
}
