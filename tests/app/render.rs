use super::{Cursor, Id, Layout, Limits, Mouse, Operation, Rectangle, Renderer, Size, Tree, View};
use iced::advanced::{Renderer as _, Shell, clipboard, graphics, renderer::Headless};
use iced::time::{Duration, Instant};
use iced::{Color, Event, Pixels, Theme, window};

#[derive(Default)]
pub(super) struct Labels(pub(super) Vec<(String, Rectangle)>);

impl Operation for Labels {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn text(&mut self, _: Option<&Id>, bounds: Rectangle, text: &str) {
        self.0.push((text.to_owned(), bounds));
    }
}

pub(super) fn labels(renderer: &Renderer, mut panel: View<'_>, area: Size) -> Labels {
    let mut tree = Tree::new(panel.as_widget());
    let widget = panel.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, area));
    let mut labels = Labels::default();
    widget.operate(&mut tree, Layout::new(&node), renderer, &mut labels);
    labels
}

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
    panel: View<'_>,
    size: Size,
    theme: &Theme,
    scale: u32,
) -> image::RgbaImage {
    let start = [(0, Cursor::Unavailable)];
    let [(frame, _)] = snapshots(renderer, panel, size, theme, scale, start);
    frame
}

pub(super) fn snapshots<const N: usize>(
    renderer: &mut Renderer,
    panel: View<'_>,
    size: Size,
    theme: &Theme,
    scale: u32,
    frames: [(u64, Cursor); N],
) -> [(image::RgbaImage, window::RedrawRequest); N] {
    snapshots_with_mouse(
        renderer,
        panel,
        size,
        theme,
        scale,
        frames.map(|(ms, cursor)| (ms, cursor, None)),
    )
}

pub(super) fn snapshots_with_mouse<const N: usize>(
    renderer: &mut Renderer,
    mut panel: View<'_>,
    size: Size,
    theme: &Theme,
    scale: u32,
    frames: [(u64, Cursor, Option<Mouse>); N],
) -> [(image::RgbaImage, window::RedrawRequest); N] {
    let mut tree = Tree::new(panel.as_widget());
    let widget = panel.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, size));
    assert_eq!(node.size(), size);
    let pixels = Size::new(size.width as u32 * scale, size.height as u32 * scale);
    let start = Instant::now();
    frames.map(|(ms, cursor, mouse)| {
        let now = start + Duration::from_millis(ms);
        let mut messages = Vec::new();
        let mut request = window::RedrawRequest::Wait;
        let redraw = Event::Window(window::Event::RedrawRequested(now));
        for event in mouse.map(Event::Mouse).into_iter().chain([redraw]) {
            // Mouse capture must not carry over to the redraw event.
            let mut shell = Shell::new(&mut messages);
            widget.update(
                &mut tree,
                &event,
                Layout::new(&node),
                cursor,
                renderer,
                &mut clipboard::Null,
                &mut shell,
                &node.bounds(),
            );
            request = request.min(shell.redraw_request());
        }
        renderer.reset(node.bounds());
        widget.draw(
            &tree,
            renderer,
            theme,
            &Default::default(),
            Layout::new(&node),
            cursor,
            &node.bounds(),
        );
        let rgba = Headless::screenshot(renderer, pixels, scale as f32, Color::TRANSPARENT);
        let frame = image::RgbaImage::from_raw(pixels.width, pixels.height, rgba).unwrap();
        (frame, request)
    })
}
