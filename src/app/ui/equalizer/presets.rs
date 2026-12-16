use super::*;

pub(in crate::app::ui) fn selector(
    lang: Language,
    current: Preset,
) -> Select<'static, Choice<Preset>, Msg> {
    let choice = |preset: Preset| Choice(preset.label(lang), preset);
    Select::new(
        Preset::ALL.map(choice),
        Some(choice(current)),
        |Choice(_, preset)| Msg::Equalizer(Action::Select(preset)),
    )
}

pub(super) fn picker(lang: Language, current: Preset) -> View<'static> {
    let presets = selector(lang, current).height(CONTROL).bounded();
    row![
        compact_tool(
            glyph::CHEVRON_LEFT,
            CONTROL,
            Msg::Equalizer(Action::Cycle(false))
        ),
        presets,
        compact_tool(
            glyph::CHEVRON_RIGHT,
            CONTROL,
            Msg::Equalizer(Action::Cycle(true))
        ),
    ]
    .align_y(Center)
    .width(Fill)
    .into()
}
