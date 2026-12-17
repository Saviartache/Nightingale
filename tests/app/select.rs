use super::{Msg, Select, View};
use uikit::mouse::{Button, Cursor, Event as Mouse, ScrollDelta};
use uikit::testing::{
    Layout, Overlay, Shell, clipboard, layout::Limits, renderer::Headless, widget::Tree,
};
use uikit::{Event, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector};

fn select_last(
    renderer: &Renderer,
    menu: &mut dyn Overlay<Msg, Theme, Renderer>,
    layout: Layout<'_>,
) -> usize {
    let bounds = layout.bounds();
    let position = Point::new(bounds.center_x(), bounds.y + bounds.height - 8.0);
    let mut messages = Vec::new();
    for event in [
        Mouse::WheelScrolled {
            delta: ScrollDelta::Lines { x: 0.0, y: -24.0 },
        },
        Mouse::CursorMoved { position },
        Mouse::ButtonPressed(Button::Left),
    ] {
        menu.update(
            &Event::Mouse(event),
            layout,
            Cursor::Available(position),
            renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
        );
    }
    let [Msg::Limit(selected)] = messages.as_slice() else {
        panic!("expected exactly one selection, got {messages:?}");
    };
    *selected
}

fn open_menu(renderer: &Renderer, count: usize, y: f32, height: f32) -> Rectangle {
    let viewport = Rectangle::with_size(Size::new(470.0, height));
    let mut view: View<'_> = Select::new(1..=count, Some(1), Msg::Limit)
        .height(28.0)
        .menu_max_height(180.0)
        .into();
    let mut tree = Tree::new(view.as_widget());
    let widget = view.as_widget_mut();
    let limits = Limits::new(Size::ZERO, Size::new(173.0, height));
    let offset = Vector::new(16.0, -12.0);
    let node = widget
        .layout(&mut tree, renderer, &limits)
        .move_to(Point::new(20.0, y - offset.y));
    let field = Layout::new(&node);
    assert_eq!(field.bounds().size(), Size::new(173.0, 28.0));
    widget.update(
        &mut tree,
        &Event::Mouse(Mouse::ButtonPressed(Button::Left)),
        field,
        Cursor::Available(field.bounds().center()),
        renderer,
        &mut clipboard::Null,
        &mut Shell::new(&mut Vec::new()),
        &viewport,
    );
    let mut overlay = widget
        .overlay(&mut tree, field, renderer, &viewport, offset)
        .expect("click opens the menu");
    let menu = overlay.as_overlay_mut();
    let node = menu.layout(renderer, viewport.size());
    let bounds = node.bounds();
    assert_eq!(bounds.x, field.bounds().x + offset.x);
    assert_eq!(bounds.width, field.bounds().width);
    assert_eq!(select_last(renderer, menu, Layout::new(&node)), count);
    bounds
}

#[tokio::test]
async fn menus_fit_the_content_and_screen_and_scroll_to_the_last_option() {
    let renderer = <Renderer as Headless>::new(uikit::font::NERD_FONT, Pixels(16.0), None)
        .await
        .expect("headless renderer for desktop tests");
    let down = open_menu(&renderer, 16, 200.0, 480.0);
    assert_eq!(down.y, 200.0 + 28.0 + 4.0);
    assert_eq!(down.height, 180.0);
    let up = open_menu(&renderer, 16, 436.0, 480.0);
    assert_eq!(up.y + up.height, 436.0 - 4.0);
    assert_eq!(up.height, 180.0);
    let mini = open_menu(&renderer, 16, 8.0, 144.0);
    assert_eq!(mini.y, 8.0 + 28.0 + 4.0);
    assert_eq!(mini.y + mini.height, 144.0);
    let one = open_menu(&renderer, 1, 24.0, 480.0);
    let two = open_menu(&renderer, 2, 436.0, 480.0);
    assert_eq!(two.y + two.height, 436.0 - 4.0);
    assert!((24.0..=28.0).contains(&one.height));
    assert!((two.height - 2.0 * one.height).abs() < 0.01);
}
