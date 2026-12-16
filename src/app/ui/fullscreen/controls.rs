use super::*;

pub(in crate::app::ui) fn control(
    symbol: impl Into<icons::Symbol>,
    message: impl Into<Option<Msg>>,
    active: bool,
) -> View<'static> {
    let symbol = symbol.into();
    let button = icons::square(symbol, 44.0, 36.0).on_press_maybe(message.into());
    if player::is_transport_toggle(symbol) {
        button.contrast(Color::WHITE, NIGHT).into()
    } else {
        button.tab(active).into()
    }
}
