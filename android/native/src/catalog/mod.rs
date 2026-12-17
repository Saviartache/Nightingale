mod browser;
mod library;
mod query;
mod transfer;

#[cfg(test)]
#[path = "../../tests/catalog/mod.rs"]
mod tests;

use crate::{Command, Selection, Services};
use browser::Browser;
use futures::{FutureExt, StreamExt, future::BoxFuture, stream::FuturesUnordered};
use nightingale::core::Track;
use nightingale::downloads::{DownloadEvent, DownloadManager};
use nightingale::plugins::providers::Call;
use query::Page;
use serde_json::json;
use tokio::sync::mpsc;

struct Catalog {
    services: Services,
    player: mpsc::Sender<Selection>,
    browser: Browser,
    manager: DownloadManager,
    login: FuturesUnordered<Call<'static, ()>>,
    imports: FuturesUnordered<BoxFuture<'static, Result<Track, String>>>,
}

pub(crate) async fn run(
    services: Services,
    mut commands: mpsc::Receiver<Command>,
    player: mpsc::Sender<Selection>,
) {
    let (manager, transfers) = DownloadManager::new(
        services.storage.clone(),
        services.db.clone(),
        services.client.clone(),
        services.filters.clone(),
        2,
        services.providers.clone(),
    );
    tokio::pin!(transfers);
    let mut catalog = Catalog {
        services,
        player,
        manager,
        browser: Browser::default(),
        imports: FuturesUnordered::new(),
        login: FuturesUnordered::new(),
    };
    if let Err(error) = catalog.library().await {
        catalog.services.notice(error).await;
    }
    catalog.browser.open(&catalog.services, Page::Home).await;
    loop {
        let result = tokio::select! {
            command = commands.recv(), if catalog.imports.len() < 16 => {
                let Some(command) = command else { break };
                catalog.command(command).await
            }
            Some(batch) = catalog.browser.pending.next() => {
                catalog.browser.loaded(&catalog.services, batch).await;
                Ok(())
            }
            Some(result) = catalog.login.next() => catalog.signed_in(result).await,
            Some(result) = catalog.imports.next() => catalog.imported(result).await,
            Some(event) = transfers.next() => catalog.transfer(event).await,
        };
        if let Err(error) = result {
            catalog.services.notice(error).await;
        }
    }
    drop(catalog.manager);
    while transfers.next().await.is_some() {}
    while let Some(result) = catalog.imports.next().await {
        if let Err(error) = result {
            catalog.services.notice(error).await;
        }
    }
}

impl Catalog {
    async fn command(&mut self, command: Command) -> Result<(), String> {
        let Command {
            action,
            value,
            number,
        } = command;
        let s = &self.services;
        let browser = &mut self.browser;
        match action.as_str() {
            "browse" => browser.open(s, Page::browse(&value, number)?).await,
            "search" => browser.open(s, Page::search(s, &value, number)?).await,
            "more" => browser.more(s).await,
            "link" => browser.open(s, Page::Link(value.trim().into())).await,
            "select" | "append" => {
                let selection = browser.select(s, &value, action == "append").await?;
                self.send(selection).await?;
            }
            "import" => self
                .imports
                .push(transfer::import(s.clone(), value).boxed()),
            "download" => {
                let track = browser.find(s, &value).await?;
                self.manager.enqueue(vec![transfer::download(s, track)?])?;
            }
            "pauseDownload" => self.manager.pause(value)?,
            "resumeDownload" => self.manager.resume(value)?,
            "cancelDownload" => self.manager.cancel(value)?,
            "favorite" => self.favorite(value).await?,
            "create" | "delete" | "add" | "remove" => {
                self.playlist(&action, value, number).await?;
            }
            "login" => self.sign_in(value)?,
            "logout" => self.sign_out().await?,
            _ => return Err("Неизвестная команда медиатеки".into()),
        }
        Ok(())
    }

    async fn send(&mut self, selection: Selection) -> Result<(), String> {
        self.player
            .send(selection)
            .await
            .map_err(|_| "Плеер завершил работу".into())
    }

    async fn changed(&mut self, track: Track) -> Result<(), String> {
        self.browser.changed(&self.services, &track).await;
        self.send(Selection::Change(Box::new(track))).await
    }

    async fn imported(&mut self, result: Result<Track, String>) -> Result<(), String> {
        let track = result?;
        self.services
            .notice(format!("Добавлено · {}", track.title))
            .await;
        if self.browser.page == Page::Home {
            self.browser.open(&self.services, Page::All).await;
            return self.send(Selection::Change(Box::new(track))).await;
        }
        self.changed(track).await
    }

    async fn transfer(&mut self, event: DownloadEvent) -> Result<(), String> {
        let s = &self.services;
        match event {
            DownloadEvent::Progress(p) => transfer::progress(s, p).await,
            DownloadEvent::Completed(track) => {
                s.notice(format!("Скачано · {}", track.title)).await;
                self.changed(track).await?;
            }
            DownloadEvent::Removed(id) => {
                s.emit(json!({
                    "type":"transfer", "state":"removed", "id":id,
                    "title":"", "bytes":0, "total":0,
                }))
                .await;
            }
            DownloadEvent::Error(error) => return Err(error),
            DownloadEvent::Stopped => return Err("Менеджер загрузок остановлен".into()),
        }
        Ok(())
    }
}
