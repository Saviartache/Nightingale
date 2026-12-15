use super::*;
use uikit::widgets::Select;

pub(super) fn select(current: Preset) -> Select<'static, Preset, Msg> {
    Select::new(Preset::ALL, Some(current), |preset| {
        Msg::Equalizer(Action::Select(preset))
    })
    .text_size(size::TITLE)
}

pub(super) fn controls(current: Preset) -> View<'static> {
    row![
        tool(glyph::CHEVRON_LEFT, Msg::Equalizer(Action::Cycle(false))),
        select(current).width(186.into()),
        tool(glyph::CHEVRON_RIGHT, Msg::Equalizer(Action::Cycle(true))),
        muted(description(current).1).width(Fill),
        Button::neutral("Сбросить")
            .hug()
            .on_press(Msg::Equalizer(Action::Select(Preset::Flat))),
    ]
    .spacing(gap::SM)
    .align_y(Center)
    .into()
}

impl std::fmt::Display for Preset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(description(*self).0)
    }
}

fn description(preset: Preset) -> (&'static str, &'static str) {
    match preset {
        Preset::Flat => ("Нейтральный", "Все частоты без изменений"),
        Preset::Custom => ("Свой", "Ваши последние ручные настройки"),
        Preset::Rock => ("Рок", "Плотный бас и выразительные гитары"),
        Preset::Metal => ("Метал", "Чёткая атака барабанов и гитарных риффов"),
        Preset::Pop => ("Поп", "Вокал на переднем плане и яркие верха"),
        Preset::Indie => ("Инди", "Тёплые гитары и лёгкий акцент на голосе"),
        Preset::Electronic => ("Электроника", "Глубокий бас и яркие синтезаторы"),
        Preset::Dance => ("Танцевальная", "Акцент на бочке и перкуссии"),
        Preset::HipHop => ("Хип-хоп", "Мощный суббас и разборчивая читка"),
        Preset::Rnb => ("R&B", "Мягкий бас и тёплый вокал"),
        Preset::Jazz => ("Джаз", "Объёмный контрабас и звонкие тарелки"),
        Preset::Classical => ("Классика", "Лёгкий акцент на струнных и обертонах"),
        Preset::Acoustic => ("Акустика", "Тёплая середина и ясное звучание струн"),
        Preset::Vocal => ("Вокал", "Меньше низких частот, больше голоса"),
        Preset::Bass => ("Усиление баса", "Подъём нижних частот до 250 Гц"),
        Preset::Speech => ("Речь и подкасты", "Меньше гула и более отчётливая речь"),
    }
}
