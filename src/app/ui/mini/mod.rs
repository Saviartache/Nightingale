mod badge;
mod bands;
mod queue;

use super::*;
use crate::app::chrome::{self, Panel, Panels, Window};
use crate::app::mini::Action;
use crate::platform::MediaKey;
use crate::platform::desktop::{MINI_EQ, MINI_HEAD, SUPER_MINI_SIZE};
use uikit::widgets::column;
use uikit::widgets::media::mini::{Actions, Layout, Playback};
use uikit::widgets::media::{COMPACT_SIDE as CONTROL, compact as button};
use uikit::widgets::{Fold, divider};

pub(super) fn layout(window: &Window) -> Layout {
    let height = window.compact_height().unwrap_or_else(|| {
        if window.panels.super_mini() {
            SUPER_MINI_SIZE.height
        } else {
            MINI_HEAD
        }
    });
    Layout::new(MINI_HEAD, SUPER_MINI_SIZE.height, height)
}

pub(super) fn view<'a>(model: &'a Model, window: &Window) -> View<'a> {
    let panels = &window.panels;
    let compact = window.compact_height();
    if compact.is_none() && panels.super_mini() {
        return header(model, window, false);
    }

    let mut heights = panels.heights();
    if let Some(height) = compact {
        let remaining = (height - MINI_HEAD).max(0.0);
        heights.bands = heights.bands.min(remaining);
        heights.queue = (remaining - heights.bands).min(heights.queue);
    }
    let player = header(model, window, heights.bands > 0.0 || heights.queue > 0.0);
    let (fold_bands, fold_queue) = panels.folding_panels();
    let fold_bands = fold_bands || compact.is_some() && panels.bands;
    let fold_queue = fold_queue || compact.is_some() && panels.expanded;
    let eq = Fold::panel(fold_bands, heights.bands, MINI_EQ, heights.queue, || {
        column![divider(), bands::view(model)]
            .height(MINI_EQ)
            .width(Fill)
            .into()
    });
    let content = Fold::panel(fold_queue, heights.queue, panels.queue_height, 0.0, || {
        if panels.show_lyrics {
            lyrics::view(model, Scale::Compact)
        } else {
            queue::view(model)
        }
    });
    Column::from_vec(vec![player, eq, content])
        .height(Fill)
        .width(Fill)
        .into()
}

fn header<'a>(model: &'a Model, window: &Window, attached: bool) -> View<'a> {
    let player = &model.player;
    let track = player.queue.current();
    let lang = model.config.language;
    let playback = Playback {
        artwork: track.and_then(|t| model.artwork.thumbnail(t)),
        position_ms: player.position,
        duration_ms: player.duration,
        peaks: &model.mini.waveform.peaks,
        seek: track
            .is_some()
            .then_some(|ms| Msg::Player(Player::Key(MediaKey::Seek(ms)))),
        transport: player::transport(model),
    };
    let actions = Actions {
        drag: Msg::Window(chrome::Action::Press),
        moved: |point| Msg::Window(chrome::Action::Cursor(point)),
        restore: Msg::MiniAction(Action::SuperMini),
    };
    layout(window).view(
        playback,
        actions,
        attached,
        |main, sub| {
            let title = track.map_or(lang.no_track(), |t| t.title.as_str());
            (
                Ellipsis::new(title, main, LabelTone::Normal).into(),
                player::subtitle(model, track, sub, lang.add_music()),
            )
        },
        || track.and_then(|track| badge::view(model, track)),
        || {
            let enabled = model.lyrics_enabled(window.panels.lyrics_open());
            (
                tools(&window.panels, enabled),
                player::volume(model, Scale::Compact),
            )
        },
    )
}

fn tools(panels: &Panels, lyrics_enabled: bool) -> View<'static> {
    row![
        button(
            icons::QUEUE,
            Msg::MiniAction(Action::Queue),
            panels.active(Panel::Queue),
        ),
        button::<Msg>(
            icons::LYRICS,
            lyrics_enabled.then_some(Msg::MiniAction(Action::Lyrics)),
            panels.active(Panel::Lyrics),
        ),
        button(glyph::SLIDERS, Msg::MiniAction(Action::Bands), panels.bands),
        button(icons::ARROW_EXPAND, Msg::Mini, false),
    ]
    .into()
}
