use super::{App, Message, Player, chrome::Action};
use crate::i18n::Language;
use crate::platform::{MediaKey, desktop::tray_icon};
use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use uikit::tray::Event;

#[cfg(target_os = "linux")]
mod linux;

#[cfg(test)]
#[path = "../../tests/app/tray.rs"]
mod tests;

const SHOW: &str = "show";
const PREVIOUS: &str = "previous";
const TOGGLE: &str = "toggle";
const NEXT: &str = "next";
const QUIT: &str = "quit";

type Error = Box<dyn std::error::Error>;

fn commands(lang: Language) -> [(&'static str, &'static str); 5] {
    [
        (SHOW, lang.show_app()),
        (PREVIOUS, lang.previous_track()),
        (TOGGLE, lang.play_pause()),
        (NEXT, lang.next_track()),
        (QUIT, lang.quit_app()),
    ]
}

fn icon(light: bool) -> Result<Icon, Error> {
    let (rgba, size) = tray_icon(light)?.into_raw();
    Ok(Icon::from_rgba(rgba, size.width, size.height)?)
}

pub(super) struct NativeMenu {
    _icon: TrayIcon,
    items: [MenuItem; 5],
}

impl NativeMenu {
    fn build(lang: Language, icon: Icon) -> Result<Self, Error> {
        let items = commands(lang).map(|(id, title)| MenuItem::with_id(id, title, true, None));
        let menu = Menu::new();
        for item in &items {
            if matches!(item.id().as_ref(), PREVIOUS | QUIT) {
                menu.append(&PredefinedMenuItem::separator())?;
            }
            menu.append(item)?;
        }
        let tray = TrayIconBuilder::new()
            .with_icon(icon)
            .with_icon_as_template(true)
            .with_tooltip("Nightingale")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;
        Ok(Self { _icon: tray, items })
    }

    fn translate(&self, lang: Language) {
        for (item, (_, label)) in self.items.iter().zip(commands(lang)) {
            item.set_text(label);
            #[cfg(feature = "desktop-test")]
            assert_eq!(item.text(), label);
        }
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub(super) fn refresh(&self, light: bool) -> Result<(), Error> {
        self._icon.set_icon(Some(icon(light)?))?;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub(super) use linux::Tray;
#[cfg(not(target_os = "linux"))]
pub(super) type Tray = NativeMenu;

#[cfg(not(target_os = "linux"))]
impl NativeMenu {
    fn new(lang: Language) -> Result<Self, Error> {
        #[cfg(windows)]
        let light = crate::platform::taskbar::light();
        #[cfg(not(windows))]
        let light = true;
        Self::build(lang, icon(light)?)
    }
}

impl App {
    pub(super) fn sync_tray(&mut self) {
        let Some(model) = &self.model else { return };
        let lang = model.config.language;
        if let Some(tray) = &self.tray {
            tray.translate(lang);
        } else if self.window.id().is_some() {
            self.tray = Tray::new(lang)
                .inspect_err(|_| eprintln!(r#"{{"event":"tray_unavailable"}}"#))
                .ok();
        }
    }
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
