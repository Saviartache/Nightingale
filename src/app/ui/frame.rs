use super::super::chrome::{Action, Window};
use super::{Msg, View};
use iced::widget::{column, container, mouse_area, stack, themer};
use iced::{Color, Fill, Theme, Vector, window};
use uikit::window::{Frame, frame, header, theme_switch};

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

pub(in crate::app) fn frame<'a>(window: &Window, body: View<'a>, expanded: bool) -> View<'a> {
    if window.mini_layout {
        let compact = window.compact_height();
        if compact.is_none() && window.panels.super_mini() {
            return Frame::new(body).radius(super::mini::pill_radius()).into();
        }
        let radius = compact.map_or(frame::RADIUS, super::mini::compact_radius);
        let frame = Frame::new(stack![body, grip(window)]).radius(radius);
        if let Some((height, anchored)) = window.folding_frame() {
            let mut frame = frame.build().height(height);
            if let Some(size) = window.compact_size() {
                frame = frame.width(size.width);
            }
            let frame = container(frame).width(Fill).height(Fill);
            return if anchored {
                frame.align_right(Fill).align_bottom(Fill).into()
            } else {
                frame.into()
            };
        }
        return frame.into();
    }
    let id = window.id().unwrap_or_else(window::Id::unique);
    let title = header(id, "")
        .rounded(corner(window))
        .on_close(Msg::Close)
        .on_minimize(Msg::Window(Action::Minimize));
    let title = if expanded {
        title
    } else {
        title.extra(theme_switch(Msg::NextTheme))
    };
    let title = title.on_maximize(Msg::Window(Action::ToggleFullscreen));
    let inset = if window.maximized() {
        0.0
    } else {
        frame::INSET
    };
    let origin = (!window.tracking()).then_some(Vector::new(inset, inset));
    let title = drag_area(title.into(), origin);
    let mut screen = stack![column![title, container(body).width(Fill).height(Fill)]];
    if !window.maximized() {
        screen = screen.push(grip(window));
    }
    let frame = Frame::new(screen).maximized(window.maximized());
    if expanded {
        themer(Some(super::fullscreen::THEME.clone()), frame)
            .text_color(|theme| theme.palette().text)
            .into()
    } else {
        frame.into()
    }
}

pub(super) fn drag_area(content: View<'_>, origin: Option<Vector>) -> View<'_> {
    let area = mouse_area(content).on_press(Msg::Window(Action::Press));
    match origin {
        Some(origin) => area
            .on_move(move |point| Msg::Window(Action::Cursor(point + origin)))
            .into(),
        None => area.into(),
    }
}

fn grip(_window: &Window) -> View<'static> {
    let grip = uikit::window::resize_grip_area(Msg::Window(Action::Resize));
    #[cfg(target_os = "macos")]
    let grip = if _window.tracking() {
        grip
    } else {
        grip.on_move(|point| Msg::Window(Action::Grip(point)))
    };
    container(grip).align_right(Fill).align_bottom(Fill).into()
}
