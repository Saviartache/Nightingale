mod history;
mod matte;
mod morph;
mod pipeline;
mod tuning;

#[cfg(test)]
#[path = "../../../../../tests/app/fullscreen_motion.rs"]
mod tests;

use super::{Model, Msg, View, album};
use crate::core::engine::Levels;
use crate::storage::PixelGrid;
use iced::mouse::Cursor;
use iced::time::{Duration, Instant};
use iced::widget::{image, shader};
use iced::{Color, Event, Fill, Point, Rectangle, mouse, touch, window};
use morph::{Artwork, LAYERS, Morph};

pub(super) const INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 60);
const MAX_RIPPLES: usize = 8;
const RIPPLE_LIFETIME: Duration = Duration::from_millis(600);
const MAX_RIPPLE_RADIUS: f32 = 180.0;

struct Ripple {
    origin: Point,
    start: Option<Instant>,
    radius: f32,
    gain: f32,
}

impl Ripple {
    fn advance(&mut self, now: Instant, bounds: Rectangle) -> bool {
        let age = now.duration_since(*self.start.get_or_insert(now));
        if age >= RIPPLE_LIFETIME {
            return false;
        }
        let progress = age.div_duration_f32(RIPPLE_LIFETIME);
        let limit = (bounds.width.min(bounds.height) * 0.32).min(MAX_RIPPLE_RADIUS);
        self.radius = progress * limit;
        let remaining = 1.0 - progress;
        self.gain = remaining * remaining * (3.0 - 2.0 * remaining);
        true
    }

    fn uniform(&self) -> [f32; 4] {
        [self.origin.x, self.origin.y, self.radius, self.gain]
    }
}

pub(super) fn view(
    model: &Model,
    corner: f32,
    accent: Option<Color>,
    slot: album::Slot,
) -> View<'static> {
    let cover = model
        .player
        .queue
        .current()
        .and_then(|track| model.artwork.thumbnail(track));
    shader(Grid {
        cover,
        slot,
        levels: model.native.levels(),
        revision: model.native.revision(),
        options: model.config.pixel_grid,
        accent,
        corner,
        queue: model.fullscreen.queue_open,
    })
    .width(Fill)
    .height(Fill)
    .into()
}

struct Grid {
    cover: Option<image::Handle>,
    slot: album::Slot,
    levels: Levels,
    revision: u64,
    options: PixelGrid,
    accent: Option<Color>,
    corner: f32,
    queue: bool,
}

enum Response {
    Idle,
    Thinking,
    Processing,
    Active,
}

impl Response {
    fn from_audio([low, mid, high, attack]: [f32; 4]) -> Self {
        match low.max(mid).max(high).max(attack) {
            ..0.02 => Self::Idle,
            ..0.28 => Self::Thinking,
            ..0.60 => Self::Processing,
            _ => Self::Active,
        }
    }

    fn easing(self, dt: f32) -> f32 {
        // Ease slowly back to rest, but follow a percussion attack closely.
        let rate = match self {
            Self::Idle => 9.0,
            Self::Thinking => 16.0,
            Self::Processing => 22.0,
            Self::Active => 32.0,
        };
        1.0 - (-rate * dt).exp()
    }
}

#[derive(Default)]
struct Motion {
    last: Option<Instant>,
    next: Option<Instant>,
    morph: Option<Morph>,
    album: album::Position,
    phases: [f64; 3],
    bend: [f32; 3],
    revision: u64,
    audio: [f32; 4],
    history: history::History,
    ripples: Vec<Ripple>,
}

impl Motion {
    fn advance(&mut self, now: Instant, grid: &Grid, bounds: Rectangle) {
        let last = self.last.replace(now);
        let elapsed = now.duration_since(last.unwrap_or(now));
        // A missing cover has no layout. Retain the outgoing cover's position
        // relative to the window center until its last pixels have faded.
        if grid.cover.is_some() {
            self.album = grid.slot.position();
        }
        let morph = self.morph.get_or_insert_with(|| Morph::new(grid));
        morph.advance(elapsed, grid);
        grid.slot.set_tint(morph.tint());
        let dt = elapsed.as_secs_f64().min(0.1);
        let speed = f64::from(grid.options.speed);
        if self.revision != grid.revision || elapsed > Duration::from_millis(500) {
            self.revision = grid.revision;
            self.audio.fill(0.0);
            self.bend.fill(0.0);
            self.history.clear();
        }
        if speed > 0.0 {
            self.listen(dt as f32, grid.levels.sample());
            self.move_lines(dt, speed, &grid.options.effects.lines);
        }
        let effects = grid.options.effects;
        if effects.trails > 0.0 || effects.echo > 0.0 {
            self.history.record(now, self.sample());
        } else {
            self.history.clear();
        }
        self.ripples.retain_mut(|ring| ring.advance(now, bounds));
    }

