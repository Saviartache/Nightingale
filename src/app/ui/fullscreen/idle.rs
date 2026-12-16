use super::{View, album, grid};
use iced::time::Duration;
use iced::{Rectangle, Theme};
use uikit::widgets::{AutoHide, auto_hide};

const TIMEOUT: Duration = Duration::from_secs(3);
const FADE: Duration = Duration::from_millis(240);

pub(super) fn controls(content: View<'_>, pinned: bool, slot: album::Slot) -> View<'_> {
    let panel =
        AutoHide::new(content, TIMEOUT)
            .pinned(pinned)
            .transition(FADE, grid::INTERVAL, slot);
    iced::widget::stack![panel, grid::transition()].into()
}

impl auto_hide::Effect for album::Slot {
    fn before_layout(&self) {
        // A resize can remove the artwork while the controls are hidden.
        self.set_side(0.0);
    }

    fn frame(&self, bounds: Rectangle, fade: f32) {
        self.begin_frame(bounds, fade);
    }

    fn theme(&self) -> Option<Theme> {
        self.tint().map(super::artwork_theme)
    }
}
