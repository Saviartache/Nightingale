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

fn grip(_window: &Window) -> View<'static> {
    #[cfg(not(target_os = "macos"))]
    let grip = uikit::window::resize_grip(Msg::Window(Action::Resize));
    #[cfg(target_os = "macos")]
    let grip = {
        use uikit::window::RESIZE_HANDLE_SIZE as SIDE;

        // The same mouse area must sample the position before capturing the press.
        let grip = mouse_area(iced::widget::Space::new().width(SIDE).height(SIDE))
            .interaction(iced::mouse::Interaction::ResizingDiagonallyDown)
            .on_press(Msg::Window(Action::Resize));
        if _window.tracking() {
            grip
        } else {
            grip.on_move(|point| Msg::Window(Action::Grip(point)))
        }
    };
    container(grip).align_right(Fill).align_bottom(Fill).into()
}
