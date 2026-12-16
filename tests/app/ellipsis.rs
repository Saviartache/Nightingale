use super::*;
use uikit::widgets::ellipsis::truncate;

fn fit(input: &str, width: usize) -> String {
    truncate(input, graphemes, |label| {
        (label.graphemes(true).count() <= width).then(|| label.to_owned())
    })
}

#[test]
fn middle_ellipsis_preserves_both_ends_and_whole_graphemes() {
    assert_eq!(fit("Запись", 6), "Запись");
    assert_eq!(fit("0123456789", 7), "01...89");
    assert_eq!(fit("👩‍🎤а\u{301}бвгдежз", 7), "👩‍🎤а\u{301}...жз");
    assert_eq!(fit("Track title", 3), "...");
    assert_eq!(fit("Track title", 2), "");
    assert_eq!(fit("One\nline", 10), "One line");
}

#[test]
fn fallback_font_widths_are_measured_before_drawing() {
    let label = truncate("曲1234567曲", graphemes, |candidate| {
        let width: usize = candidate
            .chars()
            .map(|c| if c == '曲' { 3 } else { 1 })
            .sum();
        (width <= 9).then(|| candidate.to_owned())
    });
    assert_eq!(label, "曲...曲");
}
