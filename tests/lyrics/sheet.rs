use super::*;

#[test]
fn follows_real_timestamps_in_both_directions_and_ignores_section_headers() {
    let sheet = Sheet::from("[Intro]\nFirst\n\n[Verse 1]\nSecond\nThird");
    let times = Some([6_040, 9_200, 15_000].as_slice());
    assert_eq!(sheet.lines, ["First", "Second", "Third"]);
    assert_eq!(sheet.at(4_000, times).current, None);
    assert_eq!(sheet.at(6_040, times).current, Some(0));
    let moving = sheet.at(9_000, times);
    assert_eq!(moving.current, Some(0));
    assert!((0.3..0.7).contains(&moving.progress));
    assert_eq!(sheet.at(9_200, times).current, Some(1));
    assert_eq!(sheet.at(20_000, times).current, Some(2));
    assert_eq!(sheet.at(7_500, times).current, Some(0));
}

#[test]
fn missing_or_incomplete_timing_never_advances_the_sheet() {
    let sheet = Sheet::from("Short\nA considerably longer line with many words\n\nEnd");
    for position in [0, 20_000, 59_000, 146_000, u64::MAX] {
        for times in [None, Some([500, 5_000].as_slice())] {
            let cue = sheet.at(position, times);
            assert_eq!(cue.current, Some(0));
            assert_eq!(cue.progress, 0.);
            assert!(!cue.animate);
        }
    }
    assert_eq!(Sheet::from("[Intro]").at(0, None).current, None);
}

#[test]
fn rapid_cues_start_at_rest_and_the_last_line_stays_put() {
    let sheet = Sheet::from("One\nTwo\nThree");
    let times = Some([0, 100, 200].as_slice());
    assert_eq!(sheet.at(100, times).progress, 0.0);
    assert!(sheet.at(190, times).progress > 0.0);
    assert!(!sheet.at(200, times).animate);
}
