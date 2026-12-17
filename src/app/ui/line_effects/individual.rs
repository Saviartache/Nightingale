use super::*;
use crate::storage::LineTuning;
use uikit::widgets::column;

pub(super) fn tabs(lang: Language, selected: Option<usize>) -> View<'static> {
    let labels = [
        lang.line_general(),
        lang.line_upper(),
        lang.line_middle(),
        lang.line_lower(),
    ];
    let targets = [None, Some(2), Some(1), Some(0)];
    let active = targets.iter().position(|&t| t == selected).unwrap_or(0);
    uikit::widgets::Tabs::new(labels, active)
        .text_size(size::LEAD)
        .spacing(gap::XS)
        .equal(true)
        .on_select(move |i| Msg::Preference(Action::LineFocus(targets[i])))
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
    column![Label::muted(band), sliders, offset(lang, line, update)]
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
    slider
        .compact()
        .h(22.0)
        .labeled(lang.line_offset(), Label::muted(value))
}
