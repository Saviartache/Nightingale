use super::*;
use std::time::Duration;
use tokio::sync::oneshot;

#[cfg(test)]
#[path = "../../tests/app/account.rs"]
mod tests;

#[derive(Clone, Copy, PartialEq)]
pub enum Operation {
    Restore,
    Login,
    Logout,
}

#[derive(Clone)]
pub enum Action {
    Cancel,
    ToggleSetup,
    ClientId(String),
    ClientSecret(String),
    Console(&'static str),
    Start(&'static str, Operation),
    Done(&'static str, Result<(bool, Option<String>), String>),
}

#[derive(Default)]
pub(super) struct Session {
    pub connected: Option<&'static str>,
    pub busy: Option<Operation>,
    pub error: Option<String>,
    pub setup: Setup,
    cancel: Option<oneshot::Sender<()>>,
}

#[derive(Default)]
pub(super) struct Setup {
    pub open: bool,
    pub client_id: String,
    pub client_secret: String,
}

impl Setup {
    fn toggle(&mut self) {
        self.open = !self.open;
        self.client_secret = String::new();
    }

    fn submit(&mut self) -> Option<(String, String)> {
        if !self.open {
            return None;
        }
        self.client_id = self.client_id.trim().to_owned();
        Some((
            self.client_id.clone(),
            std::mem::take(&mut self.client_secret),
        ))
    }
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
        if self.account.busy.is_some() && !matches!(action, Action::Done(..) | Action::Cancel) {
            return Task::none();
        }
        self.account.error = None;
        match action {
            Action::Cancel => {
                if let Some(cancel) = self.account.cancel.take() {
                    let _ = cancel.send(());
                }
            }
            Action::ToggleSetup => self.account.setup.toggle(),
            Action::ClientId(value) | Action::ClientSecret(value) if value.len() > 512 => {
                self.account.error = Some("Слишком длинное значение для клиента Google".into());
            }
            Action::ClientId(value) => self.account.setup.client_id = value,
            Action::ClientSecret(value) => self.account.setup.client_secret = value,
            Action::Console(id) => {
                let providers = self.providers.clone();
                return Task::perform(
                    async move { providers.get(id)?.open_client_console().await },
                    |result| {
                        Message::Notice(result.map(|()| "Открыта консоль Google Cloud".into()))
                    },
                );
            }
            Action::Start(id, op) => {
                self.account.busy = Some(op);
                let providers = self.providers.clone();
                let client = self.account.setup.submit();
                let (cancel, receiver) = oneshot::channel();
                self.account.cancel = (op == Operation::Login).then_some(cancel);
                let request = authorize(providers, id, op, client, receiver);
                return Task::perform(request, move |result| {
                    Message::Account(Action::Done(id, result))
                });
            }
            Action::Done(id, result) => {
                self.account.cancel = None;
                let op = self.account.busy.take();
                match result {
                    Ok((connected, client_id)) => {
                        self.account.setup.open = false;
                        if let Some(client_id) = client_id {
                            self.account.setup.client_id = client_id;
                        }
                        return self.account_changed(id, connected, op);
                    }
                    Err(error) => self.account.error = Some(error),
                }
            }
        }
        Task::none()
    }

    fn account_changed(
        &mut self,
        id: &'static str,
        connected: bool,
        op: Option<Operation>,
    ) -> Task<Message> {
        self.account.connected = connected.then_some(id);
        if !connected && op == Some(Operation::Logout) {
            self.clear_audio_cache();
        }
        let reload = match &self.catalog.page {
            Page::Service(service) => {
                *service == id && (connected || op == Some(Operation::Logout))
            }
            Page::AccountLikes(service)
            | Page::AccountLists(service)
            | Page::PublicPlaylist(service, _) => *service == id && op != Some(Operation::Restore),
            _ => false,
        };
        if reload {
            return self.navigate(Page::Service(id));
        }
        Task::none()
    }
}

async fn authorize(
    providers: ProviderRegistry,
    id: &'static str,
    op: Operation,
    client: Option<(String, String)>,
    cancel: oneshot::Receiver<()>,
) -> Result<(bool, Option<String>), String> {
    let provider = providers.get(id)?;
    match op {
        Operation::Restore => tokio::time::timeout(Duration::from_secs(15), provider.account())
            .await
            .map_err(|_| "Не удалось восстановить вход. Войдите повторно")?,
        Operation::Login => {
            let (id, secret) = client.unwrap_or_default();
            provider.login(id, secret, cancel).await?;
            Ok((true, None))
        }
        Operation::Logout => provider.logout().await.map(|()| (false, None)),
    }
}
