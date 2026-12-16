use super::{INCOMPLETE, INVALID, links, web};
use crate::{config::network::soundcloud_media, network};
use reqwest::{Client, header::LOCATION};
use roxmltree::{Document, Node, ParsingOptions};
use std::time::Duration;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/soundcloud/feed.rs"]
mod tests;

const FEEDS: &str = "https://feeds.soundcloud.com";
const BAD_LOCATION: &str = "SoundCloud вернул неверный адрес аудио";
const LIMIT: usize = 4 * 1024 * 1024;

pub(super) struct Media {
    pub(super) track: u64,
    pub(super) user: u64,
    pub(super) duration_ms: u64,
    pub(super) variants: Vec<super::public::Variant>,
}

pub(super) async fn resolve(
    client: &Client,
    media: &Media,
    id: &str,
) -> Result<Option<String>, String> {
    if !links::track(id) || media.track == 0 || media.user == 0 {
        return Err(INVALID.into());
    }
    let url = format!("{FEEDS}/users/soundcloud:users:{}/sounds.rss", media.user);
    let resolve = async {
        let xml = web::fetch(client.get(url), "SoundCloud RSS", LIMIT).await?;
        let track = media.track;
        let id = id.to_owned();
        let found = tokio::task::spawn_blocking(move || enclosure(&xml, track, &id))
            .await
            .map_err(|_| "Ошибка чтения RSS SoundCloud")??;
        let Some(url) = found else {
            return Ok(None);
        };
        redirect(client, &url).await.map(Some)
    };
    tokio::time::timeout(Duration::from_secs(12), resolve)
        .await
        .map_err(|_| "Истекло время ожидания RSS SoundCloud")?
}

fn child<'a, 'input>(node: Node<'a, 'input>, tag: &str) -> Option<Node<'a, 'input>> {
    let mut found = node
        .children()
        .filter(|n| n.has_tag_name(tag) && n.tag_name().namespace().is_none());
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

fn enclosure(xml: &str, track: u64, id: &str) -> Result<Option<String>, String> {
    let options = ParsingOptions {
        nodes_limit: 40_000,
        ..Default::default()
    };
    let doc = Document::parse_with_options(xml, options).map_err(|_| INCOMPLETE)?;
    let rss = child(doc.root(), "rss").ok_or(INCOMPLETE)?;
    let channel = child(rss, "channel").ok_or(INCOMPLETE)?;
    let guid = format!("tag:soundcloud,2010:tracks/{track}");
    let link = format!("https://soundcloud.com/{id}");
    let item = channel.children().find(|item| {
        item.has_tag_name("item")
            && item.tag_name().namespace().is_none()
            && child(*item, "guid").and_then(|n| n.text()) == Some(guid.as_str())
            && child(*item, "link").and_then(|n| n.text()) == Some(link.as_str())
    });
    let Some(item) = item else {
        return Ok(None);
    };
    let audio = child(item, "enclosure").ok_or(INCOMPLETE)?;
    let expected = format!("{FEEDS}/stream/{track}-{}.mp3", id.replace('/', "-"));
    if audio.attribute("type") != Some("audio/mpeg")
        || audio.attribute("url") != Some(expected.as_str())
    {
        return Err(BAD_LOCATION.into());
    }
    Ok(Some(expected))
}

async fn redirect(client: &Client, url: &str) -> Result<String, String> {
    let response = network::get(client.get(url))
        .await
        .map_err(|_| "Не удалось подключиться к SoundCloud RSS")?;
    if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
        return Err(format!("SoundCloud RSS · HTTP {}", response.status()));
    }
    let location = response
        .headers()
        .get(LOCATION)
        .and_then(|h| h.to_str().ok())
        .ok_or(BAD_LOCATION)?;
    media_url(location)
}

fn media_url(location: &str) -> Result<String, String> {
    let url = network::stream_url(location)?;
    if !soundcloud_media(url.domain().ok_or(BAD_LOCATION)?, url.path())
        || url.query().is_none_or(str::is_empty)
        || url.as_str() != location
    {
        return Err(BAD_LOCATION.into());
    }
    Ok(url.into())
}
