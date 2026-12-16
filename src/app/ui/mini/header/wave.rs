use super::{MediaKey, Msg, Player, View};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::time::Instant;
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, window};
use uikit::{Sizable, widgets::Waveform};

#[cfg(test)]
#[path = "../../../../../tests/app/mini_wave.rs"]
mod tests;

pub(super) fn view(peaks: &[f32], position: f32, seek: Option<u64>) -> View<'_> {
    let mut control = Waveform::new(peaks, position).h(17.0);
    if let Some(duration) = seek {
        control = control.on_seek(move |fraction| {
            let ms = (f64::from(fraction) * duration as f64).round() as u64;
            Msg::Player(Player::Key(MediaKey::Seek(ms)))
        });
    }
    Element::new(Wave {
        control,
        peaks,
        position,
    })
}

struct Wave<'a> {
    control: Waveform<'a, Msg>,
    peaks: &'a [f32],
    position: f32,
}

#[derive(Default)]
struct Motion {
    values: Vec<f32>,
    last: Option<Instant>,
}

impl Motion {
    // Animate only bar heights. Neither the playhead nor the seek target is interpolated.
    fn advance(&mut self, peaks: &[f32], now: Instant) -> bool {
        self.values.resize(peaks.len(), 0.0);
        let step = self.last.map_or(1.0 / 8.0, |last| {
            now.saturating_duration_since(last).as_secs_f32() * 8.0
        });
        let mut moving = false;
        for (height, &target) in self.values.iter_mut().zip(peaks) {
            let delta = target - *height;
            if delta.abs() > step {
                *height += step.copysign(delta);
                moving = true;
            } else {
                *height = target;
            }
        }
        self.last = moving.then_some(now);
        moving
    }
}

impl Widget<Msg, Theme, Renderer> for Wave<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Motion>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Motion::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(
            &self.control as &dyn Widget<Msg, Theme, Renderer>,
        )]
    }

    fn diff(&self, tree: &mut Tree) {
        self.control.diff(&mut tree.children[0]);
    }

    fn size(&self) -> Size<Length> {
        self.control.size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.control.layout(&mut tree.children[0], renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let motion = tree.state.downcast_mut::<Motion>();
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && motion.advance(self.peaks, *now)
        {
            shell.request_redraw();
        }
        self.control.update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.control
            .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let values = &tree.state.downcast_ref::<Motion>().values;
        Waveform::<Msg>::new(values, self.position).draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }
}
