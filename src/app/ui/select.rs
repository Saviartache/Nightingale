use super::{Msg, View, gap};
pub(super) use uikit::menu::Choice;
use uikit::widgets::Select;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/select.rs"]
mod tests;

pub(super) fn select<'a, T: ToString + PartialEq + Clone + 'a>(
    options: impl IntoIterator<Item = T>,
    selected: Option<T>,
    height: f32,
    on_select: impl Fn(T) -> Msg + 'a,
) -> View<'a> {
    bounded(Select::new(options, selected, on_select).height(height))
}

pub(super) fn bounded<'a, T: ToString + PartialEq + Clone + 'a>(
    select: Select<'a, T, Msg>,
) -> View<'a> {
    select.menu_gap(gap::XS).menu_max_height(180.0).into()
}
