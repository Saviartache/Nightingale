use super::*;

#[test]
fn width_changes_and_partial_row_resizes_do_not_rebuild_the_list() {
    let start = ListStart {
        height: 6.0 * 60.0,
        row: 60.0,
        current: (10, 7),
        on_scroll: Msg::Scroll,
    };
    let mut area = Rectangle::new(iced::Point::new(0.0, 707.0), Size::new(720.0, 325.0));
    assert!(start.changed(100.0, &area).is_none());
    area.width = 1200.0;
    area.height = 359.0;
    assert!(start.changed(100.0, &area).is_none());
    area.y = 100.0;
    area.height = 1500.0;
    assert!(matches!(
        start.changed(100.0, &area),
        Some(Msg::Scroll(0, 26))
    ));
}

#[test]
fn downloads_and_fullscreen_measure_their_own_viewport() {
    let mut start = ListStart {
        height: 0.0,
        row: 116.0,
        current: (0, 10),
        on_scroll: Msg::Scroll,
    };
    let area = Rectangle::new(iced::Point::new(0.0, 290.0), Size::new(900.0, 464.0));
    assert!(matches!(
        start.changed(50.0, &area),
        Some(Msg::Scroll(2, 5))
    ));
    start.row = crate::app::fullscreen::QUEUE_ROW;
    start.on_scroll = |first, visible| Msg::Screen(Action::Scroll(first, visible));
    assert!(matches!(
        start.changed(50.0, &area),
        Some(Msg::Screen(Action::Scroll(6, 13)))
    ));
}
