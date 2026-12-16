use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LineTuning {
    pub offset: f32,
    pub thickness: f32,
    pub amplitude: f32,
    pub detail: f32,
    pub brightness: f32,
    pub sensitivity: f32,
    pub speed: f32,
}

impl Default for LineTuning {
    fn default() -> Self {
        Self {
            offset: 0.0,
            thickness: 1.0,
            amplitude: 1.0,
            detail: 1.0,
            brightness: 1.0,
            sensitivity: 1.0,
            speed: 1.0,
        }
    }
}

impl LineTuning {
    pub(crate) const OFFSET: RangeInclusive<f32> = -0.40..=0.40;
    pub(crate) const THICKNESS: RangeInclusive<f32> = LineEffects::THICKNESS;
    pub(crate) const AMPLITUDE: RangeInclusive<f32> = 0.0..=2.0;
    pub(crate) const DETAIL: RangeInclusive<f32> = LineEffects::DETAIL;
    pub(crate) const BRIGHTNESS: RangeInclusive<f32> = 0.0..=2.0;
    pub(crate) const SENSITIVITY: RangeInclusive<f32> = 0.0..=2.0;
    pub(crate) const SPEED: RangeInclusive<f32> = 0.0..=3.0;

    fn valid(&self) -> bool {
        Self::OFFSET.contains(&self.offset)
            && Self::THICKNESS.contains(&self.thickness)
            && Self::AMPLITUDE.contains(&self.amplitude)
            && Self::DETAIL.contains(&self.detail)
            && Self::BRIGHTNESS.contains(&self.brightness)
            && Self::SENSITIVITY.contains(&self.sensitivity)
            && Self::SPEED.contains(&self.speed)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LineEffects {
    /// Bass, midrange and treble, in the same order as the audio levels.
    pub lines: [LineTuning; 3],
    pub thickness: f32,
    pub spacing: f32,
    pub vertical_gap: f32,
    pub detail: f32,
    pub blur: f32,
    pub bloom: f32,
    pub outline: f32,
    pub sparkle: f32,
    pub trails: f32,
    pub echo: f32,
    pub prism: f32,
    pub spectrum: f32,
    pub mirror: f32,
    pub twist: f32,
    pub pulse: f32,
    pub glitch: f32,
    pub delay_ms: u16,
}

impl Default for LineEffects {
    fn default() -> Self {
        Self {
            lines: [LineTuning::default(); 3],
            thickness: 1.0,
            spacing: 1.0,
            vertical_gap: 0.0,
            detail: 1.0,
            blur: 0.0,
            bloom: 0.0,
            outline: 0.0,
            sparkle: 0.0,
            trails: 0.0,
            echo: 0.0,
            prism: 0.0,
            spectrum: 0.0,
            mirror: 0.0,
            twist: 0.0,
            pulse: 0.0,
            glitch: 0.0,
            delay_ms: 180,
        }
    }
}

impl LineEffects {
    pub(crate) const THICKNESS: RangeInclusive<f32> = 0.25..=2.5;
    pub(crate) const SPACING: RangeInclusive<f32> = 0.0..=2.5;
    pub(crate) const DETAIL: RangeInclusive<f32> = 0.25..=2.5;
    pub(crate) const STRENGTH: RangeInclusive<f32> = 0.0..=1.0;
    pub(crate) const DELAY_MS: RangeInclusive<u16> = 60..=400;

    pub fn is_active(&self) -> bool {
        self.thickness != 1.0
            || self.spacing != 1.0
            || self.vertical_gap > 0.0
            || self.detail != 1.0
            || self.lines != [LineTuning::default(); 3]
            || self.has_filters()
    }

    pub(crate) fn has_filters(&self) -> bool {
        self.strengths().into_iter().any(|value| value > 0.0)
    }

    pub(super) fn valid(&self) -> bool {
        Self::THICKNESS.contains(&self.thickness)
            && Self::SPACING.contains(&self.spacing)
            && Self::STRENGTH.contains(&self.vertical_gap)
            && Self::DETAIL.contains(&self.detail)
            && Self::DELAY_MS.contains(&self.delay_ms)
            && self.lines.iter().all(LineTuning::valid)
            && self
                .strengths()
                .iter()
                .all(|value| Self::STRENGTH.contains(value))
    }

    fn strengths(&self) -> [f32; 12] {
        [
            self.blur,
            self.bloom,
            self.outline,
            self.sparkle,
            self.trails,
            self.echo,
            self.prism,
            self.spectrum,
            self.mirror,
            self.twist,
            self.pulse,
            self.glitch,
        ]
    }
}
