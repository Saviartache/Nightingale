use super::*;
use crate::storage::PixelGrid;
use uikit::widget::column;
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
        .push(
            density
                .step(0.1)
                .labeled(lang.density(), Badge::accent(percent(grid.density))),
        )
        .push(size.step(0.5).labeled(lang.size(), Badge::accent(pixels)))
        .push(
            glow.step(0.1)
                .labeled(lang.glow(), Badge::accent(percent(grid.glow))),
        )
        .push(
            speed
                .step(0.1)
                .labeled(lang.speed(), Badge::accent(percent(grid.speed))),
        )
}

fn change(grid: PixelGrid) -> Msg {
    Msg::Preference(Action::PixelGrid(grid))
}
