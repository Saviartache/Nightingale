use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LineEffects {
    pub thickness: f32,
    pub spacing: f32,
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
            thickness: 1.0,
            spacing: 1.0,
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

    pub fn is_active(self) -> bool {
        self.thickness != 1.0 || self.spacing != 1.0 || self.detail != 1.0 || self.has_filters()
    }

    pub(crate) fn has_filters(self) -> bool {
        self.strengths().into_iter().any(|value| value > 0.0)
    }

    pub(super) fn valid(self) -> bool {
        Self::THICKNESS.contains(&self.thickness)
            && Self::SPACING.contains(&self.spacing)
            && Self::DETAIL.contains(&self.detail)
            && Self::DELAY_MS.contains(&self.delay_ms)
            && self
                .strengths()
                .iter()
                .all(|value| Self::STRENGTH.contains(value))
    }

    fn strengths(self) -> [f32; 12] {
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
