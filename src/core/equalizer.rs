mod preset;

pub use preset::Preset;
use serde::{Deserialize, Serialize};

#[cfg(test)]
#[path = "../../tests/core/equalizer.rs"]
mod tests;

pub const FREQUENCIES: [u32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
pub const LIMIT: i8 = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Curve {
    pub gains: [i8; FREQUENCIES.len()],
    pub preamp: Option<i8>,
}

impl Curve {
    pub fn valid(self) -> bool {
        let range = -LIMIT..=LIMIT;
        self.preamp.is_none_or(|db| range.contains(&db))
            && self.gains.iter().all(|gain| range.contains(gain))
    }

    pub fn level(self, sample_rate: Option<u32>) -> i8 {
        self.preamp.unwrap_or_else(|| {
            let bands = sample_rate.map_or(FREQUENCIES.len(), |rate| {
                FREQUENCIES.partition_point(|hz| hz * 2 < rate)
            });
            -self.gains[..bands].iter().copied().fold(0, i8::max)
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Equalizer {
    pub enabled: bool,
    pub preset: Preset,
    custom: Curve,
}

impl Equalizer {
    pub fn valid(self) -> bool {
        self.custom.valid()
    }

    pub fn automatic(self) -> bool {
        self.curve().preamp.is_none()
    }

    pub fn curve(self) -> Curve {
        self.preset.curve(self.custom)
    }

    pub fn output(self) -> Curve {
        if self.enabled {
            self.curve()
        } else {
            Curve::default()
        }
    }

    pub fn select(&mut self, preset: Preset) {
        self.preset = preset;
        self.enabled = true;
    }

    pub fn set_band(&mut self, index: usize, gain: i8) {
        let mut curve = self.curve();
        if let Some(band) = curve.gains.get_mut(index) {
            *band = gain.clamp(-LIMIT, LIMIT);
            self.edit(curve);
        }
    }

    pub fn set_preamp(&mut self, gain: Option<i8>) {
        self.edit(Curve {
            preamp: gain.map(|db| db.clamp(-LIMIT, LIMIT)),
            ..self.curve()
        });
    }

    fn edit(&mut self, curve: Curve) {
        if curve != self.curve() {
            self.custom = curve;
            self.select(Preset::Custom);
        }
    }
}
