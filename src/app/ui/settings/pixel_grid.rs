use super::*;
use crate::storage::PixelGrid;
use iced::widget::column;
use uikit::widgets::Slider;

pub(super) fn view(lang: Language, grid: PixelGrid) -> View<'static> {
    let defaults = PixelGrid {
        effects: grid.effects,
        ..PixelGrid::default()
    };
    let reset = icons::button(glyph::UNDO)
        .variant(ButtonVariant::Neutral)
        .on_press_maybe((grid != defaults).then_some(change(defaults)));
    let header = row![section(lang.pixel_grid()), reset].align_y(Center);
    column![header, sliders(lang, grid)].spacing(gap::SM).into()
}

fn sliders(lang: Language, grid: PixelGrid) -> Grid<'static, Msg> {
    let density = Slider::new(PixelGrid::DENSITY, grid.density, move |density| {
        change(PixelGrid { density, ..grid })
    });
    let size = Slider::new(PixelGrid::PIXEL_SIZE, grid.pixel_size, move |pixel_size| {
        change(PixelGrid { pixel_size, ..grid })
    });
    let glow = Slider::new(PixelGrid::GLOW, grid.glow, move |glow| {
        change(PixelGrid { glow, ..grid })
    });
    let speed = Slider::new(PixelGrid::SPEED, grid.speed, move |speed| {
        change(PixelGrid { speed, ..grid })
    });
    let percent = |value: f32| format!("{:.0}%", value * 100.0);
    let pixels = format!("{} {}", grid.pixel_size, lang.pixels());
    Grid::new(4)
        .column_gap(gap::LG)
        .push(control(
            lang.density(),
            percent(grid.density),
            density.step(0.1),
        ))
        .push(control(lang.size(), pixels, size.step(0.5)))
        .push(control(lang.glow(), percent(grid.glow), glow.step(0.1)))
        .push(control(lang.speed(), percent(grid.speed), speed.step(0.1)))
}

fn change(grid: PixelGrid) -> Msg {
    Msg::Preference(Action::PixelGrid(grid))
}

fn control(label: &'static str, value: String, slider: Slider<'static, f32, Msg>) -> View<'static> {
    let caption = row![
        text(label).size(size::LEAD).width(Fill),
        Badge::accent(value)
    ]
    .align_y(Center);
    column![caption, slider].into()
}
