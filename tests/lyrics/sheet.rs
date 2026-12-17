use super::*;

#[test]
fn follows_real_timestamps_in_both_directions_and_ignores_section_headers() {
    let sheet = Sheet::from("[Intro]\nFirst\n\n[Verse 1]\nSecond\nThird");
    let times = Some([6_040, 9_200, 15_000].as_slice());
    assert_eq!(sheet.lines, ["First", "Second", "Third"]);
    assert_eq!(sheet.at(4_000, 20_000, times).current, None);
    assert_eq!(sheet.at(6_040, 20_000, times).current, Some(0));
    let moving = sheet.at(9_000, 20_000, times);
    assert_eq!(moving.current, Some(0));
    assert!((0.3..0.7).contains(&moving.progress));
    assert_eq!(sheet.at(9_200, 20_000, times).current, Some(1));
    assert_eq!(sheet.at(20_000, 20_000, times).current, Some(2));
    assert_eq!(sheet.at(7_500, 20_000, times).current, Some(0));
}

#[test]
fn fallback_accounts_for_line_length_breaks_and_late_duration_updates() {
    let sheet = Sheet::from("Short\nA considerably longer line with many words\n\nEnd");
    assert_eq!(sheet.at(0, 60_000, None).current, Some(0));
    assert_eq!(sheet.at(20_000, 60_000, None).current, Some(1));
    assert_eq!(sheet.at(40_000, 60_000, None).current, Some(1));
    assert_eq!(sheet.at(59_000, 60_000, None).current, Some(2));
    assert_eq!(sheet.at(59_000, 120_000, None).current, Some(1));
    assert_eq!(sheet.at(0, 0, None).current, Some(0));
    assert_eq!(sheet.at(u64::MAX, 0, None).current, Some(2));
    assert_eq!(Sheet::from("[Intro]").at(0, 0, None).current, None);
}

#[test]
fn rapid_cues_start_at_rest_and_the_last_line_stays_put() {
    let sheet = Sheet::from("One\nTwo\nThree");
    let times = Some([0, 100, 200].as_slice());
    assert_eq!(sheet.at(100, 300, times).progress, 0.0);
    assert!(sheet.at(190, 300, times).progress > 0.0);
    assert!(!sheet.at(200, 300, times).animate);
    assert!(!sheet.at(0, 30_000, None).animate);
}
