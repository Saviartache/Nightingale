use super::super::AudioSource;
use super::{
    Call, Details, INCOMPLETE, Playback, Provider, Site, Track, UNAVAILABLE, Url, html, links,
};
mod media;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/services/promodj.rs"]
mod tests;

pub(super) const SITE: Site = Site {
    aliases: &["www.promodj.com"],
    artwork: &["cdn.promodj.com"],
    icon: '\u{f025}',
    playback: Playback::Full,
    load,
    list: Some(list),
    search: true,
    chart: true,
    ..Site::new("promodj", "PROMODJ", "promodj.com", parse, [238, 49, 39])
};

fn parse(url: &Url) -> Option<String> {
    let path = links::path(url);
    let (name, tail) = path.split_once('/')?;
    let (kind, song) = tail.split_once('/')?;
    let (id, title) = song.split_once('/')?;
    (links::slug(name)
        && matches!(
            kind,
            "tracks" | "mixes" | "remixes" | "podcasts" | "radioshows"
        )
        && links::number(id)
        && links::slug(title))
    .then(|| path.replace('/', ":"))
}

fn credit(track: &mut Track, label: String) {
    if let Some((artist, title)) = label.split_once(" - ") {
        track.artist = artist.into();
        track.title = title.into();
    } else {
        track.title = label;
    }
}

fn row(p: &Provider, part: &str) -> Option<Track> {
    let (tag, text) = part.split_once('>')?;
    let url = Url::parse(html::attr(tag, "href")?).ok()?;
    let mut track = p.site.track(p.site.key(&url)?);
    credit(&mut track, html::label(text.split_once('<')?.0)?);
    Some(track)
}

fn rows(p: &Provider, _: &Url, body: &str) -> Vec<Track> {
    body.split("<a amba=\"file:")
        .skip(1)
        .filter_map(|part| row(p, part.split_once('"')?.1))
        .take(30)
        .collect()
}

fn list(p: &Provider, query: Option<String>, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
    Box::pin(async move {
        let mut url = Url::parse("https://promodj.com/tracks/").expect("static URL");
        if let Some(q) = query {
            url.query_pairs_mut().append_pair("searchfor", &q);
        }
        html::pages(p, url, "page", 30, offset..offset + limit, rows).await
    })
}

fn load(p: &Provider, track: Track, url: Url) -> Call<'_, Details> {
    Box::pin(async move {
        let (track, _) = details(p, track, &p.get(url).await?)?;
        Ok(Details { track, audio: None })
    })
}

fn details(
    p: &Provider,
    mut track: Track,
    body: &str,
) -> Result<(Track, Vec<media::File>), String> {
    let canonical = html::meta(body, "og:url").ok_or(INCOMPLETE)?;
    let target = Url::parse(&canonical).map_err(|_| INCOMPLETE)?;
    if p.site.key(&target).as_deref() != Some(&track.source_id) {
        return Err(INCOMPLETE.into());
    }
    credit(&mut track, html::meta(body, "og:title").ok_or(INCOMPLETE)?);
    track.artwork = html::meta(body, "og:image").and_then(|s| p.artwork(&s));
    track.duration_ms = html::meta(body, "og:video:duration")
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|s| *s <= 86400)
        .unwrap_or_default()
        * 1000;
    let id = track.source_id.split(':').nth(2).ok_or(INCOMPLETE)?;
    let files = media::files(body, id);
    let best = files.first().ok_or(UNAVAILABLE)?;
    track.format = best.format.to_owned();
    track.quality = best.quality();
    Ok((track, files))
}

pub(super) async fn sources(
    p: &Provider,
    track: Track,
    url: Url,
) -> Result<Vec<AudioSource>, String> {
    let (_, files) = details(p, track, &p.get(url).await?)?;
    let requests = files.into_iter().map(|file| file.resolve(p));
    let mut sources = Vec::new();
    let mut error = UNAVAILABLE.to_owned();
    for result in futures::future::join_all(requests).await {
        match result {
            Ok(source) => sources.push(source),
            Err(reason) => error = reason,
        }
    }
    if sources.is_empty() {
        return Err(error);
    }
    Ok(sources)
}
