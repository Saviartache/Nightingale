//! Map persisted settings to the desktop renderer. Storage is also used without a GUI.

use crate::storage;
use uikit::widgets::visualizer::{LineEffects, LineTuning, PixelGrid};

impl From<storage::PixelGrid> for PixelGrid {
    fn from(grid: storage::PixelGrid) -> Self {
        Self {
            density: grid.density,
            pixel_size: grid.pixel_size,
            glow: grid.glow,
            speed: grid.speed,
            effects: grid.effects.into(),
        }
    }
}

impl From<storage::LineEffects> for LineEffects {
    fn from(fx: storage::LineEffects) -> Self {
        Self {
            lines: fx.lines.map(LineTuning::from),
            thickness: fx.thickness,
            spacing: fx.spacing,
            vertical_gap: fx.vertical_gap,
            detail: fx.detail,
            blur: fx.blur,
            bloom: fx.bloom,
            outline: fx.outline,
            sparkle: fx.sparkle,
            trails: fx.trails,
            echo: fx.echo,
            prism: fx.prism,
            spectrum: fx.spectrum,
            mirror: fx.mirror,
            twist: fx.twist,
            pulse: fx.pulse,
            glitch: fx.glitch,
            delay_ms: fx.delay_ms,
        }
    }
}

impl From<storage::LineTuning> for LineTuning {
    fn from(line: storage::LineTuning) -> Self {
        Self {
            offset: line.offset,
            thickness: line.thickness,
            amplitude: line.amplitude,
            detail: line.detail,
            brightness: line.brightness,
            sensitivity: line.sensitivity,
            speed: line.speed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_independent_band_settings_survive_conversion() {
        let mut settings = storage::PixelGrid::default();
        assert_eq!(PixelGrid::from(settings), PixelGrid::default());
        settings.effects.lines[1].amplitude = 0.8;
        settings.effects.trails = 0.7;
        settings.effects.delay_ms = 80;
        let options = PixelGrid::from(settings);
        assert_eq!(options.effects.trails, 0.7);
        assert_eq!(options.effects.delay_ms, 80);
        assert_eq!(
            options.effects.lines.map(|line| line.amplitude),
            [1., 0.8, 1.]
        );
    }
}
