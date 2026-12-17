use super::{key, names};

#[test]
fn recording_separates_artist_credits_from_version_and_video_labels() {
    assert_eq!(
        super::recording("youtube", "Queen", "Bohemian Rhapsody - 2011 Remaster"),
        ("Queen", "Bohemian Rhapsody")
    );
    assert_eq!(
        super::recording("youtube", "Label", "A feat. B — Song (Official Audio)"),
        ("A feat. B", "Song")
    );
    assert_eq!(
        super::recording("spotify", "Artist", "Song - Live"),
        ("Artist", "Song - Live")
    );
    assert_eq!(
        super::recording("local", "", "private - file"),
        ("", "private - file")
    );
}

#[test]
fn collaborations_keep_whole_artist_names_and_drop_topic_suffixes() {
    let artists: Vec<_> = names("  Три дня дождя и MONA feat. X & AC/DC, DJ X - Topic ").collect();
    assert_eq!(artists, ["Три дня дождя", "MONA", "X", "AC/DC", "DJ X"]);
    assert_eq!(key("  АРТИСТ - Topic "), "артист");
    assert_eq!(
        names("A FT. B x C; D").collect::<Vec<_>>(),
        ["A", "B", "C", "D"]
    );
    assert_eq!(names("   ").count(), 0);
}
