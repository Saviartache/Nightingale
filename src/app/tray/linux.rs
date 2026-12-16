use super::{Error, Language, NativeMenu, icon};
use gtk::{gio, glib::MainContext, prelude::*};
use std::cell::Cell;
use std::rc::Rc;
use tokio::sync::watch;

// GTK and every menu item must stay on the original initialization thread.
pub(in crate::app) struct Tray(watch::Sender<Language>);

impl Tray {
    pub(super) fn new(lang: Language) -> Result<Self, Error> {
        let (sender, changes) = watch::channel(lang);
        std::thread::Builder::new()
            .name("nightingale-tray".into())
            .spawn(move || {
                if run(changes).is_err() {
                    eprintln!(r#"{{"event":"tray_unavailable"}}"#);
                }
            })?;
        Ok(Self(sender))
    }

    pub(super) fn translate(&self, lang: Language) {
        self.0.send_replace(lang);
    }
}

fn run(mut changes: watch::Receiver<Language>) -> Result<(), Error> {
    gtk::init()?;
    let desktop = desktop_settings();
    let light = light_theme(desktop.as_ref());
    let lang = *changes.borrow_and_update();
    let menu = Rc::new(NativeMenu::build(lang, icon(light)?)?);
    let refresh = {
        let tray = Rc::clone(&menu);
        let desktop = desktop.clone();
        let current = Cell::new(light);
        Rc::new(move || {
            let light = light_theme(desktop.as_ref());
            if current.get() != light {
                match tray.refresh(light) {
                    Ok(()) => current.set(light),
                    Err(_) => eprintln!(r#"{{"event":"tray_update_failed"}}"#),
                }
            }
        })
    };
    let scheme = desktop.map(|settings| {
        let refresh = refresh.clone();
        let id = settings.connect_changed(Some("color-scheme"), move |_, _| refresh());
        (settings, id)
    });
    let theme = gtk::Settings::default().map(|settings| {
        let changed = refresh.clone();
        let name = settings.connect_gtk_theme_name_notify(move |_| changed());
        let dark = settings.connect_gtk_application_prefer_dark_theme_notify(move |_| refresh());
        (settings, name, dark)
    });
    MainContext::default().block_on(async {
        while changes.changed().await.is_ok() {
            menu.translate(*changes.borrow_and_update());
        }
    });
    if let Some((settings, id)) = scheme {
        settings.disconnect(id);
    }
    if let Some((settings, name, dark)) = theme {
        settings.disconnect(name);
        settings.disconnect(dark);
    }
    Ok(())
}

fn desktop_settings() -> Option<gio::Settings> {
    let schema =
        gio::SettingsSchemaSource::default()?.lookup("org.gnome.desktop.interface", true)?;
    if schema.path().is_none() || !schema.has_key("color-scheme") {
        return None;
    }
    Some(gio::Settings::new_full(
        &schema,
        gio::SettingsBackend::NONE,
        None,
    ))
}

fn light_theme(desktop: Option<&gio::Settings>) -> bool {
    match desktop.map(|s| s.string("color-scheme")).as_deref() {
        Some("prefer-dark") => return false,
        Some("prefer-light") => return true,
        _ => {}
    }
    if gtk::Settings::default().is_some_and(|s| {
        s.is_gtk_application_prefer_dark_theme()
            || s.gtk_theme_name()
                .is_some_and(|name| name.to_ascii_lowercase().contains("dark"))
    }) {
        return false;
    }
    gtk::Label::new(None)
        .style_context()
        .lookup_color("theme_bg_color")
        .is_none_or(|bg| {
            !uikit::color::is_dark(uikit::Color::from_rgb(
                bg.red() as f32,
                bg.green() as f32,
                bg.blue() as f32,
            ))
        })
}
