use super::{Language, LineEffects, MenuItem};

pub(super) fn choices(lang: Language) -> [MenuItem<LineEffects>; 8] {
    let off = LineEffects::default();
    [
        MenuItem(lang.reset_default(), off),
        MenuItem(
            lang.psychedelic(),
            LineEffects {
                thickness: 0.72,
                detail: 1.25,
                trails: 0.85,
                echo: 0.56,
                spectrum: 0.94,
                prism: 0.58,
                twist: 0.52,
                delay_ms: 290,
                ..off
            },
        ),
        MenuItem(
            lang.neon(),
            LineEffects {
                outline: 0.88,
                bloom: 0.45,
                prism: 0.68,
                pulse: 0.32,
                ..off
            },
        ),
        MenuItem(
            lang.mist(),
            LineEffects {
                thickness: 1.18,
                detail: 0.72,
                blur: 0.93,
                bloom: 0.38,
                trails: 0.54,
                delay_ms: 240,
                ..off
            },
        ),
        MenuItem(
            lang.kaleidoscope(),
            LineEffects {
                thickness: 0.58,
                spacing: 1.35,
                mirror: 0.95,
                twist: 0.98,
                spectrum: 0.74,
                outline: 0.38,
                ..off
            },
        ),
        MenuItem(
            lang.aurora(),
            LineEffects {
                spacing: 1.4,
                blur: 0.57,
                trails: 0.79,
                spectrum: 0.68,
                twist: 0.35,
                delay_ms: 370,
                ..off
            },
        ),
        MenuItem(
            lang.stardust(),
            LineEffects {
                thickness: 0.68,
                spacing: 1.2,
                sparkle: 1.0,
                pulse: 0.71,
                bloom: 0.18,
                ..off
            },
        ),
        MenuItem(
            lang.vhs(),
            LineEffects {
                glitch: 0.78,
                prism: 0.96,
                echo: 0.47,
                delay_ms: 130,
                ..off
            },
        ),
    ]
}
