use super::*;
use crate::downloads::{Progress, Status};
use iced::widget::column;
use uikit::widgets::ProgressBar;

pub(super) fn view(model: &Model) -> View<'_> {
    let lang = model.config.language;
    let header = row![
        container(heading(lang.downloads())).width(Fill),
        icons::button(icons::DOWNLOAD_CIRCLE).on_press(Msg::Navigate(Page::Downloaded)),
        link_button(model, ButtonVariant::Primary),
    ]
    .align_y(Center)
    .spacing(gap::SM);
    let rows = if model.downloads.is_empty() {
        muted(lang.no_downloads()).into()
    } else {
        list(model)
    };
    column![header, rows].height(Fill).spacing(gap::SM).into()
}

fn list(model: &Model) -> View<'_> {
    let count = model.downloads.len();
    let range = model.range_for(count);
    let mut rows = viewport::rows(model, &range, DOWNLOAD_ROW);
    for progress in model.downloads.values().skip(range.start).take(range.len()) {
        let disabled = model.providers.is_disabled(&progress.provider);
        rows = rows
            .push(container(item(model.config.language, progress, disabled)).height(DOWNLOAD_ROW));
    }
    rows = rows.push(Space::new().height((count - range.end) as f32 * DOWNLOAD_ROW));
    List::Catalog.view(rows)
}

fn item(lang: Language, progress: &Progress, disabled: bool) -> View<'_> {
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
        stats(lang, progress, disabled)
    ]
    .spacing(gap::SM);
    Card::new(body).padding(gap::MD).width(Fill).into()
}

fn stats(lang: Language, progress: &Progress, disabled: bool) -> View<'_> {
    let mib = |n| format!("{:.1} {}", n as f64 / 1_048_576.0, lang.mib());
    let bytes = mib(progress.downloaded);
    let label = match &progress.status {
        Status::Paused | Status::Failed(_) if disabled => {
            format!("{}   ·   {bytes}", lang.provider_disabled())
        }
        Status::Queued => lang.queued().into(),
        Status::Paused => format!("{}   ·   {bytes}", lang.paused()),
        Status::Complete => format!("{}   ·   {bytes}", lang.done()),
        Status::Failed(error) => format!("{}   ·   {}", lang.error(), lang.message(error)),
        Status::Running => {
            let speed = progress.bytes_per_second / 1024;
            let total = progress.total.map_or_else(|| "—".into(), mib);
            let eta = progress
                .eta_seconds
                .map_or_else(|| "—".into(), |s| time(s.saturating_mul(1000)));
            format!(
                "{bytes} / {total}   ·   {speed} {}   ·   {} {eta}",
                lang.kib_per_second(),
                lang.remaining()
            )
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
