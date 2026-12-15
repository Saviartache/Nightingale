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

impl std::fmt::Display for Preset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Flat => "Нейтральный",
            Self::Custom => "Свой",
            Self::Rock => "Рок",
            Self::Metal => "Метал",
            Self::Pop => "Поп",
            Self::Indie => "Инди",
            Self::Electronic => "Электроника",
            Self::Dance => "Танцевальная",
            Self::HipHop => "Хип-хоп",
            Self::Rnb => "R&B",
            Self::Jazz => "Джаз",
            Self::Classical => "Классика",
            Self::Acoustic => "Акустика",
            Self::Vocal => "Вокал",
            Self::Bass => "Усиление баса",
            Self::Speech => "Речь и подкасты",
        })
    }
}
