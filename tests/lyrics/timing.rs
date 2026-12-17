use super::{endpoint, parse};
use serde_json::json;

fn timings(lrc: &str, lines: &[&str]) -> Option<Vec<u64>> {
    let response = json!({
        "trackName": "Song",
        "artistName": "Singer",
        "instrumental": false,
        "duration": 120.0,
        "syncedLyrics": lrc,
    });
    parse(
        &response.to_string(),
        "Song",
        "Singer",
        120_000,
        &lines
            .iter()
            .map(|line| line.to_string())
            .collect::<Vec<_>>(),
    )
}

#[test]
fn endpoint_requests_only_track_metadata_and_rounds_known_duration() {
    let url = endpoint("R&B (Official Video)", "Band - Topic", 119_501).unwrap();
    assert_eq!(
        url.as_str(),
        "https://lrclib.net/api/get?track_name=R%26B&artist_name=Band&duration=120"
    );
    let url = endpoint("Song", "Band", 0).unwrap();
    assert!(!url.as_str().contains("duration"));
    assert!(endpoint("Song", "Band", u64::MAX).is_none());
    assert!(endpoint("Song", "", 0).is_none());
    assert!(endpoint("https://example.org/song?token=x", "Band", 0).is_none());
}

#[test]
fn preserves_intro_breaks_and_repeated_sections_with_normalized_punctuation() {
    let lrc = "[ti:Song]\n[00:44.75] Елка!\n[00:53.4] Маяк\n[00:59.00] \n\
               [01:29.005] Елка\n[01:33] Весна\n[02:00.15] ";
    assert_eq!(
        timings(lrc, &["Ёлка", "МАЯК!", "Ёлка", "Весна"]),
        Some(vec![44_750, 53_400, 89_005, 93_000])
    );
}

#[test]
fn reconciles_splits_joins_and_short_adlibs_without_moving_known_cues() {
    let lrc = "[00:05] Blue Moon\n[00:11] Sky\n[00:13] Day\n[00:19] Stars";
    assert_eq!(
        timings(lrc, &["Blue", "Moon", "Sky Day", "Oh!", "Stars"]),
        Some(vec![5_000, 8_000, 11_000, 15_000, 19_000])
    );
}

#[test]
fn missing_intro_and_outro_lines_stay_near_the_vocals() {
    let lrc = "[00:45] Blue\n[00:50] Sky\n[00:55] Stars";
    let lines = ["One!", "Blue", "Sky", "Stars", "Two!"];
    assert_eq!(
        timings(lrc, &lines),
        Some(vec![41_000, 45_000, 50_000, 55_000, 59_000])
    );
    assert!(timings("[00:00] Blue\n[00:03] Sky", &["Oh!", "Blue", "Sky"]).is_none());
}

#[test]
fn refuses_unusable_data_and_unrelated_lyrics() {
    let lines = ["Blue", "Sky", "Stars"];
    for lrc in [
        "",
        "[00:01] Wrong\n[00:03] Lyrics\n[00:05] Stars",
        "[00:02] Blue\n[00:01] Sky\n[00:03] Stars",
        "[00:98] Blue\n[00:99] Sky\n[01:00] Stars",
        "[00:01] Blue\n[01:05] Sky\n[03:00] Stars",
        "[00:01] Blue\n[00:01] Sky\n[00:01] Stars",
        "[999999999999999:12] Blue\n[00:03.x] Sky",
        &"x".repeat(65_537),
    ] {
        assert!(timings(lrc, &lines).is_none());
    }
}

#[test]
fn incomplete_timestamps_do_not_invent_a_tempo_for_a_missing_verse() {
    let lrc = "[00:05] Dawn\n[00:08] Rain\n[00:12] Snow\n[00:42] Light\n[00:45] Stars";
    let partial = ["Dawn", "Rain", "Snow", "A", "B", "C", "Light", "Stars"];
    assert!(timings(lrc, &partial).is_none());
    let tail = ["Dawn", "Rain", "Snow", "Light", "Stars", "A", "B", "C"];
    assert!(timings(lrc, &tail).is_none());
    let interlude = ["Dawn", "Rain", "Snow", "Oh!", "Light", "Stars"];
    assert!(timings(lrc, &interlude).is_none());
    let break_marker = "[00:05] Dawn\n[00:08] Rain\n[00:10]\n[00:16] Stars";
    assert!(timings(break_marker, &["Dawn", "Rain", "Oh!", "Stars"]).is_none());
    let untimed_verse = "[00:05] Dawn Rain Snow Light\n[00:42] Stars";
    assert!(timings(untimed_verse, &["Dawn", "Rain", "Snow", "Light", "Stars"]).is_none());
}

#[test]
fn variant_spelling_uses_the_line_timestamp_even_after_an_instrumental() {
    let lrc = "[00:05] Dawn\n[00:08]\n[00:35] My favourite colour\n[00:39] Stars";
    assert_eq!(
        timings(lrc, &["Dawn", "My favorite colour", "Stars"]),
        Some(vec![5_000, 35_000, 39_000])
    );
}

#[test]
fn mismatched_refrains_and_partial_words_are_not_timing_anchors() {
    let lrc = "[00:05] Stars\n[00:12] Skylight\n[00:19] Moonlight";
    assert!(timings(lrc, &["Star", "Sky", "Moon"]).is_none());
    let lrc = "[00:02] Start\n[00:12] Day\n[00:24] Night\n[00:42] Dawn\n[00:48] End";
    assert!(timings(lrc, &["Start", "Dawn", "End"]).is_none());
}

#[test]
fn rejects_wrong_record_or_duration_even_if_the_words_match() {
    let response = json!({
        "trackName": "Song",
        "artistName": "Singer",
        "instrumental": false,
        "duration": 120,
        "syncedLyrics": "[00:12] Blue\n[00:16] Sky",
    })
    .to_string();
    let lines = ["Blue".to_owned(), "Sky".to_owned()];
    let read = |title, artist, duration| parse(&response, title, artist, duration, &lines);
    assert_eq!(read("Song", "Singer", 0), Some(vec![12_000, 16_000]));
    assert!(read("Song", "Singer", 130_000).is_none());
    assert!(read("Song", "Other", 120_000).is_none());
    assert!(read("Song (Live)", "Singer", 120_000).is_none());
    assert!(parse("{}", "Song", "Singer", 120_000, &lines).is_none());
}
