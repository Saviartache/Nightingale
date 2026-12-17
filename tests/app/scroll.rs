use super::{Id, Operation, Point, Rectangle};
use uikit::testing::widget::operation::Scrollable;
use uikit::widgets::scrollable::AbsoluteOffset;

pub(super) struct Reveal(pub(super) Point);

impl Operation for Reveal {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn scrollable(
        &mut self,
        _: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        _: uikit::Vector,
        state: &mut dyn Scrollable,
    ) {
        if content.contains(self.0) && !bounds.contains(self.0) {
            let y = (self.0.y - bounds.center_y()).min(content.height - bounds.height);
            state.scroll_to(AbsoluteOffset {
                x: None,
                y: Some(y),
            });
            self.0.y -= y;
        }
    }
}
