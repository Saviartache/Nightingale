use super::*;
use crate::app::transfers::Group;
use crate::downloads::{Bulk, Progress, RETRIES, Status};
use uikit::widgets::{column, progress, tooltip};

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/downloads_ui.rs"]
mod tests;

pub(super) fn view(model: &Model) -> View<'_> {
    let lang = model.config.language;
    let header = row![
        Label::display(lang.downloads()).width(Fill),
        bulk_actions(model),
        Button::icon(icons::DOWNLOAD_CIRCLE).on_press(Msg::Navigate(Page::Downloaded)),
        link_button(model, ButtonVariant::Primary),
    ]
    .align_y(Center)
    .spacing(gap::SM);
    if model.downloads.is_empty() {
        let empty = EmptyState::message(lang.no_downloads());
        return column![header, empty].height(Fill).spacing(gap::SM).into();
    }
    column![header, Label::muted(summary(model)), list(model)]
        .height(Fill)
        .spacing(gap::SM)
        .into()
}

fn summary(model: &Model) -> String {
    let lang = model.config.language;
    Group::ALL
        .into_iter()
        .map(|group| (group, model.downloads.count(group)))
        .filter(|&(_, count)| count > 0)
        .map(|(group, count)| format!("{} {count}", group_name(lang, group)))
        .collect::<Vec<_>>()
        .join(" · ")
}

fn bulk_actions(model: &Model) -> Option<View<'_>> {
    let list = &model.downloads;
    if list.is_empty() {
        return None;
    }
    let lang = model.config.language;
    let all = |action| Msg::Transfer(Transfer::All(action));
    let retry = (list.count(Group::Failed) > 0).then(|| {
        Button::secondary(lang.retry_failed())
            .hug()
            .on_press(all(Bulk::Retry))
    });
    let complete = list.count(Group::Complete);
    let actions = [
        (
            list.active(),
            icons::PAUSE,
            lang.pause_all(),
            all(Bulk::Pause),
        ),
        (
            list.count(Group::Paused),
            icons::PLAY,
            lang.resume_all(),
            all(Bulk::Resume),
        ),
        (
            complete,
            icons::BROOM,
            lang.clear_complete(),
            Msg::Transfer(Transfer::ClearComplete),
        ),
        (
            list.len() - complete,
            glyph::TRASH,
            lang.cancel_downloads(),
            Msg::Dialog(Some(Dialog::CancelDownloads)),
        ),
    ];
    let mut row = action_row![retry];
    for (count, symbol, title, message) in actions {
        if count > 0 {
            row = row.push(
                Button::icon(symbol)
                    .variant(ButtonVariant::Neutral)
                    .on_press(message)
                    .hint(title, tooltip::Position::Bottom),
            );
        }
    }
    Some(row.into())
}

fn group_name(lang: Language, group: Group) -> &'static str {
    match group {
        Group::Running => lang.downloading(),
        Group::Failed => lang.failed(),
        Group::Retrying => lang.awaiting_retry(),
        Group::Queued => lang.queued(),
        Group::Paused => lang.paused(),
        Group::Complete => lang.done(),
    }
}

fn list(model: &Model) -> View<'_> {
    let count = model.downloads.len();
    let range = model.range_for(count);
    let items = model.downloads.values().skip(range.start).map(|progress| {
        let disabled = model.providers.is_disabled(&progress.provider);
        item(model.config.language, progress, disabled)
    });
    let rows = viewport::rows(model, &range, count, DOWNLOAD_ROW, items);
    ScrollList::panel(rows).id("songs").into()
}

fn item(lang: Language, progress: &Progress, disabled: bool) -> View<'_> {
    let id = || progress.id.clone();
    let action = match progress.status {
        Status::Complete => None,
        Status::Paused | Status::Failed(_) if disabled => {
            Some((icons::COG, Msg::Navigate(Page::Settings)))
        }
        Status::Paused => Some((icons::PLAY, Msg::Transfer(Transfer::Resume(id())))),
        Status::Failed(_) | Status::Retrying(..) => {
            Some((glyph::REFRESH, Msg::Transfer(Transfer::Resume(id()))))
        }
        _ => Some((icons::PAUSE, Msg::Transfer(Transfer::Pause(id())))),
    };
    progress::Transfer {
        title: &progress.title,
        completed: progress.downloaded,
        total: progress.total,
        failed: matches!(progress.status, Status::Failed(_)) && !disabled,
        cancel: action
            .is_some()
            .then(|| Msg::Transfer(Transfer::Cancel(id()))),
        action,
    }
    .view(stats(lang, progress, disabled))
}

fn stats(lang: Language, progress: &Progress, disabled: bool) -> String {
    let mib = |n| format!("{:.1} {}", n as f64 / 1_048_576.0, lang.mib());
    let bytes = mib(progress.downloaded);
    match &progress.status {
        Status::Paused | Status::Failed(_) if disabled => {
            format!("{}   ·   {bytes}", lang.provider_disabled())
        }
        Status::Queued => lang.queued().into(),
        Status::Paused => format!("{}   ·   {bytes}", lang.paused()),
        Status::Complete => format!("{}   ·   {bytes}", lang.done()),
        Status::Retrying(attempt, error) => lang.retrying(*attempt, RETRIES, error),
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
    }
}
