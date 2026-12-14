use super::*;
use lofty::config::WriteOptions;
use lofty::prelude::TagExt;
use lofty::tag::{Tag, TagType};

#[test]
fn follows_repeated_lrc_lines_and_seeks_with_subsecond_accuracy() {
    let lines = parse(
        "\u{feff}[ar:Artist]\r\n[offset:+200]\r\n[00:02.03][01:00.005]Припев\n[00:00.5]Начало",
    )
    .unwrap();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].text, "Начало");
    assert_eq!(lines[1].text, "Припев");
    assert_eq!(lines[2].text, "Припев");
    assert_eq!(active(&lines, 299), None);
    assert_eq!(active(&lines, 300), Some(0));
    assert_eq!(active(&lines, 1830), Some(1));
    assert_eq!(active(&lines, 59805), Some(2));
    assert_eq!(active(&lines, 1829), Some(0));
}

#[test]
fn keeps_plain_text_without_guessing_timing() {
    let lines = parse(" [Verse 1]\r\nFirst line\n\nLast line ").unwrap();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].text, "[Verse 1]");
    assert_eq!(lines[2].text, "Last line");
    assert_eq!(active(&lines, u64::MAX), None);
    assert!(parse("  \n\t").unwrap().is_empty());
}

#[test]
fn handles_malformed_times_and_bounds_expanded_lyrics() {
    for bad in [
        "12:60",
        "00:20.ab",
        "aa:00",
        "1:2.0000",
        "9999999999999999:00",
        "+1:00",
        "00:+1",
        "00:10.",
    ] {
        assert_eq!(timestamp(bad), None);
    }
    let repeated = format!("{}{}", "[00:01]".repeat(512), "x".repeat(1024));
    assert!(parse(&repeated).is_err());
    assert!(parse(&"x\n".repeat(MAX_LINES + 1)).is_err());
}

#[tokio::test]
async fn reads_embedded_lyrics_from_a_library_copy_offline() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::at(dir.path().into()).unwrap();
    let path = format!("music/{}.wav", "0".repeat(64));
    let file = storage.resolve(&path).unwrap();
    std::fs::write(&file, crate::library::tests::wav()).unwrap();
    let mut tag = Tag::new(TagType::Id3v2);
    tag.insert_text(ItemKey::UnsyncLyrics, "[00:01.00]Строка".into());
    tag.save_to_path(file, WriteOptions::default()).unwrap();
    let track = Track {
        provider: "youtube".into(),
        local_path: Some(path),
        ..Default::default()
    };
    let lines = load(storage, reqwest::Client::new(), track, false)
        .await
        .unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text, "Строка");
    assert_eq!(lines[0].start_ms, Some(1000));
}

#[tokio::test]
async fn disabled_provider_never_resolves_captions_and_local_paths_stay_in_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::at(dir.path().into()).unwrap();
    let client = reqwest::Client::new();
    let mut track = Track {
        provider: "youtube".into(),
        id: "youtube:invalid".into(),
        source_id: "invalid".into(),
        ..Default::default()
    };
    let lines = load(storage.clone(), client.clone(), track.clone(), false)
        .await
        .unwrap();
    assert!(lines.is_empty());
    #[cfg(feature = "youtube")]
    assert!(
        load(storage.clone(), client.clone(), track.clone(), true)
            .await
            .is_err()
    );
    track.local_path = Some("music/../config.json".into());
    assert!(load(storage, client, track, false).await.is_err());
}
