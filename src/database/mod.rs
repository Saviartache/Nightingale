#[cfg(any(feature = "desktop", test))]
mod artwork;
mod catalog;
mod context;
mod downloads;
mod history;
mod listening;
pub(crate) use listening::{ArtistHistory, ListeningProfile};
mod maintenance;
mod media;
mod playlists;
mod query;
mod queue;
#[cfg(any(feature = "desktop", test))]
pub(crate) use queue::{ContextCursor, PlaybackAppend, SavedPlayback};
#[cfg(feature = "desktop")]
mod recommendations;
#[cfg(any(feature = "desktop", test))]
mod smart;

#[cfg(test)]
#[path = "../../tests/database/mod.rs"]
mod tests;

use std::thread;
use std::time::Duration;

use rusqlite::Connection;
use tokio::sync::{mpsc, oneshot};

use crate::storage::Storage;

type DbResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
type Job = Box<dyn FnOnce(&mut Connection, &Storage) + Send>;

const MIGRATIONS: &[&str] = &[
    include_str!("../../scripts/migrations/001_catalog.sql"),
    include_str!("../../scripts/migrations/002_queue_order.sql"),
    include_str!("../../scripts/migrations/003_artwork_previews.sql"),
    include_str!("../../scripts/migrations/004_smart_playlists.sql"),
    include_str!("../../scripts/migrations/005_playback_context.sql"),
    include_str!("../../scripts/migrations/006_playback_resume.sql"),
    include_str!("../../scripts/migrations/007_search_queue.sql"),
];
const APP_ID: i32 = 0x4e47414c;

#[derive(Clone, Debug)]
pub struct Database {
    jobs: mpsc::Sender<Job>,
}

impl Database {
    pub fn open(storage: &Storage) -> Result<Self, String> {
        let storage = storage.clone();
        let (jobs, mut pending) = mpsc::channel::<Job>(64);
        let (ready, wait) = std::sync::mpsc::sync_channel(1);
        thread::Builder::new()
            .name("nightingale-db".into())
            .spawn(move || {
                let mut db = match connect(&storage) {
                    Ok(db) => db,
                    Err(error) => {
                        let _ = ready.send(Err(error.to_string()));
                        return;
                    }
                };
                if ready.send(Ok(())).is_err() {
                    return;
                }
                while let Some(job) = pending.blocking_recv() {
                    job(&mut db, &storage);
                }
            })
            .map_err(|e| e.to_string())?;
        wait.recv().map_err(|e| e.to_string())??;
        Ok(Self { jobs })
    }

    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection, &Storage) -> DbResult<T> + Send + 'static,
    ) -> Result<T, String> {
        let (reply, result) = oneshot::channel();
        self.jobs
            .send(Box::new(move |db, storage| {
                let response = work(db, storage).map_err(|e| e.to_string());
                // A cancelled UI task has no receiver. Finish queued writes in order.
                let _ = reply.send(response);
            }))
            .await
            .map_err(|_| "Поток базы данных завершился")?;
        result.await.map_err(|e| e.to_string())?
    }
}

fn connect(storage: &Storage) -> DbResult<Connection> {
    let mut db = Connection::open(storage.resolve("database.sqlite3")?)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON;
         PRAGMA trusted_schema=OFF;
         PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;",
    )?;
    migrate(&mut db)?;
    Ok(db)
}

fn migrate(db: &mut Connection) -> DbResult<()> {
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let version = tx.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))? as usize;
    let id: i32 = tx.pragma_query_value(None, "application_id", |row| row.get(0))?;
    if version > MIGRATIONS.len() || (version != 0 && id != APP_ID) || (version == 0 && id != 0) {
        return Err("Несовместимая версия базы данных".into());
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(version) {
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "application_id", APP_ID)?;
        tx.pragma_update(None, "user_version", u32::try_from(index + 1)?)?;
    }
    tx.commit()?;
    Ok(())
}
