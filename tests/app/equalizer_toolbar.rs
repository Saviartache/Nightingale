use super::{CONTROL, Equalizer, WIDTH, gap, toolbar};
use iced::advanced::{
    Layout, Renderer as _, graphics, layout::Limits, renderer::Headless, widget::Tree,
};
use iced::{Color, Size, Theme, mouse::Cursor};

#[tokio::test]
async fn toolbar_controls_share_a_vertical_center_at_normal_and_narrow_widths() {
    let mut renderer = super::super::buttons::renderer().await;
    graphics::text::font_system()
        .write()
        .unwrap()
        .load_font(uikit::font::NERD_FONT_BYTES.into());

    // The full-window overlay and mini player have independent toolbars.
    for width in [WIDTH, 410.0] {
        let size = Size::new(width - 2.0 * gap::MD, CONTROL);
        let mut view = toolbar(Equalizer::default());
        let mut tree = Tree::new(view.as_widget());
        let widget = view.as_widget_mut();
        let node = widget.layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size));
        let layout = Layout::new(&node);
        assert_eq!(layout.bounds().size(), size);
        renderer.reset(layout.bounds());
        widget.draw(
            &tree,
            &mut renderer,
            &Theme::Dark,
            &Default::default(),
            layout,
            Cursor::Unavailable,
            &layout.bounds(),
        );

        let pixels = Size::new((size.width * 2.0) as u32, (size.height * 2.0) as u32);
        let rgba = Headless::screenshot(&mut renderer, pixels, 2.0, Color::TRANSPARENT);
        check_centers(layout, &rgba, pixels.width);
    }
}

fn check_centers(toolbar: Layout<'_>, rgba: &[u8], width: u32) {
    let rows = rgba.chunks_exact(width as usize * 4);
    let mut icons = 0;
    for control in toolbar.children().flat_map(Layout::children) {
        let bounds = control.bounds();
        assert_eq!(bounds.center_y(), toolbar.bounds().center_y());

        // Only the four square icons have symmetric ink. Labels can have descenders.
        if bounds.size() != Size::new(CONTROL, CONTROL) {
            continue;
        }
        icons += 1;
        let left = (bounds.x * 2.0).round() as usize;
        let right = ((bounds.x + bounds.width) * 2.0).round() as usize;
        let painted = |row: &[u8]| {
            row.as_chunks::<4>().0[left..right]
                .iter()
                .any(|p| p[3] > 16)
        };
        let top = rows.clone().position(painted).unwrap();
        let bottom = rows.clone().rev().position(painted).unwrap();
        assert!(top.abs_diff(bottom) <= 2, "{bounds:?} {top} {bottom}");
    }
    assert_eq!(icons, 4);
}
