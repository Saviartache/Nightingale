mod options;
mod queue;

use super::*;
use crate::app::fullscreen::Action;
#[cfg(all(test, feature = "desktop-test"))]
pub(super) use uikit::tokens::media::THEME;
use uikit::widgets::media::Mode;
use uikit::widgets::media::stage::{Controls, Stage};
use uikit::widgets::visualizer::{Grid, Slot};
use uikit::widgets::{DialogFrame, Stack, overlay};

pub(super) fn view(model: &Model, corner: f32) -> View<'_> {
    let lang = model.config.language;
    let Some(track) = model.player.queue.current() else {
        return EmptyState::new(lang.no_track()).into();
    };
    let levels = model.native.levels();
    let grid = Grid {
        cover: model.artwork.thumbnail(track),
        slot: Slot::default(),
        levels: move || levels.sample(),
        revision: model.native.revision(),
        options: model.config.pixel_grid.into(),
        accent: model.artwork.accent(track),
        corner,
        sidebar: model.fullscreen.sidebar_open(),
    };
    let stage = playback(model, track, grid.slot.clone());
    let pinned = model.fullscreen.sidebar_open()
        || model.fullscreen.effects_open
        || model.equalizer_focus.is_some()
        || model.notice.is_some();
    let mut layers = Stack::with_capacity(2).push(stage);
    if model.fullscreen.effects_open {
        let frame = DialogFrame::new(lang.line_effects(), Msg::Screen(Action::ToggleEffects))
            .padding([gap::XS, gap::MD]);
        layers = layers.push(overlay::popover(
            line_effects::view(model, true),
            388.,
            frame,
        ));
    }
    grid.view(layers, pinned)
}

fn playback<'a>(model: &'a Model, track: &'a Track, slot: Slot) -> View<'a> {
    let lang = model.config.language;
    let source = match model.providers.find(&track.provider) {
        Some(provider) => lang.provider(provider.name()),
        None if track.local_path.is_some() => lang.on_device(),
        None => lang.service_unavailable(),
    };
    Stage {
        slot,
        artwork: model.artwork.get(track),
        title: &track.title,
        has_artist: !track.artist.trim().is_empty(),
        heading: lang.now_playing(),
        source,
        collapse: Msg::Fullscreen,
        effects: Mode {
            symbol: glyph::SLIDERS,
            active: model.fullscreen.effects_open || model.config.pixel_grid.effects.is_active(),
            action: Msg::Screen(Action::ToggleEffects),
        },
        queue: Mode {
            symbol: icons::QUEUE,
            active: model.fullscreen.queue_open(),
            action: Msg::Screen(Action::ToggleQueue),
        },
    }
    .view_with_lyrics(
        Mode {
            symbol: icons::LYRICS,
            active: model.fullscreen.lyrics_open(),
            action: model
                .lyrics_enabled(model.fullscreen.lyrics_open())
                .then_some(Msg::Screen(Action::ToggleLyrics)),
        },
        move |size| artist(model, track, size),
        move || {
            if model.fullscreen.lyrics_open() {
                lyrics::view(model, Scale::Large)
            } else {
                queue::view(model)
            }
        },
        move |scale| Controls {
            transport: player::transport(model),
            volume: player::volume(model, scale),
            timeline: player::timeline(model),
            notice: notice(model),
        },
        move |display| equalizer::overlay(model, display),
    )
}
