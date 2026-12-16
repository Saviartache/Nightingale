use super::*;

pub(super) fn picker(current: Preset) -> View<'static> {
    let presets = select(Preset::ALL, Some(current), CONTROL, |preset| {
        Msg::Equalizer(Action::Select(preset))
    });
    row![
        button(glyph::CHEVRON_LEFT, Action::Cycle(false)),
        presets,
        button(glyph::CHEVRON_RIGHT, Action::Cycle(true)),
    ]
    .align_y(Center)
    .width(Fill)
    .into()
}
