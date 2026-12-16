use super::Grid;
use iced::Color;
use iced::time::Duration;
use iced::widget::image::Handle;

const DURATION: Duration = Duration::from_millis(660);
const PREVIEW_GRACE: Duration = Duration::from_millis(120);
const RELEASE: Duration = Duration::from_millis(80);
// A third thumbnail lets a new track interrupt an unfinished dissolve.
pub(super) const LAYERS: usize = 3;

#[derive(Clone, Debug)]
pub(super) struct Artwork {
    pub(super) cover: Handle,
    pub(super) weight: [f32; 2],
    accent: Option<Color>,
}

impl Artwork {
    fn new(cover: &Handle, accent: Option<Color>, opacity: f32) -> Self {
        Self {
            cover: cover.clone(),
            weight: [opacity; 2],
            accent,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Cover(usize),
    Empty,
    Release(usize),
}

impl Target {
    fn timing(self) -> (Duration, Duration) {
        match self {
            Self::Cover(_) => (Duration::ZERO, DURATION),
            Self::Empty => (PREVIEW_GRACE, DURATION),
            Self::Release(_) => (Duration::ZERO, RELEASE),
        }
    }
}

pub(super) struct Morph {
    pub(super) layers: [Option<Artwork>; LAYERS],
    start: [[f32; 2]; LAYERS],
    target: Target,
    elapsed: Duration,
}

impl Morph {
    pub(super) fn new(grid: &Grid) -> Self {
        let mut layers = [const { None }; LAYERS];
        layers[0] = grid
            .cover
            .as_ref()
            .map(|h| Artwork::new(h, grid.accent, 1.0));
        Self {
            layers,
            start: [[0.0; 2]; LAYERS],
            target: grid
                .cover
                .as_ref()
                .map_or(Target::Empty, |_| Target::Cover(0)),
            elapsed: DURATION + PREVIEW_GRACE,
        }
    }

    pub(super) fn advance(&mut self, elapsed: Duration, grid: &Grid) {
        self.tick(elapsed);
        let target = match &grid.cover {
            Some(cover) => self.locate(cover, grid.accent),
            None => Target::Empty,
        };
        if target != self.target {
            self.start = self
                .layers
                .each_ref()
                .map(|slot| slot.as_ref().map_or([0.0; 2], |art| art.weight));
            self.target = target;
            self.elapsed = Duration::ZERO;
        }
    }

    fn locate(&mut self, cover: &Handle, accent: Option<Color>) -> Target {
        let id = cover.id();
        let mut weakest = 0;
        let mut least = f32::INFINITY;
        for (i, slot) in self.layers.iter().enumerate() {
            let mut weight = 0.0;
            if let Some(art) = slot {
                if art.cover.id() == id {
                    return Target::Cover(i);
                }
                weight = art.weight[0] + art.weight[1];
            }
            if weight < least {
                least = weight;
                weakest = i;
            }
        }
        if least > 0.0 {
            // A burst of skips must not bring a skipped cover up to full brightness.
            return Target::Release(weakest);
        }
        self.layers[weakest] = Some(Artwork::new(cover, accent, 0.0));
        Target::Cover(weakest)
    }

    fn active(&self) -> bool {
        let (delay, duration) = self.target.timing();
        self.elapsed < delay + duration
    }

    fn tick(&mut self, elapsed: Duration) {
        if !self.active() {
            return;
        }
        self.elapsed += elapsed;
        let (delay, duration) = self.target.timing();
        let t = self
            .elapsed
            .saturating_sub(delay)
            .div_duration_f32(duration);
        // A cell interpolates these two envelopes with a fixed seed. Saving
        // both weights preserves every cell exactly across interruptions.
        let ease = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            v * v * (3.0 - 2.0 * v)
        };
        let blend = [ease(t / 0.70), ease((t - 0.30) / 0.70)];
        for (i, slot) in self.layers.iter_mut().enumerate() {
            let Some(art) = slot else { continue };
            art.weight = std::array::from_fn(|j| {
                let end = match self.target {
                    Target::Cover(index) => f32::from(i == index),
                    Target::Release(index) if i != index => {
                        self.start[i][j] + self.start[index][j] / (LAYERS - 1) as f32
                    }
                    _ => 0.0,
                };
                self.start[i][j] * (1.0 - blend[j]) + end * blend[j]
            });
            if t >= 1.0 && art.weight == [0.0; 2] {
                *slot = None;
            }
        }
    }

    pub(super) fn tint(&self) -> Option<Color> {
        if !self.active() {
            return None;
        }
        let mut tint = Color::TRANSPARENT;
        for art in self.layers.iter().flatten() {
            if let Some(color) = art.accent {
                let weight = (art.weight[0] + art.weight[1]) * 0.5;
                tint.r += color.r * weight;
                tint.g += color.g * weight;
                tint.b += color.b * weight;
                tint.a += weight;
            }
        }
        if tint.a > 0.0 {
            tint.r /= tint.a;
            tint.g /= tint.a;
            tint.b /= tint.a;
            tint.a = tint.a.min(1.0);
        }
        Some(tint)
    }
}
