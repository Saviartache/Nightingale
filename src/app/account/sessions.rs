use super::{AccountGrant, Action, Call, Login, Message, Model, Storage, Task};

fn update(id: &'static str, epoch: u64, call: Call<'static, ()>) -> Task<Message> {
    Task::perform(call, move |r| {
        Message::Account(Action::Stored(id, epoch, r))
    })
}

impl Login {
    fn grant(&mut self, storage: &Storage, id: &'static str) -> AccountGrant {
        self.grants
            .entry(id)
            .or_insert_with(|| AccountGrant::new(storage, id))
            .renew()
    }

    pub(in crate::app) fn forget(&mut self, storage: &Storage, id: &'static str) -> Task<Message> {
        self.cancel(id);
        let grant = self.grant(storage, id);
        update(
            id,
            grant.epoch(),
            Box::pin(async move { grant.erase().await }),
        )
    }
}

impl Model {
    pub(in crate::app) fn restore_accounts(
        &mut self,
        saved: Vec<&'static str>,
        resume: bool,
    ) -> Task<Message> {
        let mut tasks = Vec::new();
        let mut deferred = false;
        for id in saved {
            if self.config.disabled_providers.contains(id) {
                tasks.push(self.login.forget(&self.storage, id));
                continue;
            }
            let Some(account) = self
                .providers
                .registered_service(id)
                .and_then(|p| p.account())
            else {
                continue;
            };
            let target = self
                .player
                .queue
                .current()
                .filter(|t| resume && t.provider == id && t.local_path.is_none())
                .map(|t| t.id.clone());
            deferred |= target.is_some();
            let grant = self.login.grant(&self.storage, id);
            tasks.push(self.login.begin(id, account.restore(grant), true, target));
        }
        if resume && !deferred {
            tasks.push(self.resume_playback());
        }
        Task::batch(tasks)
    }

    pub(super) fn connected(
        &mut self,
        id: &'static str,
        name: &str,
        restored: bool,
        resume: Option<String>,
    ) -> Task<Message> {
        if !restored {
            self.notify(Ok(format!("{name} · вход выполнен")));
        }
        let save = if restored && id == "yandex" {
            Task::none()
        } else if let Some(account) = self
            .providers
            .registered_service(id)
            .and_then(|p| p.account())
        {
            let grant = self.login.grant(&self.storage, id);
            update(id, grant.epoch(), account.remember(grant))
        } else {
            Task::none()
        };
        let enable = if self.config.disabled_providers.contains(id) {
            self.set_provider(id, true)
        } else {
            self.refresh_providers(id, true)
        };
        let play = if resume.is_some_and(|t| self.player.can_resume_after_login(&t)) {
            self.resume_playback()
        } else {
            Task::none()
        };
        let check = self.check_playback(id, false);
        Task::batch([enable, save, play, check])
    }

    pub(super) fn stored(
        &mut self,
        id: &str,
        epoch: u64,
        result: Result<(), String>,
    ) -> Task<Message> {
        if let Err(error) = result
            && self
                .login
                .grants
                .get(id)
                .is_some_and(|g| g.epoch() == epoch)
        {
            if let Some(provider) = self.providers.find(id) {
                return self.error(format!(
                    "{} · вход выполнен до перезапуска. {error}",
                    provider.name()
                ));
            }
            return self.error(error);
        }
        Task::none()
    }
}
