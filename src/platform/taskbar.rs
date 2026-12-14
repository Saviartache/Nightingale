use futures::{Stream, stream};
use tokio::sync::mpsc;
use windows::Foundation::TypedEventHandler;
use windows::UI::ViewManagement::UISettings;

// Windows can use different themes for the taskbar and application windows.
pub(crate) fn light() -> bool {
    windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_u32("SystemUsesLightTheme"))
        .is_ok_and(|value| value != 0)
}

pub(crate) fn changes() -> impl Stream<Item = bool> {
    let (sender, receiver) = mpsc::channel(1);
    let watch = Watch::new(sender)
        .inspect_err(|_| eprintln!(r#"{{"event":"taskbar_watch_failed"}}"#))
        .ok();
    stream::unfold(
        (watch, receiver, light()),
        |(watch, mut receiver, previous)| async move {
            while receiver.recv().await.is_some() {
                let current = light();
                if current != previous {
                    return Some((current, (watch, receiver, current)));
                }
            }
            None
        },
    )
}

struct Watch {
    settings: UISettings,
    token: i64,
}

impl Watch {
    fn new(sender: mpsc::Sender<()>) -> windows::core::Result<Self> {
        let settings = UISettings::new()?;
        let token = settings.ColorValuesChanged(&TypedEventHandler::new(move |_, _| {
            // One pending notification covers the latest palette, even during a burst.
            let _ = sender.try_send(());
            Ok(())
        }))?;
        Ok(Self { settings, token })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if self.settings.RemoveColorValuesChanged(self.token).is_err() {
            eprintln!(r#"{{"event":"taskbar_unsubscribe_failed"}}"#);
        }
    }
}
