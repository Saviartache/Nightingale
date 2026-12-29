use crate::core::Track;
use crate::plugins::providers::hitmo::artist::Recordings;

fn song(id: u64, title: &str, seconds: u64) -> Track {
    Track {
        id: format!("hitmo:{id}"),
        title: title.into(),
        artist: "Джизус".into(),
        duration_ms: seconds * 1000,
        ..Track::default()
    }
}

#[test]
fn album_copies_replace_renamed_entries_of_the_general_list() {
    let mut found = Recordings::new(["Психо 47", "Проводник"].into_iter());
    found.extend([song(1, "Ван Гог", 96), song(2, "Луна", 188)]);
    found.extend([
        song(1, "Ван Гог", 96),
        song(3, "ван гог (Психо 47 2019)", 96),
        song(4, "Луна (2025)", 188),
        song(5, "Верь", 150),
    ]);
    let ids: Vec<_> = found.tracks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["hitmo:1", "hitmo:2", "hitmo:5"]);
}

#[test]
fn different_versions_of_a_song_are_kept() {
    let mut found = Recordings::new(["Проводник"].into_iter());
    let mut cover = song(6, "Луна", 188);
    cover.artist = "Другой".into();
    found.extend([
        song(1, "Луна", 188),
        song(2, "Луна", 190),
        song(3, "Луна (Remix 2024)", 188),
        song(4, "Луна (Acoustic)", 188),
        song(5, "Луна (15)", 188),
        cover,
    ]);
    assert_eq!(found.tracks.len(), 6);
}
