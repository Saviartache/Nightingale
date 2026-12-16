use crate::storage::LineEffects;

pub(super) const ROWS: usize = 7;

// Transpose once per frame. The current lines and all delayed samples share
// the same axes and limits, even when the audio changes abruptly.
pub(super) fn uniforms(fx: &LineEffects) -> [[f32; 4]; ROWS] {
    let lines = fx.lines;
    let offsets = lines.map(|line| line.offset);
    let (axes, room) = if fx.vertical_gap > 0.0 {
        lanes(fx, offsets)
    } else {
        (offsets, [0.0; 3])
    };
    [
        axes,
        room,
        lines.map(|line| line.thickness),
        lines.map(|line| line.amplitude),
        lines.map(|line| line.detail),
        lines.map(|line| line.brightness),
        lines.map(|line| line.sensitivity),
    ]
    .map(|[bass, mid, high]| [bass, mid, high, 0.0])
}

fn lanes(fx: &LineEffects, [low, mid, high]: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let widest = fx
        .lines
        .iter()
        .map(|line| line.thickness)
        .fold(0.0, f32::max);
    let minimum = 0.09 + 0.06 * (widest * fx.thickness).min(2.5);
    let gap = minimum + (0.35 - minimum) * fx.vertical_gap;
    // Keep the middle anchor fixed. Even extreme manual offsets must leave
    // space for the other two lines between that anchor and the window edges.
    let bottom = (low + gap).max(mid + 0.06).min(0.46);
    let top = (high - gap).min(mid - 0.06).max(-0.46);
    let below = (bottom - mid) * 0.5;
    let above = (mid - top) * 0.5;
    let room = [
        below.min(0.5 - bottom),
        below.min(above),
        above.min(top + 0.5),
    ];
    ([bottom, mid, top], room)
}
