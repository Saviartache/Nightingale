mod compact;
mod controls;
mod queue;

use super::*;
use crate::app::fullscreen::Action;
pub(super) use controls::control;
use iced::widget::{column, image, responsive, stack};
use iced::{Background, Color, ContentFit, Shadow, Vector, color, gradient};
use uikit::color::with_alpha;

const NIGHT: Color = color!(0x0b0d19);
const MAX_WIDTH: f32 = 1260.0;
const MAX_HEIGHT: f32 = 896.0;
const MAX_COVER: f32 = 720.0;
const TITLE_SIZE: f32 = 22.0;
const ARTIST_SIZE: f32 = 16.0;

pub(super) fn view(model: &Model, corner: f32, mini: bool) -> View<'_> {
    let Some(track) = model.player.queue.current() else {
        return container(heading("Нет трека")).center(Fill).into();
    };
    let backdrop = model.artwork.preview(track).map(|preview| {
        image(preview)
            .width(Fill)
            .height(Fill)
            .content_fit(ContentFit::Cover)
            // iced_wgpu 0.14 maps image corners opposite to those of quads.
            .border_radius(iced::border::top(corner))
            .opacity(0.65_f32)
    });
    let body = responsive(move |area| {
        if area.height < 330.0 || area.width < 720.0 {
            return compact::view(model, track, area);
        }
        let small = area.height < 720.0 || area.width < 1000.0;
        let spacing = if small { gap::MD } else { gap::XL };
        let display = column![header(model, track), stage(model, track)]
            .spacing(spacing)
            .width(Fill)
            .height(Fill);
        let content = column![
            equalizer::overlay(model, display, MAX_WIDTH),
            model
                .notice
                .as_ref()
                .map(|(failed, message)| notice(*failed, message)),
            footer(model, track, mini),
        ]
        .spacing(spacing)
        .width(Fill)
        .max_width(MAX_WIDTH)
        .height(Fill);
        container(container(content).max_height(MAX_HEIGHT))
            .padding(if small { [16, 24] } else { [24, 48] })
            .center(Fill)
            .into()
    });
    stack![
        Space::new().width(Fill).height(Fill),
        backdrop,
        container(body).style(move |_| {
            let shade = gradient::Linear::new(std::f32::consts::PI)
                .add_stop(0.0, with_alpha(NIGHT, 0.75))
                .add_stop(0.42, with_alpha(color!(0x24243d), 0.32))
                .add_stop(1.0, with_alpha(NIGHT, 0.98));
            container::Style::default()
                .background(Background::Gradient(shade.into()))
                .border(iced::Border {
                    radius: iced::border::bottom(corner),
                    ..Default::default()
                })
        })
    ]
    .into()
}

fn header<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    let service = match model.providers.find(&track.provider) {
        Some(provider) => provider.name(),
        None if track.local_path.is_some() => "На устройстве",
        None => "Сервис недоступен",
    };
    let source = column![text("Сейчас играет").size(17), muted(service)].spacing(gap::XS);
    row![control(glyph::CHEVRON_DOWN, Msg::Fullscreen, false), source]
        .spacing(gap::SM)
        .align_y(Center)
        .into()
}

fn stage<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    responsive(move |area| {
        if model.fullscreen.queue_open {
            let available = area.width - gap::XL - (area.width * 0.4).max(300.0);
            let side = available.min(area.height).clamp(0.0, MAX_COVER);
            let pair = row![artwork(model, track, side, false), queue::view(model)]
                .spacing(gap::XL)
                .height(side)
                .width(Fill);
            return container(pair).align_bottom(Fill).into();
        }
        let height = area.height - labels_height() - gap::MD;
        let side = area.width.min(height).clamp(0.0, MAX_COVER);
        let album = column![artwork(model, track, side, false), labels(model, track)]
            .width(side)
            .spacing(gap::MD);
        container(album).center(Fill).into()
    })
    .into()
}

fn artwork(model: &Model, track: &Track, side: f32, compact: bool) -> View<'static> {
    if side < 1.0 {
        return Space::new().into();
    }
    let artwork: View<'static> = match model.artwork.get(track) {
        Some(handle) => image(handle)
            .width(side)
            .height(side)
            .content_fit(ContentFit::Cover)
            .border_radius(radius::SURFACE)
            .into(),
        None => record(side),
    };
    container(artwork)
        .style(move |theme| container::Style {
            shadow: if compact {
                uikit::tokens::elevation::resting(&theme.palette())
            } else {
                Shadow {
                    color: with_alpha(Color::BLACK, 0.4),
                    offset: Vector::new(0.0, 14.0),
                    blur_radius: 32.0,
                }
            },
            border: iced::border::rounded(radius::SURFACE),
            background: Some(NIGHT.into()),
            ..Default::default()
        })
        .into()
}

fn record(side: f32) -> View<'static> {
    let label = container(icon(icons::MUSIC_NOTE).size(side * 0.18).color(NIGHT))
        .center(side * 0.32)
        .style(|theme| container::Style {
            background: Some(theme.palette().primary.into()),
            border: iced::border::rounded(500),
            ..Default::default()
        });
    let disc = container(label).center(side * 0.78).style(|_| {
        let vinyl = gradient::Linear::new(0.7)
            .add_stop(0.0, NIGHT)
            .add_stop(0.32, color!(0x35384d))
            .add_stop(0.52, NIGHT)
            .add_stop(0.85, color!(0x242639))
            .add_stop(1.0, NIGHT);
        container::Style {
            background: Some(Background::Gradient(vinyl.into())),
            border: iced::border::rounded(500)
                .width(2)
                .color(with_alpha(Color::WHITE, 0.15)),
            ..Default::default()
        }
    });
    container(disc)
        .center(side)
        .style(|_| {
            let fill = gradient::Linear::new(2.4)
                .add_stop(0.0, color!(0x7678bb))
                .add_stop(0.54, color!(0x3c4774))
                .add_stop(1.0, color!(0x181935));
            container::Style::default()
                .background(Background::Gradient(fill.into()))
                .border(iced::border::rounded(radius::SURFACE))
        })
        .into()
}

fn labels_height() -> f32 {
    let height = text::LineHeight::default();
    height.to_absolute(TITLE_SIZE.into()).0 + gap::XS + height.to_absolute(ARTIST_SIZE.into()).0
}

fn labels<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    column![
        label(&track.title, TITLE_SIZE, LabelTone::Normal),
        label(artist(model, track), ARTIST_SIZE, LabelTone::Muted),
    ]
    .spacing(gap::XS)
    .width(Fill)
    .into()
}

fn footer<'a>(model: &'a Model, track: &'a Track, mini: bool) -> View<'a> {
    let left = if model.fullscreen.queue_open {
        labels(model, track)
    } else {
        Space::new().width(Fill).height(labels_height()).into()
    };
    let toggle = (!mini).then(|| {
        control(
            icons::PLAYLIST_PLAY,
            Msg::Screen(Action::ToggleQueue),
            model.fullscreen.queue_open,
        )
    });
    let right = row![player::volume(model), toggle]
        .align_y(Center)
        .spacing(gap::MD);
    let controls = row![
        left,
        player::controls(model, true),
        container(right).align_right(Fill),
    ]
    .align_y(Center)
    .spacing(gap::XL);
    column![controls, player::timeline(model)]
        .spacing(gap::LG)
        .width(Fill)
        .into()
}
