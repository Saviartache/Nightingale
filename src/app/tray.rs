use super::{Message, Player, chrome::Action};
use crate::platform::{MediaKey, desktop::tray_icon};
use uikit::tray::{Event, Item, Tray};

#[cfg(test)]
#[path = "../../tests/app/tray.rs"]
mod tests;

const SHOW: &str = "show";
const PREVIOUS: &str = "previous";
const TOGGLE: &str = "toggle";
const NEXT: &str = "next";
const QUIT: &str = "quit";

pub(super) fn create() -> Result<Tray, Box<dyn std::error::Error>> {
    let menu = vec![
        Item::new(SHOW, "Показать Nightingale"),
        Item::separator(),
        Item::new(PREVIOUS, "Предыдущий трек"),
        Item::new(TOGGLE, "Воспроизвести / Пауза"),
        Item::new(NEXT, "Следующий трек"),
        Item::separator(),
        Item::new(QUIT, "Выйти из Nightingale"),
    ];
    #[cfg(target_os = "linux")]
    let tray = Tray::themed(tray_icon(true)?, tray_icon(false)?, "Nightingale", menu)?;
    #[cfg(windows)]
    let tray = Tray::monochrome(
        tray_icon(crate::platform::taskbar::light())?,
        "Nightingale",
        menu,
    )?;
    #[cfg(not(any(windows, target_os = "linux")))]
    let tray = Tray::monochrome(tray_icon(true)?, "Nightingale", menu)?;
    Ok(tray)
}

#[cfg(windows)]
pub(super) fn refresh(tray: &Tray, light: bool) -> Result<(), Box<dyn std::error::Error>> {
    tray.set_icon(tray_icon(light)?)?;
    Ok(())
}

pub(super) fn message(event: Event) -> Option<Message> {
    let Event::Item(id) = event else {
        return Some(Message::Window(Action::Show));
    };
    Some(match id.as_str() {
        SHOW => Message::Window(Action::Show),
        PREVIOUS => Message::Player(Player::Key(MediaKey::Previous)),
        TOGGLE => Message::Player(Player::Key(MediaKey::Toggle)),
        NEXT => Message::Player(Player::Key(MediaKey::Next)),
        QUIT => Message::Close,
        _ => return None,
    })
}
