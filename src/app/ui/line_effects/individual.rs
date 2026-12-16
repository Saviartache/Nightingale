use super::*;
use crate::storage::LineTuning;
use iced::widget::column;

pub(super) fn tabs(lang: Language, selected: Option<usize>) -> View<'static> {
    let tab = |label: &'static str, target| {
        Button::new(text(label).size(size::LEAD).width(Fill).align_x(Center))
            .padding([0.0, gap::XS])
            .width(Fill)
            .on_press(Msg::Preference(Action::LineFocus(target)))
            .build()
            .style(uikit::button::tab(selected == target))
    };
    row![
        tab(lang.line_general(), None),
        tab(lang.line_upper(), Some(2)),
        tab(lang.line_middle(), Some(1)),
        tab(lang.line_lower(), Some(0)),
    ]
    .spacing(gap::XS)
    .width(Fill)
    .into()
}

pub(super) fn controls(
    lang: Language,
    grid: PixelGrid,
    index: usize,
    columns: usize,
) -> View<'static> {
    let band = [lang.band_bass(), lang.band_mids(), lang.band_treble()][index];
    let line = grid.effects.lines[index];
    let update = move |line| {
        let mut effects = grid.effects;
        effects.lines[index] = line;
        change(grid, effects)
    };
    macro_rules! tuning {
        ($field:ident, $range:ident) => {
            percent(
                lang.$field(),
                LineTuning::$range,
                line.$field,
                move |$field| update(LineTuning { $field, ..line }),
            )
        };
    }
    let sliders = Grid::new(columns.min(3))
        .column_gap(gap::LG)
        .row_gap(gap::XS)
        .extend([
            tuning!(thickness, THICKNESS),
            tuning!(amplitude, AMPLITUDE),
            tuning!(detail, DETAIL),
            tuning!(brightness, BRIGHTNESS),
            tuning!(sensitivity, SENSITIVITY),
            tuning!(speed, SPEED),
        ]);
    column![muted(band), sliders, offset(lang, line, update)]
        .spacing(gap::SM)
        .width(Fill)
        .into()
}

fn offset(
    lang: Language,
    line: LineTuning,
    update: impl Fn(LineTuning) -> Msg + 'static,
) -> View<'static> {
    let to_percent = |v: f32| (v * 100.0).round() as i16;
    let range = LineTuning::OFFSET;
    let bounds = to_percent(*range.start())..=to_percent(*range.end());
    let amount = to_percent(line.offset);
    let value = if amount > 0 {
        format!("+{amount}%")
    } else {
        format!("{amount}%")
    };
    let slider = Slider::new(bounds, amount, move |v| {
        update(LineTuning {
            offset: f32::from(v) / 100.0,
            ..line
        })
    });
    column![caption(lang.line_offset(), value), slider.compact().h(22.0)].into()
}
