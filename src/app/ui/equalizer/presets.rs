use super::*;
use uikit::widgets::Select;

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
    let presets = select::bounded(selector(lang, current).height(CONTROL));
    row![
        button(glyph::CHEVRON_LEFT, Action::Cycle(false)),
        presets,
        button(glyph::CHEVRON_RIGHT, Action::Cycle(true)),
    ]
    .align_y(Center)
    .width(Fill)
    .into()
}
