use super::{Dialog, Message, Model, Task};
use crate::plugins::providers::{Call, PlaybackAccess};
use crate::storage::{AccountGrant, Storage};
use std::collections::{BTreeMap, BTreeSet};

mod access;
mod sessions;

#[cfg(all(test, feature = "yandex"))]
#[path = "../../tests/app/account.rs"]
mod tests;

#[derive(Clone)]
pub enum Action {
    OAuth,
    SignIn,
    Checked(&'static str, u64, Result<(), String>),
    Stored(&'static str, u64, Result<(), String>),
    Cancel(&'static str, u64),
    SignOut(&'static str),
    CheckPlayback(&'static str),
    Access(&'static str, bool, Result<PlaybackAccess, String>),
    RefusalHelp(&'static str),
    Replay,
}

struct Attempt {
    revision: u64,
    restore: bool,
    resume: Option<String>,
    _handle: uikit::task::Handle,
}

#[derive(Default)]
pub(super) struct Login {
    revision: u64,
    requests: BTreeMap<&'static str, Attempt>,
    grants: BTreeMap<&'static str, AccountGrant>,
    checking: BTreeSet<&'static str>,
}

impl Login {
    pub(super) fn pending(&self, id: &str) -> bool {
        self.requests.contains_key(id)
    }

    pub(super) fn checking(&self, id: &str) -> bool {
        self.checking.contains(id)
    }

    pub(super) fn restoring(&self, id: &str) -> bool {
        self.requests.get(id).is_some_and(|r| r.restore)
    }

    pub(super) fn cancel_action(&self, id: &'static str) -> Action {
        let revision = self.requests.get(id).map_or(0, |r| r.revision);
        Action::Cancel(id, revision)
    }

    pub(super) fn cancel(&mut self, id: &str) {
        self.requests.remove(id);
    }

    fn begin(
        &mut self,
        id: &'static str,
        login: Call<'static, ()>,
        restore: bool,
        resume: Option<String>,
    ) -> Task<Message> {
        let revision = self.revision.wrapping_add(1);
        let (task, handle) = Task::perform(login, move |r| {
            Message::Account(Action::Checked(id, revision, r))
        })
        .abortable();
        self.revision = revision;
        self.requests.insert(
            id,
            Attempt {
                revision,
                restore,
                resume,
                _handle: handle.abort_on_drop(),
            },
        );
        task
    }
}

impl Model {
    pub(super) fn account(&mut self, action: Action) -> Task<Message> {
        let mut resume = None;
        let mut restored = false;
        let id = match action {
            Action::Stored(id, epoch, result) => return self.stored(id, epoch, result),
            Action::CheckPlayback(id) => return self.check_playback(id, true),
            Action::Access(id, again, result) => return self.playback_checked(id, again, result),
            Action::Replay => return self.replay(),
            Action::SignOut(id) | Action::RefusalHelp(id) => id,
            Action::Checked(id, revision, _) | Action::Cancel(id, revision) => {
                let Some(attempt) = self.login.requests.get(id) else {
                    return Task::none();
                };
                if attempt.revision != revision {
                    return Task::none();
                }
                resume = attempt.resume.clone();
                restored = attempt.restore;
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
            Action::RefusalHelp(_) => Task::perform(account.open_refusal_help(), |r| {
                Message::Notice(r.map(|_| String::new()))
            }),
            Action::SignIn => {
                if self.login.pending(id) {
                    return Task::none();
                }
                if self.login.requests.values().any(|r| !r.restore) {
                    return self.error("Завершите или отмените текущий вход".into());
                }
                let Some(Dialog::Account(_, token)) = &mut self.dialog else {
                    return Task::none();
                };
                if token.trim().is_empty() && !account.browser_sign_in() {
                    return self.error("Введите OAuth-токен".into());
                }
                let login = account.sign_in_localized(std::mem::take(token), self.config.language);
                self.dialog = None;
                self.notice = None;
                self.login.begin(id, login, false, None)
            }
            Action::Checked(_, _, Err(error)) if restored => {
                self.error(format!("{name} · {error}"))
            }
            Action::Checked(_, _, Err(error)) => self.error(error),
            Action::Checked(_, _, Ok(())) if !account.signed_in() => Task::none(),
            Action::Checked(_, _, Ok(())) => self.connected(id, name, restored, resume),
            Action::Cancel(..) => {
                self.notify(Ok(format!("{name} · вход отменён")));
                self.set_provider(id, false)
            }
            Action::SignOut(_) => {
                self.notify(Ok(format!("{name} · выход выполнен")));
                self.set_provider(id, false)
            }
            Action::Stored(..) | Action::CheckPlayback(_) | Action::Access(..) | Action::Replay => {
                unreachable!()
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
