use super::*;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
pub enum Operation {
    Restore,
    Login,
    Logout,
}

#[derive(Clone)]
pub enum Action {
    Start(&'static str, Operation),
    Done(&'static str, Result<Option<bool>, String>),
}

#[derive(Default)]
pub(super) struct Session {
    pub connected: Option<&'static str>,
    pub busy: Option<Operation>,
    pub error: Option<String>,
}

impl Model {
    pub(super) fn restore_account(&mut self) -> Task<Message> {
        let provider = self
            .providers
            .services()
            .find(|p| p.capabilities().account)
            .map(|p| p.id());
        match provider {
            Some(id) => self.account_action(Action::Start(id, Operation::Restore)),
            None => Task::none(),
        }
    }

    pub(super) fn account_action(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Start(id, op) if self.account.busy.is_none() => {
                self.account.busy = Some(op);
                self.account.error = None;
                let providers = self.providers.clone();
                Task::perform(authorize(providers, id, op), move |result| {
                    Message::Account(Action::Done(id, result))
                })
            }
            Action::Done(id, result) => {
                let op = self.account.busy.take();
                match result {
                    Ok(Some(connected)) => {
                        self.account.connected = connected.then_some(id);
                        if !connected && op == Some(Operation::Logout) {
                            self.clear_audio_cache();
                        }
                        if matches!(self.catalog.page, Page::Service(service) if service == id)
                            && (connected || op == Some(Operation::Logout))
                        {
                            return self.navigate(Page::Service(id));
                        }
                        if op != Some(Operation::Restore)
                            && matches!(
                                self.catalog.page,
                                Page::AccountLikes(_)
                                    | Page::AccountLists(_)
                                    | Page::PublicPlaylist(..)
                            )
                        {
                            return self.navigate(Page::Service(id));
                        }
                        Task::none()
                    }
                    Ok(None) => Task::none(),
                    Err(error) => {
                        self.account.error = Some(error);
                        Task::none()
                    }
                }
            }
            _ => Task::none(),
        }
    }
}

async fn authorize(
    providers: ProviderRegistry,
    id: &'static str,
    op: Operation,
) -> Result<Option<bool>, String> {
    let provider = providers.get(id)?;
    match op {
        Operation::Restore => tokio::time::timeout(Duration::from_secs(15), provider.account())
            .await
            .map_err(|_| "Не удалось восстановить вход. Войдите повторно")?
            .map(Some),
        Operation::Login => {
            let file = if std::env::var_os("NIGHTINGALE_GOOGLE_CLIENT_FILE").is_some() {
                None
            } else {
                let Some(file) = rfd::AsyncFileDialog::new()
                    .set_title("Клиент Google OAuth · Desktop app")
                    .add_filter("Google OAuth", &["json"])
                    .pick_file()
                    .await
                else {
                    return Ok(None);
                };
                Some(file.path().to_owned())
            };
            providers.get(id)?.login(file).await?;
            Ok(Some(true))
        }
        Operation::Logout => provider.logout().await.map(|()| Some(false)),
    }
}
