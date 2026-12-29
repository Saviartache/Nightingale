mod control;
mod failure;
mod files;
mod model;
mod response;
mod scheduler;
mod source;
mod transfer;

#[cfg(test)]
#[path = "../../tests/downloads/mod.rs"]
mod tests;

use futures::{SinkExt, Stream, StreamExt, channel::mpsc::Sender, stream};
use reqwest::Client;
use tokio::sync::mpsc;

use crate::database::Database;
use crate::network::Filters;
use crate::plugins::providers::ProviderRegistry;
use crate::storage::Storage;

pub use control::Bulk;
use failure::Failure;
pub use failure::RETRIES;
use model::Job;
pub use model::{Download, DownloadEvent, Progress, Status};

/// Unfinished downloads, including paused and failed ones.
pub const CAPACITY: usize = 4096;

#[derive(Clone, Debug)]
pub struct DownloadManager(mpsc::Sender<Command>);

#[derive(Debug)]
enum Command {
    Add(Vec<Download>),
    Limit(usize),
    Pause(String),
    PauseProvider(&'static str),
    Resume(String),
    Cancel(String),
    All(Bulk),
    Shutdown,
}

#[derive(Clone)]
struct Context {
    storage: Storage,
    db: Database,
    client: Client,
    filters: Filters,
    providers: ProviderRegistry,
    events: Sender<DownloadEvent>,
}

impl Context {
    async fn emit(&mut self, event: DownloadEvent) -> Result<(), String> {
        self.events.send(event).await.map_err(|e| e.to_string())
    }

    async fn save(&self, jobs: impl IntoIterator<Item = &Job>) -> Result<(), String> {
        let records = jobs
            .into_iter()
            .map(|job| Ok((job.id().to_owned(), serde_json::to_string(job)?)))
            .collect::<Result<Vec<_>, serde_json::Error>>()
            .map_err(|e| e.to_string())?;
        if records.is_empty() {
            return Ok(());
        }
        self.db.put_downloads(records).await
    }

    async fn progress(&mut self, job: &Job, status: Status) -> Result<(), String> {
        let downloaded = files::part_size(&job.part(&self.storage)?).await?;
        self.emit(DownloadEvent::Progress(job.progress(status, downloaded)))
            .await
    }
}

impl DownloadManager {
    pub fn new(
        storage: Storage,
        db: Database,
        client: Client,
        filters: Filters,
        concurrency: usize,
        providers: ProviderRegistry,
    ) -> (Self, impl Stream<Item = DownloadEvent> + Send + 'static) {
        let (sender, commands) = mpsc::channel(16);
        let (events, receiver) = futures::channel::mpsc::channel(32);
        let worker = async move {
            let mut context = Context {
                storage,
                db,
                client,
                filters,
                providers,
                events,
            };
            let result = scheduler::run(&mut context, commands, concurrency.clamp(1, 8)).await;
            if let Err(error) = result
                && context.emit(DownloadEvent::Error(error)).await.is_err()
            {
                return;
            }
            let _ = context.emit(DownloadEvent::Stopped).await;
        };
        let runner = stream::once(worker).filter_map(|()| std::future::ready(None));
        (Self(sender), stream::select(receiver, runner))
    }

    pub fn enqueue(&self, downloads: Vec<Download>) -> Result<(), String> {
        if downloads.is_empty() || downloads.len() > CAPACITY {
            return Err(format!("Выберите от 1 до {CAPACITY} треков"));
        }
        self.send(Command::Add(downloads))
    }

    pub fn set_limit(&self, limit: usize) -> Result<(), String> {
        if !(1..=8).contains(&limit) {
            return Err("Одновременно можно загружать от 1 до 8 треков".into());
        }
        self.send(Command::Limit(limit))
    }

    pub fn pause(&self, id: String) -> Result<(), String> {
        self.send(Command::Pause(id))
    }

    pub fn pause_provider(&self, id: &'static str) -> Result<(), String> {
        self.send(Command::PauseProvider(id))
    }

    pub fn resume(&self, id: String) -> Result<(), String> {
        self.send(Command::Resume(id))
    }

    pub fn cancel(&self, id: String) -> Result<(), String> {
        self.send(Command::Cancel(id))
    }

    pub fn all(&self, action: Bulk) -> Result<(), String> {
        self.send(Command::All(action))
    }

    pub fn shutdown(&self) -> Result<(), String> {
        self.send(Command::Shutdown)
    }

    fn send(&self, command: Command) -> Result<(), String> {
        self.0.try_send(command).map_err(|error| {
            match error {
                mpsc::error::TrySendError::Full(_) => "Очередь команд занята",
                mpsc::error::TrySendError::Closed(_) => "Менеджер загрузок остановлен",
            }
            .into()
        })
    }
}
