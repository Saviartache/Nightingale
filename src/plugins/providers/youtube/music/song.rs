use super::super::catalog::duration;
use super::{album, column, search::Filter};
use crate::core::Track;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::plugins::providers::youtube) struct Songs;

impl Filter for Songs {
    type Item = Track;

    fn params(self) -> &'static str {
        "EgWKAQIIAWoMEA4QChADEAQQCRAF"
    }

    fn parse(self, row: &Value) -> Option<(String, Track)> {
        let item = &row["musicResponsiveListItemRenderer"];
        let watch = &column(item, 0)["runs"][0]["navigationEndpoint"]["watchEndpoint"];
        let config = &watch["watchEndpointMusicSupportedConfigs"]["watchEndpointMusicConfig"];
        if config["musicVideoType"] != "MUSIC_VIDEO_TYPE_ATV" {
            return None;
        }
        let mut track = album::recording(item)?;
        let runs = column(item, 1)["runs"].as_array()?;
        for run in runs {
            let label = run["text"].as_str()?.trim();
            if label.is_empty() || label.len() > 4096 {
                continue;
            }
            let endpoint = &run["navigationEndpoint"]["browseEndpoint"];
            let context = &endpoint["browseEndpointContextSupportedConfigs"];
            match context["browseEndpointContextMusicConfig"]["pageType"].as_str() {
                Some("MUSIC_PAGE_TYPE_ARTIST") => {
                    if !track.artist.is_empty() {
                        track.artist.push_str(", ");
                    }
                    track.artist.push_str(label);
                    if track.artist.len() > 4096 {
                        return None;
                    }
                }
                Some("MUSIC_PAGE_TYPE_ALBUM") => track.album = label.into(),
                None if let Some(seconds) = duration(label) => {
                    track.duration_ms = seconds.checked_mul(1000)?;
                }
                _ => {}
            }
        }
        if track.artist.is_empty() {
            return None;
        }
        Some((track.source_id.clone(), track))
    }
}
