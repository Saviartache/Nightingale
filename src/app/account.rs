use super::{Dialog, Message, Model, Task};

#[cfg(all(test, feature = "yandex"))]
#[path = "../../tests/app/account.rs"]
mod tests;

#[derive(Clone)]
pub enum Action {
    OAuth,
    SignIn,
    Checked(&'static str, u64, Result<(), String>),
    Cancel(&'static str, u64),
    SignOut(&'static str),
}

#[derive(Default)]
pub(super) struct Login {
    revision: u64,
    request: Option<(&'static str, iced::task::Handle)>,
}

impl Login {
    pub(super) fn pending(&self, id: &str) -> bool {
        self.request.as_ref().is_some_and(|(key, _)| *key == id)
    }

    pub(super) fn cancel_action(&self, id: &'static str) -> Action {
        Action::Cancel(id, self.revision)
    }

    pub(super) fn cancel(&mut self, id: &str) {
        if self.pending(id) {
            self.request = None;
        }
    }
}

impl Model {
    pub(super) fn account(&mut self, action: Action) -> Task<Message> {
        let id = match action {
            Action::SignOut(id) => id,
            Action::Checked(id, revision, _) | Action::Cancel(id, revision) => {
                if self.login.revision != revision || !self.login.pending(id) {
                    return Task::none();
                }
                self.login.cancel(id);
                id
            }
            _ => match &self.dialog {
                Some(Dialog::Account(id, _)) => *id,
                _ => return Task::none(),
            },
        };
        let Some(provider) = self.providers.registered_service(id) else {
            return Task::none();
        };
        let Some(account) = provider.account() else {
            return Task::none();
        };
        let name = provider.name();
        match action {
            Action::OAuth => Task::perform(account.open_oauth(), |r| {
                Message::Notice(r.map(|_| String::new()))
            }),
            Action::SignIn => {
                if self.login.request.is_some() {
                    if self.login.pending(id) {
                        return Task::none();
                    }
                    return self.error("Завершите или отмените текущий вход".into());
                }
                let Some(Dialog::Account(_, token)) = &mut self.dialog else {
                    return Task::none();
                };
                if token.trim().is_empty() && !account.browser_sign_in() {
                    return self.error("Введите OAuth-токен".into());
                }
                let login = account.sign_in(std::mem::take(token));
                self.dialog = None;
                self.notice = None;
                let revision = self.login.revision.wrapping_add(1);
                let (task, handle) = Task::perform(login, move |r| {
                    Message::Account(Action::Checked(id, revision, r))
                })
                .abortable();
                self.login.revision = revision;
                self.login.request = Some((id, handle.abort_on_drop()));
                task
            }
            Action::Checked(_, _, Err(error)) => self.error(error),
            Action::Checked(_, _, Ok(())) if !account.signed_in() => Task::none(),
            Action::Checked(_, _, Ok(())) => {
                self.notify(Ok(format!("{name} · вход выполнен")));
                self.set_provider(id, true)
            }
            Action::Cancel(..) => {
                self.notify(Ok(format!("{name} · вход отменён")));
                self.set_provider(id, false)
            }
            Action::SignOut(_) => {
                self.notify(Ok(format!("{name} · выход выполнен")));
                self.set_provider(id, false)
            }
        }
    }

    pub(super) fn reset_provider_audio(&mut self, id: &str) {
        self.login.cancel(id);
        let current = self.player.queue.current();
        if current.is_some_and(|t| t.provider == id)
            && (self.player.starting() || self.player.active && self.player.streaming)
        {
            self.stop();
        }
        self.clear_audio_cache();
    }
}
