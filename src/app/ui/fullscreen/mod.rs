mod compact;
mod controls;
mod panels;

use super::*;
use crate::app::fullscreen::{Action, Panel};
pub(super) use controls::control;
use iced::widget::{column, image, responsive, stack};
use iced::{Background, Color, ContentFit, Shadow, Vector, color, gradient};
use uikit::color::with_alpha;

const NIGHT: Color = color!(0x0b0d19);
const CORNER: f32 = 18.0;
const FOOTER_WIDTH: f32 = 1260.0;

pub(super) fn view(model: &Model, corner: f32, mini: bool) -> View<'_> {
    let Some(track) = model.player.queue.current() else {
        return container(heading("Нет трека")).center(Fill).into();
    };
    let corners = iced::border::bottom(corner);
    let backdrop = model.artwork.preview(track).map(|preview| {
        image(preview)
            .width(Fill)
            .height(Fill)
            .content_fit(ContentFit::Cover)
            .border_radius(corners)
            .opacity(0.65_f32)
    });
    let body = responsive(move |area| {
        if area.height < 330.0 || area.width < 720.0 {
            return compact::view(model, track, area);
        }
        let small = area.height < 720.0 || area.width < 1000.0;
        let spacing = if small { gap::MD } else { gap::XL };
        let display = column![
            header(model, track, mini),
            if mini {
                artwork(model, track)
            } else {
                stage(model, track)
            },
        ]
        .spacing(spacing)
        .width(Fill)
        .height(Fill);
        column![
            equalizer::overlay(model, display, FOOTER_WIDTH),
            model.notice.as_ref().map(|(failed, message)| {
                container(notice(*failed, message))
                    .width(Fill)
                    .max_width(FOOTER_WIDTH)
            }),
            footer(model, track),
        ]
        .align_x(Center)
        .spacing(spacing)
        .padding(if small { [16, 24] } else { [32, 48] })
        .width(Fill)
        .height(Fill)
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
                    radius: corners,
                    ..Default::default()
                })
        })
    ]
    .into()
}

fn header<'a>(model: &'a Model, track: &'a Track, mini: bool) -> View<'a> {
    let service = match model.providers.find(&track.provider) {
        Some(provider) => provider.name(),
        None if track.local_path.is_some() => "На устройстве",
        None => "Сервис недоступен",
    };
    let source = column![text("Сейчас играет").size(17), muted(service)].spacing(gap::XS);
    row![
        control(glyph::CHEVRON_DOWN, Msg::Fullscreen, None),
        source,
        Space::new().width(Fill),
        (!mini).then(|| tabs(model)),
    ]
    .spacing(gap::SM)
    .align_y(Center)
    .into()
}

fn tabs(model: &Model) -> View<'static> {
    let panel = |symbol, choice| {
        controls::tab(
            symbol,
            model.fullscreen.panel == choice,
            Action::Panel(choice),
        )
    };
    let tabs = Row::new();
    #[cfg(feature = "youtube")]
    let tabs = tabs.push(model.video_available().then(|| {
        controls::tab(
            icons::VIDEO_CAMERA,
            model.fullscreen.video.enabled(),
            Action::Video,
        )
    }));
    tabs.push(panel(icons::MICROPHONE, Panel::Lyrics))
        .push(panel(icons::PLAYLIST_PLAY, Panel::Queue))
        .spacing(gap::SM)
        .align_y(Center)
        .into()
}

fn stage<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    responsive(move |area| {
        let side = match model.fullscreen.panel {
            Panel::Artwork => None,
            Panel::Lyrics => Some(panels::lyrics(model)),
            Panel::Queue => Some(panels::queue(model)),
        };
        let display = (side.is_none() || area.width >= 640.0).then(|| media(model, track));
        let panel = side.map(|list| {
            container(list)
                .padding(gap::XL)
                .width(iced::Length::FillPortion(2))
                .height(Fill)
                .style(|_| container::Style {
                    background: Some(with_alpha(NIGHT, 0.58).into()),
                    border: iced::border::rounded(CORNER)
                        .width(1)
                        .color(with_alpha(Color::WHITE, 0.1)),
                    ..Default::default()
                })
        });
        row![display, panel]
            .spacing(40)
            .height(Fill)
            .width(Fill)
            .into()
    })
    .into()
}

fn media<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    #[cfg(feature = "youtube")]
    if model.fullscreen.video.enabled() {
        let width = iced::Length::FillPortion(3);
        if let Some(frame) = &model.fullscreen.video.frame {
            return image(frame.clone())
                .width(width)
                .height(Fill)
                .content_fit(ContentFit::Contain)
                .border_radius(radius::SURFACE)
                .into();
        }
        let loading = if model.config.auto_ffmpeg {
            "Готовим видео и FFmpeg…"
        } else {
            "Загружаем видео…"
        };
        return container(muted(loading))
            .center_x(width)
            .center_y(Fill)
            .into();
    }
    artwork(model, track)
}

fn artwork<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    responsive(move |area| {
        let side = area.width.min(area.height).min(720.0);
        if side < 1.0 {
            return Space::new().into();
        }
        let artwork: View<'a> = match model.artwork.get(track) {
            Some(handle) => image(handle)
                .width(side)
                .height(side)
                .content_fit(ContentFit::Cover)
                .border_radius(CORNER)
                .into(),
            None => record(side),
        };
        let artwork = container(artwork).style(|_| container::Style {
            shadow: Shadow {
                color: with_alpha(Color::BLACK, 0.4),
                offset: Vector::new(0.0, 14.0),
                blur_radius: 32.0,
            },
            border: iced::border::rounded(CORNER),
            background: Some(NIGHT.into()),
            ..Default::default()
        });
        container(artwork).center(Fill).into()
    })
    .width(iced::Length::FillPortion(3))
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
                .border(iced::border::rounded(CORNER))
        })
        .into()
}

fn footer<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    let labels = column![
        label(&track.title, 22.0, LabelTone::Normal),
        label(artist(model, track), 16.0, LabelTone::Muted),
    ]
    .spacing(gap::XS)
    .width(Fill);
    let controls = row![
        labels,
        player::controls(model, true),
        container(player::volume(model)).align_right(Fill),
    ]
    .align_y(Center)
    .spacing(gap::XL);
    column![controls, player::timeline(model)]
        .spacing(gap::LG)
        .width(Fill)
        .max_width(FOOTER_WIDTH)
        .into()
}
