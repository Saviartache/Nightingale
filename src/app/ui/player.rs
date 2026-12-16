use super::*;
use crate::app::equalizer::Action;
use crate::core::queue::Repeat;
use crate::platform::MediaKey;
use iced::widget::{column, mouse_area};
use uikit::Sizable;
use uikit::widgets::Slider;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/speaker.rs"]
mod tests;

fn key(key: MediaKey) -> Msg {
    Msg::Player(Player::Key(key))
}

pub(super) fn is_transport_toggle(symbol: icons::Symbol) -> bool {
    matches!(symbol.glyph(), icons::PLAY | icons::PAUSE | glyph::STOP)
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

pub(super) fn skip(model: &Model, forward: bool) -> Option<Msg> {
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

pub(super) fn controls(model: &Model, large: bool) -> View<'_> {
    let action = |symbol: icons::Symbol, message: Option<Msg>, active: Option<bool>| -> View<'_> {
        if large {
            return fullscreen::control(symbol, message, active.unwrap_or_default());
        }
        match active {
            None => tool(symbol.glyph(), message),
            Some(active) => icons::button(symbol)
                .variant(selected(active))
                .on_press_maybe(message)
                .into(),
        }
    };
    transport(model, action, if large { gap::MD } else { gap::XS })
}

pub(super) fn transport<'a>(
    model: &Model,
    action: impl Fn(icons::Symbol, Option<Msg>, Option<bool>) -> View<'a>,
    spacing: f32,
) -> View<'a> {
    let queue = &model.player.queue;
    let repeat = match queue.repeat {
        Repeat::One => icons::REPEAT_ONCE,
        Repeat::All | Repeat::Off => icons::REPEAT,
    };
    row![
        action(
            icons::SHUFFLE.into(),
            Some(key(MediaKey::Shuffle(!queue.shuffle))),
            Some(queue.shuffle)
        ),
        action(icons::SKIP_PREVIOUS.into(), skip(model, false), None),
        action(play_icon(model), toggle(model), Some(true)),
        action(icons::SKIP_NEXT.into(), skip(model, true), None),
        action(
            repeat.into(),
            Some(Msg::Player(Player::Repeat)),
            Some(queue.repeat != Repeat::Off)
        ),
    ]
    .spacing(spacing)
    .align_y(Center)
    .into()
}

pub(super) fn subtitle<'a>(
    model: &Model,
    current: Option<&'a Track>,
    size: f32,
    empty: &'static str,
) -> View<'a> {
    let lang = model.config.language;
    match current {
        _ if model.player.starting() => {
            let status = if model.player.searching() {
                lang.picking_track()
            } else {
                lang.connecting()
            };
            label(status, size, LabelTone::Accent)
        }
        _ if model.buffering() => label(lang.buffering(), size, LabelTone::Accent),
        Some(track) => artist(model, track, size),
        None => label(empty, size, LabelTone::Muted),
    }
}

fn now(model: &Model) -> View<'_> {
    let lang = model.config.language;
    let current = model.player.queue.current();
    let title = current.map_or(lang.no_track(), |t| t.title.as_str());
    let labels = column![
        label(title, size::TITLE, LabelTone::Normal),
        subtitle(model, current, size::LEAD, lang.add_to_queue()),
    ]
    .spacing(gap::XS);
    row![
        Button::new(cover(model, current, 44.0))
            .ghost(false)
            .padding(0)
            .width(44.into())
            .height(44)
            .on_press_maybe(current.map(|_| Msg::Fullscreen)),
        container(labels).clip(true).width(Fill)
    ]
    .spacing(gap::MD)
    .align_y(Center)
    .width(Fill)
    .into()
}

pub(super) fn timeline(model: &Model) -> View<'_> {
    let player = &model.player;
    let total = player.duration;
    let position = player.position.min(total);
    let progress: View<'_> = if total > 0 {
        Slider::new(0.0..=total as f64, position as f64, |v| {
            key(MediaKey::Seek(v as u64))
        })
        .step(250.0)
        .h(16.0)
        .into()
    } else {
        uikit::widgets::ProgressBar::new(0.0).into()
    };
    let clock = |ms| text(time(ms)).size(size::BODY).font(font::MONO);
    row![clock(position), progress, clock(total)]
        .align_y(Center)
        .spacing(gap::MD)
        .into()
}

fn speaker(muted: bool, large: bool) -> View<'static> {
    let symbol = if muted {
        icons::VOLUME_OFF
    } else {
        icons::VOLUME_HIGH
    };
    let mute = Msg::Player(Player::Mute);
    let button = if large {
        fullscreen::control(symbol, mute, false)
    } else {
        tool(symbol, mute)
    };
    mouse_area(button)
        .on_right_press(Msg::Equalizer(Action::Toggle))
        .into()
}

pub(super) fn volume(model: &Model, large: bool) -> View<'_> {
    row![
        speaker(model.config.volume == 0.0, large),
        Slider::new(0.0..=1.0, model.config.volume, |v| key(MediaKey::Volume(v)))
            .step(0.01)
            .w(86.0),
    ]
    .spacing(gap::SM)
    .align_y(Center)
    .into()
}

pub(super) fn bar(model: &Model) -> View<'_> {
    let mut actions = Row::new().align_y(Center).spacing(gap::SM);
    if model
        .player
        .queue
        .current()
        .is_some_and(|t| t.local_path.is_some() && model.providers.can_stream(t))
    {
        actions = actions
            .push(tool(glyph::LINK, Msg::Player(Player::Switch(true))))
            .push(tool(glyph::FILE, Msg::Player(Player::Switch(false))));
    }
    let actions = actions
        .push(volume(model, false))
        .push(tool(icons::QUEUE, Msg::Navigate(Page::Queue)))
        .push(tool(icons::ARROW_COLLAPSE, Msg::Mini));
    Card::new(
        column![
            row![
                now(model),
                controls(model, false),
                container(actions).align_right(Fill)
            ]
            .spacing(gap::MD)
            .align_y(Center),
            timeline(model),
        ]
        .spacing(gap::SM),
    )
    .padding([gap::MD, gap::LG])
    .width(Fill)
    .into()
}

pub(super) fn compact_controls(model: &Model) -> View<'_> {
    row![
        controls(model, false),
        Space::new().width(Fill),
        volume(model, false)
    ]
    .align_y(Center)
    .into()
}
