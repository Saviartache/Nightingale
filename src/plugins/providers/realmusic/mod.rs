use super::{Call, Details, INCOMPLETE, Playback, Provider, Site, Track, Url, html, links};

pub(super) const SITE: Site = Site {
    aliases: &["realrocks.ru", "www.realmusic.ru", "realmusic.ru"],
    artwork: &["www.realrocks.ru"],
    icon: '\u{f8d9}',
    playback: Playback::Full,
    load,
    list: Some(list),
    search: true,
    chart: true,
    ..Site::new(
        "realmusic",
        "RealMusic",
        "www.realrocks.ru",
        parse,
        [222, 141, 30],
    )
};

fn parse(url: &Url) -> Option<String> {
    let path = links::path(url);
    let (name, id) = path.split_once("/music/")?;
    (links::slug(name) && links::number(id)).then(|| format!("{path}/"))
}

fn load(p: &Provider, mut track: Track, url: Url) -> Call<'_, Details> {
    Box::pin(async move {
        let body = p.get(url).await?;
        let link = html::meta(&body, "og:url").ok_or(INCOMPLETE)?;
        let url = Url::parse(&link).map_err(|_| INCOMPLETE)?;
        if p.site.key(&url).as_deref() != Some(&track.source_id) {
            return Err(INCOMPLETE.into());
        }
        let title = html::meta(&body, "og:title").ok_or(INCOMPLETE)?;
        let (song, artist) = title.rsplit_once(" - ").ok_or(INCOMPLETE)?;
        track.title = song.into();
        track.artist = artist.into();
        track.artwork = html::meta(&body, "og:image").and_then(|s| p.artwork(&s));
        track.duration_ms = body
            .split_once("itemprop=\"duration\" content=\"")
            .and_then(|(_, s)| html::duration(s.split_once('"')?.0))
            .unwrap_or_default();
        let id = track
            .source_id
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .ok_or(INCOMPLETE)?;
        let audio = media(&body, id);
        track.format = "opus".into();
        Ok(Details { track, audio })
    })
}

fn media(body: &str, id: &str) -> Option<Url> {
    let target = format!("https://files.realrocks.ru/lofi/{id}/{id}.mp3");
    body.split("<link ").skip(1).find_map(|part| {
        let tag = part.split_once('>')?.0;
        if html::attr(tag, "itemprop")? != "contentUrl" || html::attr(tag, "href")? != target {
            return None;
        }
        Url::parse(&target).ok()
    })
}

fn row(p: &Provider, base: &Url, block: &str, searching: bool) -> Option<Track> {
    let (tag, tail) = block.split_once('>')?;
    let class = html::attr(tag, "class")?;
    if !class.contains("text-break") || searching != class.contains("fs-xl-17") {
        return None;
    }
    let url = base.join(html::attr(tag, "href")?).ok()?;
    let mut track = p.site.track(p.site.key(&url)?);
    track.title = html::label(html::attr(tag, "title")?)?;
    let artist = tail.split_once("fst-italic\"")?.1.split_once('>')?.0;
    track.artist = html::label(html::attr(artist, "title")?)?;
    Some(track)
}

fn rows(p: &Provider, url: &Url, body: &str) -> Vec<Track> {
    body.match_indices("<a ")
        .filter_map(|(i, _)| {
            let part = &body[i..body.floor_char_boundary((i + 3000).min(body.len()))];
            row(p, url, part, url.path() == "/search/")
        })
        .take(25)
        .collect()
}

fn list(p: &Provider, query: Option<String>, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
    Box::pin(async move {
        let mut url = Url::parse("https://www.realrocks.ru/").expect("static URL");
        if let Some(q) = &query {
            url.set_path("/search/");
            url.query_pairs_mut()
                .append_pair("q", q)
                .append_pair("w", "tracks");
        }
        html::pages(p, url, "p", 25, offset..offset + limit, rows).await
    })
}
