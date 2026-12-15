use super::{COVER, DURATION_WIDTH, Msg, TRACK_ROW, View, gap, radius};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer};
use iced::time::{Duration, Instant};
use iced::{Border, Color, Element, Event, Fill, Length, Rectangle, Renderer, Size, Theme, window};
use uikit::control::CONTROL_HEIGHT;
use uikit::{color, skeleton};

const FRAME: Duration = Duration::from_millis(40);
const WIDTHS: [(f32, f32); 3] = [(0.76, 0.42), (0.54, 0.34), (0.67, 0.48)];

pub(super) fn rows(count: usize) -> View<'static> {
    Element::new(Placeholders(count))
}

struct Placeholders(usize);

impl Widget<Msg, Theme, Renderer> for Placeholders {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Self>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Instant::now())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Fill, Length::Fixed(self.0 as f32 * TRACK_ROW))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Fill, self.size().height)
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && layout.bounds().intersects(viewport)
        {
            shell.request_redraw_at(*now + FRAME);
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let elapsed = tree.state.downcast_ref::<Instant>().elapsed().as_secs_f32();
        let base = skeleton::tone(theme.extended_palette().is_dark);
        let tint = color::mix(base, theme.palette().primary, 0.4);
        for i in 0..self.0 {
            let y = bounds.y + i as f32 * TRACK_ROW;
            if y >= clip.y + clip.height || y + TRACK_ROW > bounds.y + bounds.height {
                break;
            }
            if y + TRACK_ROW <= clip.y {
                continue;
            }
            let phase = elapsed * 3.6 - i as f32 * 0.65;
            let tone = color::with_alpha(tint, base.a * (1.65 + 0.45 * phase.sin()));
            let row = Rectangle {
                y,
                height: TRACK_ROW,
                ..bounds
            };
            draw_row(renderer, row, WIDTHS[i % WIDTHS.len()], tone);
        }
    }
}

fn draw_row(renderer: &mut Renderer, row: Rectangle, widths: (f32, f32), tone: Color) {
    let mut bar = |x, dy, width, height, corner: f32| {
        let bounds = Rectangle {
            x: row.x + x,
            y: row.center_y() + dy - height / 2.0,
            width,
            height,
        };
        let border = Border::default().rounded(corner);
        let quad = renderer::Quad {
            bounds,
            border,
            ..Default::default()
        };
        renderer.fill_quad(quad, tone);
    };
    let side = CONTROL_HEIGHT;
    let cover = side + gap::SM;
    let text = cover + COVER + gap::SM + gap::XS;
    bar(0.0, 0.0, side, side, radius::CONTROL);
    bar(cover, 0.0, COVER, COVER, radius::CONTROL);
    let mut end = row.width;
    let action = 2.0 * side - gap::SM;
    let actions = [side, side, action, action, side];
    let needed = actions.iter().sum::<f32>() + 4.0 * gap::SM;
    if row.width - text - DURATION_WIDTH - needed >= 120.0 {
        let height = side - gap::SM;
        for (index, width) in actions.into_iter().enumerate() {
            end -= width;
            bar(end + gap::XS, 0.0, width - gap::SM, height, radius::CONTROL);
            if index > 0 {
                end -= gap::SM;
            }
        }
    }
    let duration = end - DURATION_WIDTH;
    let space = (duration - text - gap::SM).max(0.0);
    bar(text, -10.0, space * widths.0, 12.0, radius::TIGHT);
    bar(text, 11.0, space * widths.1, 9.0, radius::TIGHT);
    bar(duration + gap::SM, 0.0, 32.0, 10.0, radius::TIGHT);
}
