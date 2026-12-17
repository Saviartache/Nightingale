mod individual;
mod presets;

use super::*;
use crate::app::preferences::Action;
use crate::storage::{LineEffects, PixelGrid};
use std::ops::RangeInclusive;
use uikit::layout::{Grid, Sizable};
use uikit::widgets::column;
use uikit::widgets::{Slider, slider};

pub(super) fn view(model: &Model, close: Option<Msg>) -> View<'static> {
    let lang = model.config.language;
    let grid = model.config.pixel_grid;
    let floating = close.is_some();
    let columns = if floating { 2 } else { 4 };
    let (defaults, sliders) = if let Some(i) = model.line_focus {
        let mut reset = grid.effects;
        reset.lines[i] = Default::default();
        (reset, individual::controls(lang, grid, i, columns))
    } else {
        (LineEffects::default(), general(lang, grid, columns))
    };
    let reset = Button::icon(glyph::UNDO)
        .variant(ButtonVariant::Neutral)
        .on_press_maybe((grid.effects != defaults).then(|| change(grid, defaults)));
    let title = Label::title(lang.line_effects()).width(Fill);
    let header = action_row![
        title,
        reset,
        close.map(|msg| Button::tool(glyph::CLOSE, msg))
    ];
    let tabs = individual::tabs(lang, model.line_focus);
    let panel = column![header, tabs, sliders].spacing(gap::SM).width(Fill);
    if floating {
        ScrollList::panel(panel).limited(630.0).into()
    } else {
        panel.into()
    }
}

fn general(lang: Language, grid: PixelGrid, columns: usize) -> View<'static> {
    let mut options = presets::choices(lang);
    // Only the default preset resets individual lines and their positions.
    for MenuItem(_, preset) in &mut options[1..] {
        preset.lines = grid.effects.lines;
        preset.vertical_gap = grid.effects.vertical_gap;
    }
    let selected = options
        .iter()
        .find(|item| item.1 == grid.effects)
        .copied()
        .unwrap_or(MenuItem(lang.custom_mix(), grid.effects));
    let picker = Select::new(options, Some(selected), move |MenuItem(_, effects)| {
        change(grid, effects)
    });
    column![
        picker,
        shape(lang, grid, columns),
        vertical_gap(lang, grid),
        uikit::widgets::divider(),
        Label::muted(lang.mix_hint()),
        mix(lang, grid, columns),
    ]
    .spacing(gap::SM)
    .into()
}

fn change(grid: PixelGrid, effects: LineEffects) -> Msg {
    Msg::Preference(Action::PixelGrid(PixelGrid { effects, ..grid }))
}

fn shape(lang: Language, grid: PixelGrid, columns: usize) -> Grid<'static, Msg> {
    let fx = grid.effects;
    let delay = Slider::new(LineEffects::DELAY_MS, fx.delay_ms, move |delay_ms| {
        change(grid, LineEffects { delay_ms, ..fx })
    });
    Grid::new(columns)
        .column_gap(gap::LG)
        .row_gap(gap::XS)
        .push(percent(
            lang.thickness(),
            LineEffects::THICKNESS,
            fx.thickness,
            move |thickness| change(grid, LineEffects { thickness, ..fx }),
        ))
        .push(percent(
            lang.line_spacing(),
            LineEffects::SPACING,
            fx.spacing,
            move |spacing| change(grid, LineEffects { spacing, ..fx }),
        ))
        .push(percent(
            lang.detail(),
            LineEffects::DETAIL,
            fx.detail,
            move |detail| change(grid, LineEffects { detail, ..fx }),
        ))
        .push(delay.compact().h(22.0).labeled(
            lang.delay(),
            Label::muted(format!("{} {}", fx.delay_ms, lang.milliseconds())),
        ))
}

fn vertical_gap(lang: Language, grid: PixelGrid) -> View<'static> {
    let fx = grid.effects;
    let amount = (fx.vertical_gap * 100.0).round() as u16;
    let value = if amount == 0 {
        lang.off().to_owned()
    } else {
        format!("{amount}%")
    };
    let slider = Slider::new(0..=100, amount, move |v| {
        let vertical_gap = f32::from(v) / 100.0;
        change(grid, LineEffects { vertical_gap, ..fx })
    });
    slider
        .compact()
        .h(22.0)
        .labeled(lang.vertical_gap(), Label::muted(value))
}

fn mix(lang: Language, grid: PixelGrid, columns: usize) -> Grid<'static, Msg> {
    let fx = grid.effects;
    macro_rules! effect {
        ($field:ident) => {
            percent(
                lang.$field(),
                LineEffects::STRENGTH,
                fx.$field,
                move |$field| change(grid, LineEffects { $field, ..fx }),
            )
        };
    }
    Grid::new(columns)
        .column_gap(gap::LG)
        .row_gap(gap::XS)
        .extend([
            effect!(trails),
            effect!(echo),
            effect!(blur),
            effect!(bloom),
            effect!(prism),
            effect!(spectrum),
            effect!(outline),
            effect!(sparkle),
            effect!(mirror),
            effect!(twist),
            effect!(pulse),
            effect!(glitch),
        ])
}

fn percent(
    label: &'static str,
    range: RangeInclusive<f32>,
    value: f32,
    update: impl Fn(f32) -> Msg + 'static,
) -> View<'static> {
    let to_percent = |v: f32| (v * 100.0).round() as u16;
    let amount = to_percent(value);
    let caption = slider::caption(label, Label::muted(format!("{amount}%")));
    let title: View<'_> = if range == LineEffects::STRENGTH {
        Button::new(caption)
            .padding([0.0, gap::XS])
            .height(22)
            .width(Fill)
            .on_press(update(if value > 0.0 { 0.0 } else { 0.65 }))
            .tab(value > 0.0)
            .into()
    } else {
        caption
    };
    let bounds = to_percent(*range.start())..=to_percent(*range.end());
    let slider = Slider::new(bounds, amount, move |v| update(f32::from(v) / 100.0));
    column![title, slider.compact().h(22.0)].into()
}
