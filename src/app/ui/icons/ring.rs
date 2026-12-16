use super::{Msg, View};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer};
use iced::time::{Duration, Instant};
use iced::{Element, Event, Fill, Length, Rectangle, Renderer, Size, Theme, border, window};
use std::f32::consts::TAU;

const FRAME: Duration = Duration::from_millis(40);
const DOTS: usize = 12;

pub(super) fn view() -> View<'static> {
    Element::new(Ring)
}

struct Ring;

#[derive(Default)]
struct Motion {
    start: Option<Instant>,
    phase: f32,
}

impl Widget<Msg, Theme, Renderer> for Ring {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Motion>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Motion::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Fill, Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Fill, Fill)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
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
            let motion = tree.state.downcast_mut::<Motion>();
            let elapsed = now.duration_since(*motion.start.get_or_insert(*now));
            motion.phase = elapsed.subsec_millis() as f32 * (TAU / 1000.0);
            shell.request_redraw_at(*now + FRAME);
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if !bounds.intersects(viewport) {
            return;
        }
        let center = bounds.center();
        let side = bounds.height.min(bounds.width);
        let radius = side * 0.4;
        let dot = side * 0.1;
        let (x, y) = tree.state.downcast_ref::<Motion>().phase.sin_cos();
        for i in 0..DOTS {
            let (sin, cos) = (TAU * i as f32 / DOTS as f32).sin_cos();
            let intensity = (sin * x + cos * y + 1.0) * 0.5;
            let color = style
                .text_color
                .scale_alpha(0.18 + 0.82 * intensity.powi(3));
            let quad = renderer::Quad {
                bounds: Rectangle {
                    x: center.x + radius * sin - dot * 0.5,
                    y: center.y - radius * cos - dot * 0.5,
                    width: dot,
                    height: dot,
                },
                border: border::rounded(dot * 0.5),
                ..Default::default()
            };
            renderer.fill_quad(quad, color);
        }
    }
}
