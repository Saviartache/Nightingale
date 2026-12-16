use super::super::{bookmark, catalog::duration, valid_id};
use super::{BROWSE, CatalogKind, CatalogPage, Cursors, INVALID, column, request, text, valid};
use crate::core::Track;
use reqwest::Client;
use serde_json::{Value, json};

const LIMIT: usize = 500;
const TOO_LARGE: &str = "В альбоме YouTube Music больше 500 треков";
const INCOMPLETE: &str = "Не все треки альбома доступны в YouTube Music";

pub(super) async fn read(client: &Client, data: Value) -> Result<CatalogPage, String> {
    let columns = &data["contents"]["twoColumnBrowseResultsRenderer"];
    let header = &columns["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]["contents"]
        [0]["musicResponsiveHeaderRenderer"];
    let mut album = CatalogPage {
        title: text(&header["title"]).ok_or(INVALID)?,
        subtitle: text(&header["straplineTextOne"]).unwrap_or_default(),
        ..Default::default()
    };
    let expected = header["secondSubtitle"]["runs"][0]["text"]
        .as_str()
        .and_then(|label| label.split_whitespace().next()?.parse::<usize>().ok());
    if expected.is_some_and(|count| count > LIMIT) {
        return Err(TOO_LARGE.into());
    }
    let mut cursors = Cursors::default();
    let sections = columns["secondaryContents"]["sectionListRenderer"]["contents"]
        .as_array()
        .ok_or(INVALID)?;
    for shelf in sections.iter().filter_map(|s| s.get("musicShelfRenderer")) {
        let mut next = append(&mut album, shelf, &mut cursors)?;
        while let Some(token) = next {
            let page = request(client, BROWSE, json!({"continuation":token})).await?;
            let more = &page["continuationContents"]["musicShelfContinuation"];
            next = append(&mut album, more, &mut cursors)?;
        }
    }
    if album.tracks.is_empty() || expected.is_some_and(|count| count != album.tracks.len()) {
        return Err(INCOMPLETE.into());
    }
    Ok(album)
}

fn append(
    album: &mut CatalogPage,
    shelf: &Value,
    cursors: &mut Cursors,
) -> Result<Option<String>, String> {
    let rows = shelf["contents"].as_array().ok_or(INVALID)?;
    if rows.len() > LIMIT - album.tracks.len() {
        return Err(TOO_LARGE.into());
    }
    for row in rows {
        let song = track(row, &album.subtitle, &album.title).ok_or(INCOMPLETE)?;
        album.tracks.push(song);
    }
    cursors.next(shelf)
}

pub(super) fn track(row: &Value, artist: &str, album: &str) -> Option<Track> {
    let item = &row["musicResponsiveListItemRenderer"];
    let mut track = recording(item)?;
    track.artist = text(column(item, 1)).unwrap_or_else(|| artist.to_owned());
    track.album = if album.is_empty() {
        (2..=3)
            .find_map(|index| {
                let column = column(item, index);
                let id = column["runs"][0]["navigationEndpoint"]["browseEndpoint"]["browseId"]
                    .as_str()?;
                valid(CatalogKind::Album, id).then(|| text(column))?
            })
            .unwrap_or_default()
    } else {
        album.to_owned()
    };
    let length = &item["fixedColumns"][0]["musicResponsiveListItemFixedColumnRenderer"]["text"];
    track.duration_ms = text(length)
        .and_then(|label| duration(&label))
        .and_then(|secs| secs.checked_mul(1000))
        .unwrap_or_default();
    Some(track)
}

pub(super) fn recording(item: &Value) -> Option<Track> {
    if item["musicItemRendererDisplayPolicy"] == "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT"
        || item["isPlayable"] == false
    {
        return None;
    }
    let title = column(item, 0);
    let watch = title["runs"][0]["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str();
    let id = item["playlistItemData"]["videoId"]
        .as_str()
        .or(watch)
        .filter(|id| valid_id(id) && watch.is_none_or(|other| other == *id))?;
    let mut track = bookmark(id);
    track.title = text(title)?;
    Some(track)
}
