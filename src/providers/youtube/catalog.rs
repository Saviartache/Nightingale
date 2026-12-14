use reqwest::{Client, Url};
use serde_json::Value;

use super::{bookmark, page, valid_id};
use crate::core::Track;

const SEARCH_PATH: &str =
    "/contents/twoColumnSearchResultsRenderer/primaryContents/sectionListRenderer/contents";

pub(super) async fn search(
    client: &Client,
    query: &str,
    limit: usize,
) -> Result<Vec<Track>, String> {
    let query = query.trim();
    if limit == 0 || query.is_empty() {
        return Ok(Vec::new());
    }
    if query.len() > 1024 || query.chars().any(char::is_control) {
        return Err("Недопустимый поисковый запрос".into());
    }
    let mut url = Url::parse("https://www.youtube.com/results").expect("static URL");
    url.query_pairs_mut().append_pair("search_query", query);
    page::initial(client, url, move |data| results(data, limit.min(50))).await
}

pub(super) async fn recommendations(client: &Client) -> Result<Vec<Track>, String> {
    search(client, "official music video", 20).await
}

fn results(data: &Value, limit: usize) -> Result<Vec<Track>, String> {
    let sections = data
        .pointer(SEARCH_PATH)
        .and_then(Value::as_array)
        .ok_or("YouTube не вернул страницу результатов")?;
    let mut tracks = Vec::new();
    for section in sections {
        let Some(items) = section["itemSectionRenderer"]["contents"].as_array() else {
            continue;
        };
        for item in items {
            if let Some(track) = video(&item["videoRenderer"])
                && !tracks.iter().any(|other: &Track| other.id == track.id)
            {
                tracks.push(track);
                if tracks.len() == limit {
                    return Ok(tracks);
                }
            }
        }
    }
    Ok(tracks)
}

fn text(field: &Value) -> Option<String> {
    let value = match field["simpleText"].as_str() {
        Some(value) => value.to_owned(),
        None => field["runs"]
            .as_array()?
            .iter()
            .filter_map(|run| run["text"].as_str())
            .collect::<String>(),
    };
    (!value.trim().is_empty() && value.len() <= 4096).then_some(value)
}

fn duration(label: &str) -> Option<u64> {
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
        let rows = results(&data, 20).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Song 1");
        assert_eq!(rows[0].artist, "Artist");
        assert_eq!(rows[0].duration_ms, 185_000);
        assert_eq!(rows[0].artwork, None);
        assert_eq!(results(&data, 1).unwrap().len(), 1);
        assert!(results(&Value::Null, 20).is_err());
    }

    #[test]
    fn duration_rejects_malformed_and_overflowing_values() {
        assert_eq!(duration("1:02:03"), Some(3723));
        for value in ["1", "2:78", "1:03:00:00", "18446744073709551615:01"] {
            assert_eq!(duration(value), None);
        }
    }
}
