use crate::storage::LineEffects;

pub(super) const ROWS: usize = 7;

pub(super) fn geometry(fx: &LineEffects) -> [f32; 4] {
    // Leave the first fifth as pure translation. Ease in the clearance
    // limits before the outer curves can reach the edges of the window.
    let t = ((fx.vertical_gap - 0.20) / 0.65).clamp(0.0, 1.0);
    let guard = t * t * (3.0 - 2.0 * t);
    [fx.thickness, fx.spacing, fx.detail, guard]
}

// Transpose once per frame. The current lines and all delayed samples share
// the same axes and limits, even when the audio changes abruptly.
pub(super) fn uniforms(fx: &LineEffects) -> [[f32; 4]; ROWS] {
    let lines = fx.lines;
    let offsets = lines.map(|line| line.offset);
    let (axes, room) = lanes(fx.vertical_gap, offsets);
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

fn lanes(amount: f32, offsets: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    if amount == 0.0 {
        return (offsets, [0.0; 3]);
    }
    let [low, mid, high] = offsets;
    // Only the far end of the slider needs guaranteed clearance. Start at
    // each actual offset, with fine travel near zero regardless of thickness.
    let bottom = (low + 0.35).max(mid + 0.06).min(0.46);
    let top = (high - 0.35).min(mid - 0.06).max(-0.46);
    let travel = amount * (0.6 + 0.4 * amount);
    let axes = [
        low + (bottom - low) * travel,
        mid,
        high + (top - high) * travel,
    ];
    let below = (bottom - mid) * 0.5;
    let above = (mid - top) * 0.5;
    let room = [
        below.min(0.5 - bottom),
        below.min(above),
        above.min(top + 0.5),
    ];
    (axes, room)
}
