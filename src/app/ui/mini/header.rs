mod lights;

use super::*;
use crate::app::chrome;
use iced::widget::{column, stack};
use iced::{Vector, border};
use uikit::widgets::Waveform;
use uikit::window::TRAFFIC_LIGHT_SIZE;

const COVER: f32 = 56.0;
const CONTROL_HANDOFF: f32 = 0.6;

pub(super) fn view(model: &Model, alt_pressed: bool) -> View<'_> {
    let track = model.player.queue.current();
    let corners = border::top_left(frame::RADIUS).bottom_right(radius::SURFACE);
    let minimize = if alt_pressed {
        Msg::Window(chrome::Action::Minimize)
    } else {
        Msg::MiniAction(Action::SuperMini)
    };
    let art = stack![
        rounded_cover(model, track, COVER, corners, gap::SM + TRAFFIC_LIGHT_SIZE),
        lights::view(minimize)
    ]
    .clip(true);
    let metadata = row![labels(model, track, 0.0), clock(model, track, 0.0)]
        .height(COVER)
        .width(Fill)
        .spacing(gap::XS)
        .align_y(Center)
        .padding(iced::padding::right(gap::SM));
    let metadata = row![art, draggable(metadata.into(), COVER)].spacing(gap::SM);
    column![metadata, waveform(model)]
        .spacing(gap::XS)
        .width(Fill)
        .into()
}

fn waveform(model: &Model) -> View<'_> {
    let player = &model.player;
    let duration = player.duration;
    let position = player.position.min(duration) as f32 / duration.max(1) as f32;
    let mut wave = Waveform::new(&model.mini.waveform.peaks, position).h(17.0);
    if duration > 0 && player.queue.current().is_some() {
        wave = wave.on_seek(move |fraction| {
            let ms = (f64::from(fraction) * duration as f64).round() as u64;
            Msg::Player(Player::Key(MediaKey::Seek(ms)))
        });
    }
    container(wave).padding([0.0, gap::XS]).into()
}

fn draggable(content: View<'_>, side: f32) -> View<'_> {
    let origin = Vector::new(frame::INSET + side + gap::SM, frame::INSET);
    mouse_area(content)
        .on_move(move |point| Msg::Window(chrome::Action::Cursor(point + origin)))
        .on_press(Msg::Window(chrome::Action::Press))
        .into()
}

fn labels<'a>(model: &Model, track: Option<&'a Track>, compact: f32) -> View<'a> {
    let title = track.map_or("Нет трека", |track| track.title.as_str());
    let main = size::LEAD + (size::BODY - size::LEAD) * compact;
    let sub = size::BODY + (size::MICRO - size::BODY) * compact;
    column![
        label(title, main, LabelTone::Normal),
        player::subtitle(model, track, sub, "Добавьте музыку"),
    ]
    .spacing(gap::XS * (1.0 - compact))
    .width(Fill)
    .into()
}

fn clock(model: &Model, track: Option<&Track>, fraction: f32) -> View<'static> {
    let player = &model.player;
    let size = size::LEAD + (size::BODY - size::LEAD) * fraction;
    let elapsed = text(time(player.position)).size(size);
    let details = (1.0 - 2.0 * fraction).max(0.0);
    if details == 0.0 {
        return elapsed.into();
    }
    let badge = track.and_then(|track| badge::view(model, track));
    let clock = row![badge, elapsed].align_y(Center).spacing(gap::SM);
    let duration = if player.duration == 0 {
        "–:––".into()
    } else {
        time(player.duration)
    };
    column![
        clock,
        Space::new().height(Fill),
        text(duration)
            .size(size::MICRO * details)
            .style(iced::widget::text::secondary)
    ]
    .height(CONTROL + (COVER - CONTROL) * details)
    .align_x(iced::Right)
    .padding(iced::padding::top(gap::XS))
    .into()
}

pub(super) fn compact<'a>(model: &'a Model, panels: &Panels, height: f32) -> View<'a> {
    let fraction = compact_fraction(height);
    let side = COVER + (SUPER_MINI_SIZE.height - COVER) * fraction;
    let top = compact_row(model, side, fraction);
    if fraction >= 1.0 {
        return top;
    }
    let rest: View<'a> = if fraction >= CONTROL_HANDOFF {
        Space::new().height(Fill).into()
    } else {
        let lower = fold::panel(true, height - side, MINI_HEAD - COVER, 0.0, || {
            column![
                Space::new().height(gap::XS),
                waveform(model),
                controls(model, panels)
            ]
            .width(Fill)
            .height(Fill)
            .into()
        });
        let fade = container(Space::new().width(Fill).height(Fill)).style(move |theme| {
            let opacity = fraction / CONTROL_HANDOFF;
            container::Style::default()
                .background(uikit::color::with_alpha(surface(theme), opacity))
                .border(border::rounded(border::bottom(compact_radius(height))))
        });
        stack![lower, fade].into()
    };
    column![top, rest].height(height).width(Fill).into()
}

fn compact_row(model: &Model, side: f32, fraction: f32) -> View<'_> {
    let track = model.player.queue.current();
    let corners = border::top_left(frame::RADIUS + (pill_radius() - frame::RADIUS) * fraction)
        .bottom_left(pill_radius() * fraction)
        .bottom_right(radius::SURFACE * (1.0 - fraction));
    let inset = (gap::SM + TRAFFIC_LIGHT_SIZE) * (1.0 - fraction);
    let art = rounded_cover(model, track, side, corners, inset);
    let restore = mouse_area(art)
        .on_press(Msg::MiniAction(Action::SuperMini))
        .interaction(iced::mouse::Interaction::Pointer);
    let reveal = ((fraction - CONTROL_HANDOFF) / (1.0 - CONTROL_HANDOFF)).max(0.0);
    let meta = row![
        labels(model, track, fraction),
        clock(model, track, fraction)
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
    row![
        restore,
        Space::new().width(gap::SM),
        draggable(meta.into(), side),
        Space::new().width(gap::SM * reveal),
        controls.width(CONTROL * 3.0 * reveal).clip(true)
    ]
    .align_y(Center)
    .padding(iced::padding::right(gap::SM))
    .width(Fill)
    .height(side)
    .into()
}
