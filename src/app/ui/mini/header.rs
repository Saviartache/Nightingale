use super::*;
use iced::widget::column;
use uikit::widgets::Waveform;

const COVER: f32 = 68.0;

pub(super) fn view(model: &Model) -> View<'_> {
    let player = &model.player;
    let track = player.queue.current();
    let art = Button::new(cover(model, track, COVER))
        .width(COVER.into())
        .height(COVER)
        .padding(0)
        .on_press_maybe(track.map(|_| Msg::Fullscreen))
        .build()
        .style(uikit::button::tab(false));
    let metadata = if let Some((true, reason)) = &model.notice {
        row![
            art,
            container(notice(true, reason)).height(COVER).width(Fill)
        ]
    } else {
        row![art, labels(model, track), clock(model, track)]
    }
    .spacing(gap::MD)
    .align_y(Center)
    .padding(iced::padding::right(gap::SM));
    let duration = player.duration;
    let position = player.position.min(duration) as f32 / duration.max(1) as f32;
    let mut wave = Waveform::new(&model.mini.waveform.peaks, position).h(20.0);
    if duration > 0 && track.is_some() {
        wave = wave.on_seek(move |fraction| {
            let ms = (f64::from(fraction) * duration as f64).round() as u64;
            Msg::Player(Player::Key(MediaKey::Seek(ms)))
        });
    }
    column![metadata, container(wave).padding([0.0, gap::SM])]
        .spacing(gap::SM)
        .width(Fill)
        .into()
}

fn labels<'a>(model: &Model, track: Option<&'a Track>) -> View<'a> {
    let title = track.map_or("Нет трека", |track| track.title.as_str());
    let artist = if model.player.starting() {
        "Подключаем аудиопоток…"
    } else {
        track.map_or("Добавьте музыку", |track| {
            artist(model, track)
        })
    };
    column![
        label(title, size::TITLE, LabelTone::Normal),
        label(artist, size::LEAD, LabelTone::Muted),
    ]
    .spacing(gap::XS)
    .width(Fill)
    .into()
}

fn clock(model: &Model, track: Option<&Track>) -> View<'static> {
    let player = &model.player;
    let badge = track.and_then(format_badge);
    let clock = row![badge, text(time(player.position)).size(size::TITLE)]
        .align_y(Center)
        .spacing(gap::SM);
    let duration = if player.duration == 0 {
        "–:––".into()
    } else {
        time(player.duration)
    };
    column![
        clock,
        Space::new().height(Fill),
        text(duration)
            .size(size::BODY)
            .style(iced::widget::text::secondary)
    ]
    .height(COVER)
    .align_x(iced::Right)
    .padding(iced::padding::top(gap::XS))
    .into()
}

fn format_badge(track: &Track) -> Option<View<'static>> {
    let format = track.format.trim();
    if format.is_empty() || format.len() > 8 || !format.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let cell = |value: String| {
        container(text(value).size(size::BODY))
            .padding([1.0, gap::XS])
            .style(|theme: &iced::Theme| {
                let bg = hairline::soft(&theme.palette());
                container::Style::default()
                    .background(bg)
                    .border(iced::border::rounded(radius::CONTROL))
            })
    };
    let quality = track
        .quality
        .split_whitespace()
        .next()
        .filter(|v| v.len() <= 5 && v.bytes().all(|b| b.is_ascii_digit()));
    Some(
        row![
            cell(format.to_ascii_uppercase()),
            quality.map(|v| cell(v.to_owned()))
        ]
        .into(),
    )
}
