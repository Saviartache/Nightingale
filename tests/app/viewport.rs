use super::*;
use iced::advanced::{Layout, Shell, clipboard, layout::Limits, renderer::Headless, widget::Tree};
use iced::widget::Space;
use iced::{Event, Pixels, Point, Rectangle, Renderer, Size, mouse, window};

async fn renderer() -> Renderer {
    <Renderer as Headless>::new(uikit::font::NERD_FONT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("software renderer for virtual rows")
}

fn measure(
    renderer: &Renderer,
    range: Range<usize>,
    row: f32,
    current: (usize, usize),
    on_scroll: fn(usize, usize) -> Msg,
    area: Rectangle,
) -> Vec<Msg> {
    let rows = range.clone().map(|_| Space::new().height(row));
    let mut list: View<'_> =
        virtual_rows(&range, 50, row, current, MAX_VISIBLE, on_scroll, rows).into();
    let mut tree = Tree::new(list.as_widget());
    let widget = list.as_widget_mut();
    let limits = Limits::new(Size::ZERO, Size::new(area.width, f32::INFINITY));
    let node = widget.layout(&mut tree, renderer, &limits);
    assert_eq!(node.size().height, 50.0 * row);
    let mut messages = Vec::new();
    widget.update(
        &mut tree,
        &Event::Window(window::Event::RedrawRequested(iced::time::Instant::now())),
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        renderer,
        &mut clipboard::Null,
        &mut Shell::new(&mut messages),
        &area,
    );
    messages
}

#[tokio::test]
async fn width_changes_and_partial_row_resizes_do_not_rebuild_the_list() {
    let renderer = renderer().await;
    let scroll = |area| measure(&renderer, 6..21, 60.0, (10, 7), Msg::Scroll, area);
    let mut area = Rectangle::new(Point::new(0.0, 607.0), Size::new(720.0, 325.0));
    assert!(scroll(area).is_empty());
    area.width = 1200.0;
    area.height = 359.0;
    assert!(scroll(area).is_empty());
    area.y = 0.0;
    area.height = 1500.0;
    assert!(matches!(scroll(area).as_slice(), [Msg::Scroll(0, 26)]));
}

#[tokio::test]
async fn downloads_and_fullscreen_measure_their_own_viewport() {
    let renderer = renderer().await;
    let area = Rectangle::new(Point::new(0.0, 240.0), Size::new(900.0, 464.0));
    let scroll = |row, action| measure(&renderer, 0..14, row, (0, 10), action, area);
    let downloads = scroll(super::super::DOWNLOAD_ROW, Msg::Scroll);
    assert!(matches!(downloads.as_slice(), [Msg::Scroll(2, 5)]));
    let queue = scroll(crate::app::fullscreen::QUEUE_ROW, |first, visible| {
        Msg::Screen(Action::Scroll(first, visible))
    });
    assert!(matches!(
        queue.as_slice(),
        [Msg::Screen(Action::Scroll(6, 13))]
    ));
}

#[tokio::test]
async fn outside_gutter_preserves_fixed_width_and_short_dialog_height() {
    let renderer = renderer().await;
    let limits = Limits::new(Size::ZERO, Size::new(480.0, 360.0));
    for (content, height) in [(50, 50.0), (200, 120.0)] {
        let rows = Column::new().push(Space::new().width(iced::Fill).height(content));
        let mut list: View<'_> = ScrollList::new(rows)
            .outside(scrollbar::SAFE_PADDING)
            .w(240)
            .h(iced::Shrink)
            .max_height(120)
            .into();
        let mut tree = Tree::new(list.as_widget());
        let node = list.as_widget_mut().layout(&mut tree, &renderer, &limits);
        assert_eq!(node.size(), Size::new(240.0, height));
        assert_eq!(
            node.children()[0].size().width,
            240.0 + scrollbar::SAFE_PADDING
        );
    }
}
