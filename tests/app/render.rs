use super::{Cursor, Layout, Limits, Renderer, Size, Tree, View};
use iced::advanced::{Renderer as _, graphics, renderer::Headless};
use iced::{Color, Pixels, Theme};

pub(in crate::app::ui) async fn renderer() -> Renderer {
    graphics::text::font_system()
        .write()
        .unwrap()
        .load_font(uikit::font::NERD_FONT_BYTES.into());
    <Renderer as Headless>::new(uikit::font::NERD_FONT, Pixels(16.0), None)
        .await
        .expect("headless renderer for desktop tests")
}

pub(super) fn snapshot(
    renderer: &mut Renderer,
    mut panel: View<'_>,
    size: Size,
    theme: &Theme,
    scale: u32,
) -> image::RgbaImage {
    let mut tree = Tree::new(panel.as_widget());
    let widget = panel.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, size));
    assert_eq!(node.size(), size);
    renderer.reset(node.bounds());
    widget.draw(
        &tree,
        renderer,
        theme,
        &Default::default(),
        Layout::new(&node),
        Cursor::Unavailable,
        &node.bounds(),
    );
    let pixels = Size::new(size.width as u32 * scale, size.height as u32 * scale);
    let rgba = Headless::screenshot(renderer, pixels, scale as f32, Color::TRANSPARENT);
    image::RgbaImage::from_raw(pixels.width, pixels.height, rgba).unwrap()
}
