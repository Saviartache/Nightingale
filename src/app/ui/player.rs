use super::*;
use crate::app::equalizer::Action;
use crate::core::engine::Recovery;
use crate::core::queue::Repeat;
use crate::platform::MediaKey;
use uikit::widgets::media::{Mode, Transport, queue, tracks};

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/speaker.rs"]
mod tests;

fn key(key: MediaKey) -> Msg {
    Msg::Player(Player::Key(key))
}

pub(super) fn play_icon(model: &Model) -> icons::Symbol {
    if model.player.starting() {
        icons::Symbol::Waiting(glyph::STOP)
    } else if model.buffering() {
        icons::Symbol::Waiting(icons::PAUSE)
    } else if model.player.playing {
        icons::PAUSE.into()
    } else {
        icons::PLAY.into()
    }
}

fn skip(model: &Model, forward: bool) -> Option<Msg> {
    model.can_skip(forward).then(|| {
        key(if forward {
            MediaKey::Next
        } else {
            MediaKey::Previous
        })
    })
}

pub(super) fn toggle(model: &Model) -> Option<Msg> {
    model.player.queue.current().map(|_| key(MediaKey::Toggle))
}

pub(super) fn transport(model: &Model) -> Transport<Msg> {
    let queue = &model.player.queue;
    let repeat = match queue.repeat_mode() {
        Repeat::One => icons::REPEAT_ONCE,
        Repeat::All | Repeat::Off => icons::REPEAT,
    };
    Transport {
        shuffle: Mode {
            symbol: icons::SHUFFLE,
            active: queue.shuffle,
            action: key(MediaKey::Shuffle(!queue.shuffle)),
        },
        previous: skip(model, false),
        toggle: (play_icon(model), toggle(model)),
        next: skip(model, true),
        repeat: Mode {
            symbol: repeat,
            active: queue.repeat_mode() != Repeat::Off,
            action: Msg::Player(Player::Repeat),
        },
    }
}

pub(super) fn queued(
    model: &Model,
    rank: usize,
    slot: usize,
    style: queue::Style<Msg>,
) -> View<'_> {
    let queue = &model.player.queue;
    let track = &queue.tracks[slot];
    let current = (slot == queue.index).then(|| play_icon(model));
    queue::Entry {
        rank,
        current,
        title: &track.title,
        duration_ms: track.duration_ms,
        select: Msg::Player(Player::SelectQueued(slot)),
    }
    .view(style, |size| artist(model, track, size))
}

pub(super) fn subtitle<'a>(
    model: &Model,
    current: Option<&'a Track>,
    size: f32,
    empty: &'static str,
) -> View<'a> {
    let lang = model.config.language;
    match current {
        _ if let Some((attempt, error)) = model.player.retrying() => Ellipsis::new(
            lang.retrying(attempt, Recovery::ATTEMPTS, error),
            size,
            LabelTone::Accent,
        )
        .into(),
        _ if model.player.starting() => {
            let status = if model.player.searching() {
                lang.picking_track()
            } else {
                lang.connecting()
            };
            Ellipsis::new(status, size, LabelTone::Accent).into()
        }
        _ if model.buffering() => Ellipsis::new(lang.buffering(), size, LabelTone::Accent).into(),
        Some(track) => artist(model, track, size),
        None => Ellipsis::new(empty, size, LabelTone::Muted).into(),
    }
}

fn now(model: &Model) -> View<'_> {
    let lang = model.config.language;
    let current = model.player.queue.current();
    let title = current.map_or(lang.no_track(), |t| t.title.as_str());
    tracks::now_playing(
        current.and_then(|track| model.artwork.thumbnail(track)),
        Ellipsis::new(title, size::TITLE, LabelTone::Normal),
        subtitle(model, current, size::LEAD, lang.add_to_queue()),
        current.map(|_| Msg::Fullscreen),
    )
}

pub(super) fn timeline(model: &Model) -> View<'_> {
    let player = &model.player;
    media::timeline(player.position, player.duration, |ms| {
        key(MediaKey::Seek(ms))
    })
}

pub(super) fn volume(model: &Model, scale: Scale) -> View<'static> {
    let secondary = match scale {
        Scale::Compact => Msg::MiniAction(crate::app::mini::Action::Bands),
        _ => Msg::Equalizer(Action::Toggle),
    };
    media::volume(
        model.config.volume,
        scale,
        Msg::Player(Player::Mute),
        secondary,
        |v| key(MediaKey::Volume(v)),
    )
}

pub(super) fn bar(model: &Model) -> View<'_> {
    let mut actions = action_row![];
    if model
        .player
        .queue
        .current()
        .is_some_and(|t| t.local_path.is_some() && model.providers.can_stream(t))
    {
        actions = actions
            .push(Button::tool(glyph::LINK, Msg::Player(Player::Switch(true))))
            .push(Button::tool(
                glyph::FILE,
                Msg::Player(Player::Switch(false)),
            ));
    }
    let lyrics = model.catalog.lyrics_open;
    let actions = actions
        .push(volume(model, Scale::Regular))
        .push(
            Button::tool(icons::QUEUE, Msg::Navigate(Page::Queue))
                .ghost(!lyrics && model.catalog.page == Page::Queue)
                .tooltip(model.config.language.queue()),
        )
        .push(
            Button::<Msg>::tool(
                icons::LYRICS,
                model.lyrics_enabled(lyrics).then_some(Msg::ToggleLyrics),
            )
            .ghost(lyrics)
            .tooltip(lyrics::tooltip(model)),
        )
        .push(Button::tool(icons::ARROW_COLLAPSE, Msg::Mini));
    tracks::bar(now(model), transport(model), actions, timeline(model))
}
