mod compact;
mod controls;
mod grid;
mod queue;

use super::*;
use crate::app::fullscreen::Action;
pub(super) use controls::control;
use iced::widget::{column, image, responsive, stack, themer};
use iced::{Color, ContentFit, Shadow, Theme, Vector, color};
use std::sync::LazyLock;
use uikit::color::{mix, with_alpha};

const NIGHT: Color = color!(0x06090e);
pub(super) static THEME: LazyLock<Theme> = LazyLock::new(|| {
    Theme::custom(
        "Nightingale",
        iced::theme::Palette {
            background: NIGHT,
            text: color!(0xf0f5fa),
            primary: color!(0xa7cbee),
            ..Theme::Dracula.palette()
        },
    )
});
const TITLE_SIZE: f32 = 22.0;
const ARTIST_SIZE: f32 = 16.0;

fn artwork_theme(accent: Color) -> Theme {
    Theme::custom(
        "Nightingale",
        iced::theme::Palette {
            primary: mix(accent, Color::WHITE, 0.44),
            background: mix(color!(0x050505), accent, 0.042),
            ..THEME.palette()
        },
    )
}

pub(super) fn view(model: &Model, corner: f32) -> View<'_> {
    let Some(track) = model.player.queue.current() else {
        return container(heading("Нет трека")).center(Fill).into();
    };
    let accent = model.artwork.accent(track);
    let wash = match accent {
        Some(color) => with_alpha(mix(NIGHT, color, 0.42), 0.22),
        None => with_alpha(NIGHT, 0.06),
    };
    let backdrop = container(Space::new().width(Fill).height(Fill)).style(move |_| {
        container::Style::default()
            .background(wash)
            .border(iced::Border::default().rounded(iced::border::bottom(corner)))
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
        column![
            equalizer::overlay(model, display),
            model
                .notice
                .as_ref()
                .map(|(failed, message)| notice(*failed, message)),
            footer(model, track),
        ]
        .spacing(spacing)
        .width(Fill)
        .height(Fill)
        .padding(if small { [16, 24] } else { [24, 48] })
        .into()
    });
    let body: View<'_> = match accent {
        Some(color) => themer(Some(artwork_theme(color)), body).into(),
        None => body.into(),
    };
    stack![backdrop, grid::view(model, corner, accent), body].into()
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
        let Some(handle) = model.artwork.get(track) else {
            if model.fullscreen.queue_open {
                let width = (area.width * 0.46).max(320.0);
                return container(container(queue::view(model)).width(width))
                    .align_right(Fill)
                    .into();
            }
            return container(caption(model, track))
                .center_x(Fill)
                .align_bottom(Fill)
                .into();
        };
        if model.fullscreen.queue_open {
            let available = area.width - gap::XL - (area.width * 0.4).max(300.0);
            let side = available.min(area.height).max(0.0);
            let pair = row![artwork(handle, side, false), queue::view(model)]
                .spacing(gap::XL)
                .height(side)
                .width(Fill);
            return container(pair).align_bottom(Fill).into();
        }
        let height = area.height - labels_height() - gap::MD;
        let side = area.width.min(height).max(0.0);
        let album = column![artwork(handle, side, false), labels(model, track)]
            .width(side)
            .spacing(gap::MD);
        container(album).center(Fill).into()
    })
    .into()
}

fn artwork(handle: image::Handle, side: f32, compact: bool) -> View<'static> {
    if side < 1.0 {
        return Space::new().into();
    }
    let surface = image(handle)
        .width(side)
        .height(side)
        .content_fit(ContentFit::Cover)
        .border_radius(radius::SURFACE);
    container(surface)
        .style(move |theme: &Theme| container::Style {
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

fn caption<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    let title = ellipsis::sized(&track.title, 28.0, LabelTone::Normal, iced::Shrink);
    let artist = (!track.artist.trim().is_empty()).then(|| artist(model, track, ARTIST_SIZE));
    column![title, artist]
        .align_x(Center)
        .spacing(gap::XS)
        .into()
}

fn labels_height() -> f32 {
    let height = text::LineHeight::default();
    height.to_absolute(TITLE_SIZE.into()).0 + gap::XS + height.to_absolute(ARTIST_SIZE.into()).0
}

fn labels<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    column![
        label(&track.title, TITLE_SIZE, LabelTone::Normal),
        artist(model, track, ARTIST_SIZE),
    ]
    .spacing(gap::XS)
    .width(Fill)
    .into()
}

fn footer<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    let left = if model.fullscreen.queue_open {
        labels(model, track)
    } else {
        Space::new().width(Fill).height(labels_height()).into()
    };
    let toggle = control(
        icons::QUEUE,
        Msg::Screen(Action::ToggleQueue),
        model.fullscreen.queue_open,
    );
    let right = row![player::volume(model, true), toggle]
        .align_y(Center)
        .spacing(gap::MD);
    let controls = row![
        left,
        player::controls(model, true),
        container(right).align_right(Fill),
    ]
    .align_y(Center)
    .spacing(gap::SM);
    column![controls, player::timeline(model)]
        .spacing(gap::LG)
        .width(Fill)
        .into()
}
