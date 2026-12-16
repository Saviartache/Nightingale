use super::{Call, Details, INCOMPLETE, Playback, Provider, Site, Track, Url, html, links, web};
use crate::network;
use reqwest::header::LOCATION;
use std::time::Duration;

mod search;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/services/jamendo.rs"]
mod tests;

pub(super) const SITE: Site = Site {
    aliases: &["jamendo.com"],
    artwork: &["usercontent.jamendo.com"],
    icon: '\u{f001}',
    playback: Playback::Full,
    load,
    list: Some(search::list),
    search: true,
    ..Site::new(
        "jamendo",
        "Jamendo",
        "www.jamendo.com",
        parse,
        [224, 86, 67],
    )
};

pub(super) fn artwork(url: &Url) -> bool {
    if url.path() != "/" {
        return false;
    }
    let mut seen = 0;
    for (name, value) in url.query_pairs() {
        let bit = match &*name {
            "type" if matches!(&*value, "album" | "artist" | "track") => 1,
            "id" if links::number(&value) => 2,
            "width" if links::number(&value) && value.len() <= 3 => 4,
            "trackid" if links::number(&value) => 8,
            _ => return false,
        };
        if seen & bit != 0 {
            return false;
        }
        seen |= bit;
    }
    seen & 3 == 3
}

fn parse(url: &Url) -> Option<String> {
    let path = links::path(url).strip_prefix("track/")?;
    let id = match path.split_once('/') {
        Some((id, slug)) if links::slug(slug) => id,
        _ => path,
    };
    links::number(id).then(|| format!("track/{id}"))
}

fn load(p: &Provider, track: Track, url: Url) -> Call<'_, Details> {
    Box::pin(async move {
        let request = p.client.get(url).timeout(Duration::from_secs(8));
        let response = network::get(request)
            .await
            .map_err(|_| "Jamendo недоступен")?;
        let body = if response.status().is_redirection() {
            let raw = response.headers().get(LOCATION).ok_or(INCOMPLETE)?;
            let url = response
                .url()
                .join(raw.to_str().map_err(|_| INCOMPLETE)?)
                .map_err(|_| INCOMPLETE)?;
            if p.site.key(&url).as_deref() != Some(&track.source_id)
                || url.query().is_some()
                || url.fragment().is_some()
            {
                return Err(INCOMPLETE.into());
            }
            p.get(url).await?
        } else {
            web::body(response, "Jamendo", 2 * 1024 * 1024).await?
        };
        details(p, track, &body).ok_or_else(|| INCOMPLETE.into())
    })
}

fn details(p: &Provider, mut track: Track, body: &str) -> Option<Details> {
    let url = Url::parse(&html::meta(body, "og:url")?).ok()?;
    if p.site.key(&url)? != track.source_id || html::meta(body, "og:type")? != "music.song" {
        return None;
    }
    let title = html::meta(body, "og:title")?;
    let (artist, song) = title.split(" | ").next()?.split_once(" - ")?;
    track.title = song.into();
    track.artist = artist.into();
    track.format = "mp3".into();
    track.artwork = html::meta(body, "og:image").and_then(|s| p.artwork(&s));
    let id = track.source_id.strip_prefix("track/")?;
    let audio = html::meta(body, "og:audio:secure_url").and_then(|raw| {
        let url = network::stream_url(&raw).ok()?;
        (url.domain() == Some("prod-1.storage.jamendo.com")
            && url.path() == "/"
            && links::param(&url, "trackid")? == id
            && links::param(&url, "format")? == "mp31")
            .then_some(url)
    });
    Some(Details { track, audio })
}
