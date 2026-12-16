use super::{Catalog, Page, Selection, query};
use nightingale::plugins::providers::ProviderAccount;
use serde_json::json;

impl Catalog {
    pub(super) async fn library(&mut self) -> Result<(), String> {
        let s = &self.services;
        let playlists: Vec<_> =
            s.db.playlists()
                .await?
                .into_iter()
                .map(|(id, name)| json!({"id": id, "name": name}))
                .collect();
        let providers: Vec<_> = query::providers(s).map(|p| p.name()).collect();
        let downloadable: Vec<_> = s
            .providers
            .remote()
            .filter(|p| p.capabilities().download)
            .map(|p| p.id())
            .collect();
        let yandex = self.account().is_ok_and(|account| account.signed_in());
        s.emit(json!({
            "type":"library", "playlists":playlists, "providers":providers, "yandex":yandex,
            "downloadable":downloadable,
        }))
        .await;
        Ok(())
    }

    pub(super) async fn favorite(&mut self, id: String) -> Result<(), String> {
        let s = &self.services;
        let mut track = self.browser.find(s, &id).await?;
        track.favorite = !track.favorite;
        if track.favorite {
            s.db.upsert(s.providers.bookmark(&track)).await?;
        } else {
            s.db.favorite(id, false).await?;
        }
        self.changed(track).await
    }

    pub(super) async fn playlist(
        &mut self,
        action: &str,
        value: String,
        id: i64,
    ) -> Result<(), String> {
        let s = &self.services;
        match action {
            "create" => {
                s.db.create_playlist(value).await?;
                return self.library().await;
            }
            "delete" => {
                s.db.delete_playlist(id).await?;
                if self.browser.page == Page::Playlist(id) {
                    self.browser.open(s, Page::Home).await;
                } else if self.browser.page == Page::Favorites {
                    self.browser.open(s, Page::Favorites).await;
                }
                return self.library().await;
            }
            "add" => {
                let track = self.browser.find(s, &value).await?;
                if !s.db.add_track(id, s.providers.bookmark(&track)).await? {
                    return Err("Трек уже есть в плейлисте".into());
                }
                super::notice(s, "Трек добавлен в плейлист").await;
            }
            "remove" => s.db.remove_from_playlist(id, value).await?,
            _ => return Err("Неизвестная команда плейлиста".into()),
        }
        if self.browser.page == Page::Playlist(id) || self.browser.page == Page::Favorites {
            self.browser.open(s, self.browser.page.clone()).await;
        }
        Ok(())
    }

    fn account(&self) -> Result<&dyn ProviderAccount, String> {
        self.services
            .providers
            .registered_remote()
            .find(|p| p.id() == "yandex")
            .and_then(|p| p.account())
            .ok_or("Яндекс Музыка недоступна".into())
    }

    pub(super) fn sign_in(&mut self, token: String) -> Result<(), String> {
        if !self.login.is_empty() {
            return Err("Дождитесь завершения входа".into());
        }
        self.login.push(self.account()?.sign_in(token));
        Ok(())
    }

    pub(super) async fn signed_in(&mut self, result: Result<(), String>) -> Result<(), String> {
        result?;
        let storage = self.services.storage.clone();
        let config = tokio::task::spawn_blocking(move || storage.config())
            .await
            .map_err(|_| "Не удалось открыть настройки")??;
        self.services
            .providers
            .configure_filters(&self.services.filters, config.block_ads);
        self.library().await?;
        super::notice(&self.services, "Яндекс Музыка · вход выполнен").await;
        Ok(())
    }

    pub(super) async fn sign_out(&mut self) -> Result<(), String> {
        self.login.clear();
        self.account()?.sign_out();
        self.services.filters.set_enabled("yandex", false);
        self.send(Selection::SignedOut("yandex")).await?;
        self.browser.open(&self.services, Page::Home).await;
        self.library().await
    }
}
