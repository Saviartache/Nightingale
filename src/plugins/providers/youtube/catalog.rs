mod search;

use super::{bookmark, valid_id};
use crate::core::Track;
use reqwest::Client;
pub(super) use search::Search;
use serde_json::Value;

pub(super) async fn recommendations(client: &Client) -> Result<Vec<Track>, String> {
    let mut page = search::first(client, "official music video").await?;
    page.tracks.truncate(20);
    Ok(page.tracks)
}

pub(super) fn text(field: &Value) -> Option<String> {
    let value = match field["simpleText"].as_str().or_else(|| field.as_str()) {
        Some(value) => value.to_owned(),
        None => field["runs"]
            .as_array()?
            .iter()
            .filter_map(|run| run["text"].as_str())
            .collect::<String>(),
    };
    (!value.trim().is_empty() && value.len() <= 4096).then_some(value)
}

pub(super) fn duration(label: &str) -> Option<u64> {
    let mut fields = label.split(':');
    let mut seconds = fields.next()?.parse::<u64>().ok()?;
    let mut count = 1;
    for field in fields {
        let value = field.parse::<u64>().ok()?;
        if count == 3 || field.len() != 2 || value >= 60 {
            return None;
        }
        seconds = seconds.checked_mul(60)?.checked_add(value)?;
        count += 1;
    }
    (count > 1).then_some(seconds)
}

pub(super) fn lockup(item: &Value) -> Option<Track> {
    if item["contentType"] != "LOCKUP_CONTENT_TYPE_VIDEO" || item["isPlayable"] == false {
        return None;
    }
    let id = item["contentId"].as_str().filter(|id| valid_id(id))?;
    let mut track = bookmark(id);
    let meta = &item["metadata"]["lockupMetadataViewModel"];
    let artist = &meta["metadata"]["contentMetadataViewModel"]["metadataRows"][0]["metadataParts"]
        [0]["text"]["content"];
    track.title = text(&meta["title"]["content"])?;
    track.artist = text(artist)?;
    let image = &item["contentImage"]["thumbnailViewModel"];
    track.duration_ms = image["overlays"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|o| o["thumbnailBottomOverlayViewModel"]["badges"].as_array())
        .flatten()
        .find_map(|badge| duration(badge["thumbnailBadgeViewModel"]["text"].as_str()?))
        .and_then(|secs| secs.checked_mul(1000))
        .unwrap_or_default();
    track.artwork = Some(format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"));
    Some(track)
}

pub(super) fn video(renderer: &Value) -> Option<Track> {
    let id = renderer["videoId"].as_str().filter(|id| valid_id(id))?;
    if renderer["isPlayable"] == false {
        return None;
    }
    let mut track = bookmark(id);
    track.title = text(&renderer["title"])?;
    track.artist = ["shortBylineText", "longBylineText", "ownerText"]
        .iter()
        .find_map(|field| text(&renderer[*field]))?;
    let length = &renderer["lengthSeconds"];
    track.duration_ms = length
        .as_u64()
        .or_else(|| length.as_str()?.parse().ok())
        .or_else(|| duration(&text(&renderer["lengthText"])?))
        .and_then(|seconds| seconds.checked_mul(1000))
        .unwrap_or_default();
    track.artwork = renderer["thumbnail"]["thumbnails"]
        .as_array()
        .and_then(|images| {
            images
                .iter()
                .filter_map(|image| image["url"].as_str())
                .find(|url| url.starts_with("https://i.ytimg.com/") && url.len() <= 4096)
                .map(str::to_owned)
        });
    Some(track)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_video_results_without_promoted_entries_or_repeats() {
        let item = json!({"videoRenderer": {
            "videoId":"abcdefghijk", "title":{"runs":[{"text":"Song "},{"text":"1"}]},
            "ownerText":{"runs":[{"text":"Artist"}]},
            "thumbnail":{"thumbnails":[{"url":"https://i.ytimg.com.invalid/x"}]},
            "lengthText":{"simpleText":"3:05"}
        }});
        let mut next = item.clone();
        next["videoRenderer"]["videoId"] = "ABCDEFGHIJK".into();
        let data = json!({"contents":{"twoColumnSearchResultsRenderer":{"primaryContents":{
            "sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[
                {"adSlotRenderer":next}, item, item, next
            ]}}]}
        }}}});
        let results = search::Results::parse(&data).unwrap();
        let rows = &results.tracks;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Song 1");
        assert_eq!(rows[0].artist, "Artist");
        assert_eq!(rows[0].duration_ms, 185_000);
        assert_eq!(rows[0].artwork, None);
        assert_eq!(results.slice(0, 1).len(), 1);
        assert_eq!(results.slice(1, 2), &rows[1..]);
        assert!(results.slice(3, 10).is_empty());
        assert!(search::Results::parse(&Value::Null).is_err());
    }

    #[test]
    fn duration_rejects_malformed_and_overflowing_values() {
        assert_eq!(duration("1:02:03"), Some(3723));
        for value in ["1", "2:78", "1:03:00:00", "18446744073709551615:01"] {
            assert_eq!(duration(value), None);
        }
    }
}
