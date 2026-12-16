mod compact;
mod options;
mod queue;

use super::*;
use crate::app::fullscreen::Action;
use uikit::Color;
use uikit::color::with_alpha;
use uikit::tokens::media::NIGHT;
#[cfg(all(test, feature = "desktop-test"))]
pub(super) use uikit::tokens::media::THEME;
use uikit::widget::{Stack, column, responsive};
use uikit::widgets::media::large;
use uikit::widgets::visualizer::{Grid, Slot};

const TITLE_SIZE: f32 = 22.0;
const ARTIST_SIZE: f32 = 16.0;

pub(super) fn view(model: &Model, corner: f32) -> View<'_> {
    let Some(track) = model.player.queue.current() else {
        return container(heading(model.config.language.no_track()))
            .center(Fill)
            .into();
    };
    let slot = Slot::default();
    let levels = model.native.levels();
    let grid = Grid {
        cover: model.artwork.thumbnail(track),
        slot: slot.clone(),
        levels: move || levels.sample(),
        revision: model.native.revision(),
        options: model.config.pixel_grid.into(),
        accent: model.artwork.accent(track),
        corner,
        sidebar: model.fullscreen.queue_open,
    };
    let body = responsive(move |area| {
        if area.height < 330.0 || area.width < 720.0 {
            return compact::view(model, track, area, &slot);
        }
        let small = area.height < 720.0 || area.width < 1000.0;
        let spacing = if small { gap::MD } else { gap::XL };
        let display = column![header(model, track), stage(model, track, slot.clone())]
            .spacing(spacing)
            .width(Fill)
            .height(Fill);
        column![
            equalizer::overlay(model, display),
            notice(model),
            footer(model, track),
        ]
        .spacing(spacing)
        .width(Fill)
        .height(Fill)
        .padding(if small { [16, 24] } else { [24, 48] })
        .into()
    });
    let pinned = model.fullscreen.queue_open
        || model.fullscreen.effects_open
        || model.equalizer_focus.is_some()
        || model.notice.is_some();
    let mut layers = Stack::with_capacity(2).push(body);
    if let Some(panel) = mixer(model) {
        layers = layers.push(panel);
    }
    grid.view(layers, pinned)
}

fn mixer(model: &Model) -> Option<View<'static>> {
    if !model.fullscreen.effects_open {
        return None;
    }
    let toggle = Msg::Screen(Action::ToggleEffects);
    let content = line_effects::view(model, Some(toggle.clone()));
    Some(uikit::widgets::overlay::popover(content, 388., toggle))
}

fn effects_button(model: &Model, compact: bool) -> View<'static> {
    let toggle = if compact {
        icons::button(glyph::SLIDERS)
    } else {
        icons::square(glyph::SLIDERS, 44.0, 36.0)
    };
    let active = model.fullscreen.effects_open || model.config.pixel_grid.effects.is_active();
    toggle
        .on_press(Msg::Screen(Action::ToggleEffects))
        .text_only(active)
        .into()
}

fn header<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    let lang = model.config.language;
    let service = match model.providers.find(&track.provider) {
        Some(provider) => lang.provider(provider.name()),
        None if track.local_path.is_some() => lang.on_device(),
        None => lang.service_unavailable(),
    };
    let source = column![text(lang.now_playing()).size(17), muted(service)].spacing(gap::XS);
    row![
        large(glyph::CHEVRON_DOWN, Msg::Fullscreen, false),
        source,
        Space::new().width(Fill),
        effects_button(model, false),
    ]
    .spacing(gap::SM)
    .align_y(Center)
    .into()
}

fn stage<'a>(model: &'a Model, track: &'a Track, slot: Slot) -> View<'a> {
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
            let pair = row![slot.view(handle, side), queue::view(model)]
                .spacing(gap::XL)
                .height(side)
                .width(Fill);
            return container(pair).align_bottom(Fill).into();
        }
        let height = area.height - labels_height() - gap::MD;
        let side = area.width.min(height).max(0.0);
        let album = column![slot.view(handle, side), labels(model, track)]
            .width(side)
            .spacing(gap::MD);
        container(album).center(Fill).into()
    })
    .into()
}

fn caption<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    use uikit::Sizable;

    let title = Ellipsis::new(&track.title, 28.0, LabelTone::Normal, graphemes).w(uikit::Shrink);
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
    let toggle = large(
        icons::QUEUE,
        Msg::Screen(Action::ToggleQueue),
        model.fullscreen.queue_open,
    );
    let right = row![player::volume(model, Scale::Large), toggle]
        .align_y(Center)
        .spacing(gap::MD);
    let controls = row![
        left,
        player::controls(model, Scale::Large),
        container(right).align_right(Fill),
    ]
    .align_y(Center)
    .spacing(gap::SM);
    column![controls, player::timeline(model)]
        .spacing(gap::LG)
        .width(Fill)
        .into()
}
