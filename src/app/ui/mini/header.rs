use super::*;
use crate::app::chrome;
use iced::widget::{column, hover};
use iced::{Vector, border};
use uikit::widgets::Waveform;
use uikit::window::{TRAFFIC_LIGHT_SIZE, style::TrafficLight};

const COVER: f32 = 56.0;

pub(super) fn view(model: &Model, alt_pressed: bool) -> View<'_> {
    let player = &model.player;
    let track = player.queue.current();
    let corners = border::top_left(frame::RADIUS).bottom_right(radius::SURFACE);
    let minimize = if alt_pressed {
        Msg::Window(chrome::Action::Minimize)
    } else {
        Msg::MiniAction(Action::SuperMini)
    };
    let art = hover(
        rounded_cover(model, track, COVER, corners, gap::SM + TRAFFIC_LIGHT_SIZE),
        row![
            dot(TrafficLight::close(), Msg::Close),
            dot(TrafficLight::minimize(), minimize)
        ]
        .spacing(gap::SM)
        .padding([gap::SM, 10.0]),
    );
    let metadata = if let Some((true, reason)) = &model.notice {
        row![container(notice(true, reason)).width(Fill)]
    } else {
        row![labels(model, track, false), clock(model, track)]
    }
    .height(COVER)
    .width(Fill)
    .spacing(gap::XS)
    .align_y(Center)
    .padding(iced::padding::right(gap::SM));
    let metadata = row![art, draggable(metadata.into(), COVER)].spacing(gap::SM);
    let duration = player.duration;
    let position = player.position.min(duration) as f32 / duration.max(1) as f32;
    let mut wave = Waveform::new(&model.mini.waveform.peaks, position).h(17.0);
    if duration > 0 && track.is_some() {
        wave = wave.on_seek(move |fraction| {
            let ms = (f64::from(fraction) * duration as f64).round() as u64;
            Msg::Player(Player::Key(MediaKey::Seek(ms)))
        });
    }
    column![metadata, container(wave).padding([0.0, gap::XS])]
        .spacing(gap::XS)
        .width(Fill)
        .into()
}

fn dot(light: TrafficLight, msg: Msg) -> View<'static> {
    iced::widget::button(Space::new())
        .padding(0)
        .width(TRAFFIC_LIGHT_SIZE)
        .height(TRAFFIC_LIGHT_SIZE)
        .on_press(msg)
        .style(move |theme, status| light.style(theme, status))
        .into()
}

fn draggable(content: View<'_>, side: f32) -> View<'_> {
    let origin = Vector::new(frame::INSET + side + gap::SM, frame::INSET);
    mouse_area(content)
        .on_move(move |point| Msg::Window(chrome::Action::Cursor(point + origin)))
        .on_press(Msg::Window(chrome::Action::Press))
        .into()
}

fn labels<'a>(model: &Model, track: Option<&'a Track>, small: bool) -> View<'a> {
    let title = track.map_or("Нет трека", |track| track.title.as_str());
    let artist = if model.player.starting() {
        "Подключаем аудиопоток…"
    } else {
        track.map_or("Добавьте музыку", |track| {
            artist(model, track)
        })
    };
    let (main, sub) = if small {
        (size::BODY, size::MICRO)
    } else {
        (size::LEAD, size::BODY)
    };
    column![
        label(title, main, LabelTone::Normal),
        label(artist, sub, LabelTone::Muted),
    ]
    .spacing(if small { 0.0 } else { gap::XS })
    .width(Fill)
    .into()
}

fn clock(model: &Model, track: Option<&Track>) -> View<'static> {
    let player = &model.player;
    let badge = track.and_then(|track| badge::view(model, track));
    let clock = row![badge, text(time(player.position)).size(size::LEAD)]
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
            .size(size::MICRO)
            .style(iced::widget::text::secondary)
    ]
    .height(COVER)
    .align_x(iced::Right)
    .padding(iced::padding::top(gap::XS))
    .into()
}

pub(super) fn pill(model: &Model) -> View<'_> {
    let side = SUPER_MINI_SIZE.height;
    let track = model.player.queue.current();
    let art = rounded_cover(model, track, side, border::left(pill_radius()), 0.0);
    let restore = mouse_area(art)
        .on_press(Msg::MiniAction(Action::SuperMini))
        .interaction(iced::mouse::Interaction::Pointer);
    let meta = row![
        labels(model, track, true),
        text(time(model.player.position)).size(size::BODY)
    ]
    .align_y(Center)
    .height(Fill)
    .width(Fill)
    .spacing(gap::XS);
    let controls = row![
        button(icons::SKIP_PREVIOUS, player::skip(model, false), false),
        button(player::play_icon(model), player::toggle(model), false),
        button(icons::SKIP_NEXT, player::skip(model, true), false),
    ];
    row![restore, draggable(meta.into(), side), controls]
        .spacing(gap::SM)
        .align_y(Center)
        .padding(iced::padding::right(gap::SM))
        .width(Fill)
        .height(Fill)
        .into()
}
