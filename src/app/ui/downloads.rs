use super::*;
use crate::downloads::{Progress, Status};
use iced::widget::column;
use uikit::widgets::ProgressBar;

const ROW: f32 = 116.0;

pub(super) fn view(model: &Model) -> View<'_> {
    let header = row![
        container(heading("Загрузки")).width(Fill),
        Button::secondary("Скачано")
            .hug()
            .on_press(Msg::Navigate(Page::Downloaded)),
    ]
    .push(model.providers.remote().next().map(|_| {
        Button::primary("Добавить ссылку")
            .hug()
            .on_press(Msg::Dialog(Some(Dialog::Link)))
    }))
    .align_y(Center)
    .spacing(gap::SM);
    let rows = if model.downloads.is_empty() {
        muted("Нет активных загрузок. Сохранённые файлы доступны в разделе «Скачано».").into()
    } else {
        list(model)
    };
    column![header, rows].height(Fill).spacing(gap::LG).into()
}

fn list(model: &Model) -> View<'_> {
    let count = model.downloads.len();
    let range = model.range_for(count);
    let spacer = |n: usize| Space::new().height(n as f32 * ROW);
    let mut rows = Column::with_capacity(range.len() + 2).push(spacer(range.start));
    for progress in model.downloads.values().skip(range.start).take(range.len()) {
        let disabled = model.providers.is_disabled(&progress.provider);
        rows = rows.push(container(item(progress, disabled)).center_y(ROW));
    }
    rows = rows.push(spacer(count - range.end));
    scrollable(rows.padding(scrollbar::safe(0)))
        .style(scrollbar::style())
        .height(Fill)
        .on_scroll(list_scroll(ROW))
        .into()
}

fn item(progress: &Progress, disabled: bool) -> View<'_> {
    let id = || progress.id.clone();
    let fraction = progress
        .total
        .filter(|&n| n != 0)
        .map_or(0.0, |n| progress.downloaded as f32 / n as f32);
    let title = label(&progress.title, size::TITLE, LabelTone::Normal);
    let mut header = row![title]
        .height(uikit::control::CONTROL_HEIGHT)
        .align_y(Center)
        .spacing(gap::SM);
    if !matches!(progress.status, Status::Complete) {
        let control = match progress.status {
            Status::Paused | Status::Failed(_) if disabled => {
                tool(icons::COG, Msg::Navigate(Page::Settings))
            }
            Status::Paused | Status::Failed(_) => {
                tool(icons::PLAY, Msg::Transfer(Transfer::Resume(id())))
            }
            _ => tool(icons::PAUSE, Msg::Transfer(Transfer::Pause(id()))),
        };
        header = header
            .push(control)
            .push(tool(glyph::CLOSE, Msg::Transfer(Transfer::Cancel(id()))));
    }
    let body = column![
        header,
        ProgressBar::new(fraction),
        stats(progress, disabled)
    ]
    .spacing(gap::SM);
    Card::new(body).padding(gap::MD).width(Fill).into()
}

fn stats(progress: &Progress, disabled: bool) -> View<'_> {
    let mib = |n| format!("{:.1} МиБ", n as f64 / 1_048_576.0);
    let bytes = mib(progress.downloaded);
    let label = match &progress.status {
        Status::Paused | Status::Failed(_) if disabled => {
            format!("Провайдер отключён   ·   {bytes}")
        }
        Status::Queued => "В очереди".into(),
        Status::Paused => format!("Приостановлено   ·   {bytes}"),
        Status::Complete => format!("Готово   ·   {bytes}"),
        Status::Failed(error) => format!("Ошибка   ·   {error}"),
        Status::Running => {
            let speed = progress.bytes_per_second / 1024;
            let total = progress.total.map_or_else(|| "—".into(), mib);
            let eta = progress
                .eta_seconds
                .map_or_else(|| "—".into(), |s| time(s.saturating_mul(1000)));
            format!("{bytes} / {total}   ·   {speed} КиБ/с   ·   Осталось {eta}")
        }
    };
    let detail = text(label).size(size::LEAD).wrapping(text::Wrapping::None);
    let detail = container(detail).width(Fill).clip(true);
    if matches!(progress.status, Status::Failed(_)) && !disabled {
        detail.style(Tone::Danger.appearance()).into()
    } else {
        detail.into()
    }
}