    fn move_lines(&mut self, dt: f64, speed: f64, lines: &[crate::storage::LineTuning; 3]) {
        let [bass, mid, high, attack] = self.audio;
        let drive = [bass * 1.65, mid * 1.9, high * 2.2];
        let ease = Response::from_audio(self.audio).easing(dt as f32);
        for (i, line) in lines.iter().enumerate() {
            let band = drive[i] * line.sensitivity;
            let hit = attack * line.sensitivity;
            let rate = 0.66 + band + hit * 2.6;
            self.phases[i] += dt * speed * f64::from(line.speed) * f64::from(rate);
            let target = (0.55 * band + 0.45 * hit).min(1.0);
            self.bend[i] += (target - self.bend[i]) * ease;
        }
    }

    fn sample(&self) -> history::Sample {
        history::Sample {
            phases: self.phases.map(|phase| phase as f32),
            bend: self.bend,
            audio: self.audio,
        }
    }

    fn drop_at(&mut self, origin: Point) {
        if self.ripples.len() == MAX_RIPPLES {
            self.ripples.remove(0);
        }
        self.ripples.push(Ripple {
            origin,
            start: None,
            radius: 0.0,
            gain: 1.0,
        });
    }

    fn listen(&mut self, dt: f32, levels: [f32; 4]) {
        let release = [8.0, 12.0, 16.0, 22.0];
        for ((band, value), rate) in self.audio.iter_mut().zip(levels).zip(release) {
            *band = value.max(*band * (-rate * dt).exp());
        }
    }

    fn deadline(&mut self, now: Instant) -> Instant {
        // A redraw caused by input should not postpone the next animation frame.
        let next = self.next.get_or_insert(now);
        if *next <= now {
            // After a slow frame, resume immediately without accumulating debt.
            *next = (*next + INTERVAL).max(now);
        }
        *next
    }
}

#[derive(Debug)]
struct Frame {
    album: Rectangle,
    fade: f32,
    layers: [Option<Artwork>; LAYERS],
    options: PixelGrid,
    accent: Option<Color>,
    phases: [f32; 3],
    bend: [f32; 3],
    audio: [f32; 4],
    taps: [history::Sample; 4],
    ripples: [[f32; 4]; MAX_RIPPLES],
    count: usize,
    corner: f32,
    queue: bool,
}

pub(super) fn transition() -> View<'static> {
    shader(Transition).width(Fill).height(Fill).into()
}

struct Transition;

impl shader::Program<Msg> for Transition {
    type State = ();
    type Primitive = pipeline::Layer;

    fn draw(&self, _: &(), _: Cursor, _: Rectangle) -> pipeline::Layer {
        pipeline::Layer(None)
    }
}

impl shader::Program<Msg> for Grid {
    type State = Motion;
    type Primitive = pipeline::Layer;

    fn update(
        &self,
        state: &mut Motion,
        event: &Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<shader::Action<Msg>> {
        match event {
            Event::Window(window::Event::RedrawRequested(now)) if bounds.area() > 0.0 => {
                state.advance(*now, self, bounds);
                let moving = self.options.speed > 0.0 || !state.ripples.is_empty();
                (moving || self.slot.tint().is_some())
                    .then(|| shader::Action::request_redraw_at(state.deadline(*now)))
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.drop_at(cursor.position_in(bounds)?);
                Some(shader::Action::request_redraw())
            }
            Event::Touch(touch::Event::FingerPressed { position, .. }) => {
                state.drop_at(Cursor::Available(*position).position_in(bounds)?);
                Some(shader::Action::request_redraw())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &Motion, _: Cursor, bounds: Rectangle) -> pipeline::Layer {
        pipeline::Layer(Some(self.frame(state, bounds)))
    }
}

impl Grid {
    fn frame(&self, state: &Motion, bounds: Rectangle) -> Frame {
        let mut ripples = [[0.0; 4]; MAX_RIPPLES];
        for (row, ring) in ripples.iter_mut().zip(&state.ripples) {
            *row = ring.uniform();
        }
        let morph = state.morph.as_ref();
        let fade = self.slot.fade();
        Frame {
            album: state.album.rect(Rectangle::with_size(bounds.size()), fade),
            fade,
            layers: morph.map_or_else(|| Morph::new(self).layers, |art| art.layers.clone()),
            options: self.options,
            accent: self.slot.tint().or(self.accent),
            phases: state.phases.map(|phase| phase as f32),
            bend: state.bend,
            audio: state.audio,
            taps: state.history.taps(self.options.effects.delay_ms),
            ripples,
            count: state.ripples.len(),
            corner: self.corner,
            queue: self.queue && bounds.width >= 720.0 && bounds.height >= 330.0,
        }
    }
}
