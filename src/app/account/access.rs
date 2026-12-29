use super::{Action, Dialog, Message, Model, Task};
use crate::plugins::providers::{PlaybackAccess, Refusal};

#[cfg(all(test, feature = "spotify"))]
#[path = "../../../tests/app/access.rs"]
mod tests;

impl Model {
    pub(super) fn check_playback(&mut self, id: &'static str, again: bool) -> Task<Message> {
        let check = self
            .providers
            .registered_service(id)
            .and_then(|p| p.account())
            .and_then(|a| a.check_playback(again));
        let Some(check) = check else {
            return Task::none();
        };
        if again && !self.login.checking.insert(id) {
            return Task::none();
        }
        Task::perform(check, move |r| {
            Message::Account(Action::Access(id, again, r))
        })
    }

    pub(super) fn playback_checked(
        &mut self,
        id: &'static str,
        again: bool,
        result: Result<PlaybackAccess, String>,
    ) -> Task<Message> {
        if again {
            self.login.checking.remove(id);
        }
        let Some(provider) = self.providers.find(id) else {
            return Task::none();
        };
        match result {
            Ok(PlaybackAccess::Closed) => self.refuse(id, Refusal::Account),
            Ok(PlaybackAccess::Open) if again => {
                let name = provider.name();
                self.notify(Ok(format!("{name} · воспроизведение доступно")));
                Task::none()
            }
            Ok(PlaybackAccess::Unknown) if again => {
                self.error("Не удалось проверить воспроизведение. Повторите позже".into())
            }
            Err(error) if again => self.error(error),
            Err(_) => {
                eprintln!(r#"{{"event":"playback_check_failed"}}"#);
                Task::none()
            }
            Ok(_) => Task::none(),
        }
    }

    /// Explains a refusal without discarding a dialog that is being filled in.
    /// The notice also reaches the mini player and full screen.
    pub(in crate::app) fn refuse(&mut self, id: &'static str, refusal: Refusal) -> Task<Message> {
        if self.dialog.is_none() {
            self.dialog = Some(Dialog::Refused(id, refusal));
        }
        let name = self.providers.find(id).map_or(id, |p| p.name());
        let reason = match refusal {
            Refusal::Account => "воспроизведение закрыто для этого аккаунта",
            Refusal::Now => "сервис временно не отдаёт треки",
        };
        self.error(format!("{name} · {reason}"))
    }

    pub(super) fn replay(&mut self) -> Task<Message> {
        self.dialog = None;
        self.notice = None;
        self.play_current()
    }
}
