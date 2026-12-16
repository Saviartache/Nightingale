use super::super::chrome::{Action, Window};
use super::{Msg, View, mini};
use crate::app::mini::Action::SuperMini;
use crate::platform::desktop::MINI_HEAD;
use uikit::window::{Bar, Compact, View as WindowView, frame, grip};
use uikit::{Fill, Vector};

pub(super) fn corner(window: &Window) -> f32 {
    if window.maximized() {
        0.0
    } else {
        frame::RADIUS
    }
}

pub(in crate::app) fn frame<'a>(window: &Window, body: View<'a>) -> WindowView<'a, Msg> {
    if window.mini_layout {
        return compact(window, body);
    }
    let mut bar = Bar::new(
        "",
        Msg::Close,
        Msg::Window(Action::Minimize),
        Msg::NextTheme,
    )
    .maximize(Msg::Window(Action::ToggleFullscreen))
    .on_drag(Msg::Window(Action::Press));
    if !window.tracking() {
        let inset = if window.maximized() {
            0.0
        } else {
            frame::INSET
        };
        let origin = Vector::new(inset, inset);
        bar = bar.on_move(move |point| Msg::Window(Action::Cursor(point + origin)));
    }
    let body = uikit::widget::container(body).width(Fill).height(Fill);
    let overlay = (!window.maximized()).then(|| resize(window));
    WindowView::layered(bar, body, window.maximized(), overlay)
}

fn compact<'a>(window: &Window, body: View<'a>) -> WindowView<'a, Msg> {
    let minimize = if window.alt_pressed {
        Msg::Window(Action::Minimize)
    } else {
        Msg::MiniAction(SuperMini)
    };
    let mut panel = Compact::new(body, Msg::Close, minimize, mini::COVER);
    match window.compact_height() {
        None if window.panels.super_mini() => return panel.folded(mini::pill_radius()).build(),
        Some(height) if height < MINI_HEAD => {
            panel = panel.folded(mini::compact_radius(height));
        }
        _ => {}
    }
    if let Some((height, anchored)) = window.folding_frame() {
        panel = panel.transition(
            height,
            window.compact_size().map(|size| size.width),
            anchored,
        );
    }
    panel.grip(resize(window)).build()
}

fn resize(_window: &Window) -> View<'static> {
    let track = None;
    #[cfg(target_os = "macos")]
    let track = if _window.tracking() {
        track
    } else {
        Some((|point| Msg::Window(Action::Grip(point))) as fn(_) -> _)
    };
    grip(Msg::Window(Action::Resize), track)
}
