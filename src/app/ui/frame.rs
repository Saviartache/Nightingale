use super::super::chrome::{Action, Window};
use super::{Msg, View, hint};
use iced::widget::{column, container, mouse_area, stack};
use iced::{Color, Fill, Theme, Vector, window};
use uikit::window::{Frame, frame, header, resize_grip, theme_switch};

pub(in crate::app) fn root_style(theme: &Theme) -> iced::theme::Style {
    iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: theme.palette().text,
    }
}

pub(super) fn corner(window: &Window) -> f32 {
    if window.maximized() {
        0.0
    } else {
        frame::RADIUS
    }
}

pub(in crate::app) fn frame<'a>(window: &Window, body: View<'a>) -> View<'a> {
    let id = window.id().unwrap_or_else(window::Id::unique);
    let theme_hint = if cfg!(target_os = "macos") {
        "Сменить тему (⌘T)"
    } else {
        "Сменить тему (Ctrl+T)"
    };
    let title = header(id, "")
        .rounded(corner(window))
        .on_close(Msg::Close)
        .on_minimize(Msg::Window(Action::Minimize))
        .extra(hint(theme_switch(Msg::NextTheme), theme_hint));
    let title = if window.mini {
        title.without_maximize()
    } else {
        title.on_maximize(Msg::Window(Action::Maximize))
    };
    let mut title = mouse_area(title).on_press(Msg::Window(Action::Press));
    if !window.tracking() {
        let inset = if window.maximized() {
            0.0
        } else {
            frame::INSET
        };
        let origin = Vector::new(inset, inset);
        title = title.on_move(move |point| Msg::Window(Action::Cursor(point + origin)));
    }
    let screen = stack![column![title, container(body).width(Fill).height(Fill)]];
    if window.maximized() {
        return Frame::new(screen).maximized(true).into();
    }
    let grip = resize_grip(Msg::Window(Action::Resize));
    #[cfg(target_os = "macos")]
    let grip = if window.tracking() {
        mouse_area(grip)
    } else {
        mouse_area(grip).on_move(|point| Msg::Window(Action::Grip(point)))
    };
    let grip = container(grip).align_right(Fill).align_bottom(Fill);
    Frame::new(screen.push(grip)).into()
}
