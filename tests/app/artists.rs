use super::{key, names};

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
