use super::*;
use crate::app::fullscreen::QUEUE_ROW;
use crate::app::lyrics::{Line, active};
use crate::platform::MediaKey;
use iced::widget::column;

pub(super) fn queue(model: &Model, compact: bool) -> View<'_> {
    let queue = &model.player.queue;
    let len = queue.tracks.len();
    let range = model.fullscreen.range(len);
    let spacer = |n: usize| Space::new().height(n as f32 * QUEUE_ROW);
    let mut list = Column::with_capacity(range.len() + 2).push(spacer(range.start));
    for rank in range.clone() {
        let Some(i) = queue.slot(rank) else { continue };
        let track = &queue.tracks[i];
        let current = i == queue.index;
        let tone = if current {
            LabelTone::Accent
        } else {
            LabelTone::Normal
        };
        let info = column![
            label(&track.title, 15.0, tone),
            label(artist(model, track), size::LEAD, LabelTone::Muted),
        ]
        .width(Fill)
        .spacing(gap::XS);
        let end: View<'_> = if current {
            icon(icons::MUSIC_NOTE).size(font::ICON_SIZE).into()
        } else {
            text(time(track.duration_ms)).size(size::LEAD).into()
        };
        let entry = row![cover(model, Some(track), 40.0), info, end]
            .spacing(gap::MD)
            .align_y(Center);
        let action = if current {
            Player::Key(MediaKey::Toggle)
        } else {
            Player::SelectQueued(i)
        };
        list = list.push(
            Button::new(entry)
                .height(QUEUE_ROW)
                .width(Fill)
                .on_press(Msg::Player(action))
                .build()
                .style(uikit::button::tab(current)),
        );
    }
    let list = list
        .push(spacer(len - range.end))
        .padding(scrollbar::safe(0));
    let scroll = scrollable(list)
        .id("fullscreen-queue")
        .style(scrollbar::style())
        .height(Fill)
        .on_scroll(|vp| {
            let first = (vp.absolute_offset().y / QUEUE_ROW) as usize;
            let visible = (vp.bounds().height / QUEUE_ROW).ceil() as usize + 1;
            Msg::Screen(Action::Scroll(first, visible))
        });
    let clear = Button::neutral("Очистить")
        .hug()
        .on_press(Msg::Player(Player::Clear));
    if compact {
        return row![container(scroll).width(Fill), clear]
            .align_y(Center)
            .into();
    }
    column![
        row![
            heading("Очередь").width(Fill),
            text(format!("{} / {len}", queue.rank() + 1)).size(size::TITLE),
            clear,
        ]
        .spacing(gap::SM)
        .align_y(Center),
        scroll,
    ]
    .spacing(gap::LG)
    .into()
}

pub(super) fn lyrics(model: &Model, compact: bool) -> View<'_> {
    let lines = match &model.fullscreen.lines {
        None => return placeholder("Ищем текст…"),
        Some(Err(message)) => return placeholder(message),
        Some(Ok(lines)) if lines.is_empty() => return placeholder("Для этого трека нет текста"),
        Some(Ok(lines)) => lines,
    };
    let timed = lines[0].start_ms.is_some();
    let follow = timed && model.fullscreen.follow;
    let current = active(lines, model.player.position);
    let toggle = timed.then(|| {
        let title = if follow {
            "Весь текст"
        } else {
            "Автопрокрутка"
        };
        Button::neutral(title)
            .hug()
            .on_press(Msg::Screen(Action::Follow(!follow)))
    });
    let content = if follow {
        let index = current.unwrap_or(0);
        let radius = if compact { 0 } else { 2 };
        let start = index.saturating_sub(radius);
        let end = (index + radius + 1).min(lines.len());
        lines_view(&lines[start..end], start, current)
    } else {
        lines_view(lines, 0, current)
    };
    let scroller = scrollable(content).style(scrollbar::style());
    if compact {
        return row![container(scroller).width(Fill), toggle]
            .spacing(gap::SM)
            .align_y(Center)
            .into();
    }
    let header = row![heading("Текст").width(Fill), toggle].align_y(Center);
    column![header, container(scroller).center_y(Fill)]
        .spacing(gap::LG)
        .into()
}

fn lines_view(lines: &[Line], start: usize, current: Option<usize>) -> View<'_> {
    let mut content = Column::with_capacity(lines.len()).spacing(gap::SM);
    for (i, line) in lines.iter().enumerate() {
        let active = Some(start + i) == current;
        let words = text(&line.text)
            .wrapping(text::Wrapping::WordOrGlyph)
            .size(if active { 25 } else { 18 })
            .style(move |theme: &iced::Theme| text::Style {
                color: Some(if active {
                    Color::WHITE
                } else {
                    ink::level(&theme.palette(), if current.is_some() { 0.62 } else { 0.9 })
                }),
            });
        if let Some(ms) = line.start_ms {
            content = content.push(
                iced::widget::button(words)
                    .width(Fill)
                    .padding(gap::SM)
                    .style(uikit::button::tab(active))
                    .on_press(Msg::Player(Player::Key(MediaKey::Seek(ms)))),
            );
        } else {
            content = content.push(words);
        }
    }
    content.width(Fill).padding(scrollbar::safe(0)).into()
}

fn placeholder(message: &str) -> View<'_> {
    container(column![heading("Текст"), muted(message)].spacing(gap::MD))
        .center(Fill)
        .into()
}
