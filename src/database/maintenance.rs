use rusqlite::backup::{Backup, NO_PROGRESS, StepResult};
use rusqlite::{Connection, MAIN_DB, OpenFlags};
use tempfile::NamedTempFile;

use super::{APP_ID, Database, DbResult, MIGRATIONS, media};

const SNAPSHOT: &str = "backups/database.sqlite3";

impl Database {
    pub async fn backup(&self) -> Result<(), String> {
        self.run(|db, storage| {
            let path = storage.resolve(SNAPSHOT)?;
            let temp = NamedTempFile::new_in(storage.resolve("backups")?)?.into_temp_path();
            db.backup(MAIN_DB, &temp, NO_PROGRESS)?;
            let snapshot = Connection::open(&temp)?;
            snapshot.execute_batch("PRAGMA journal_mode=DELETE;")?;
            verify(&snapshot, db)?;
            let files = media::archive(&snapshot, storage)?;
            snapshot.close().map_err(|(_, e)| e)?;
            temp.persist(path)?;
            media::prune(storage, &files)
        })
        .await
    }

    pub async fn restore(&self) -> Result<(), String> {
        self.run(|db, storage| {
            let path = storage.resolve(SNAPSHOT)?;
            let mut snapshot = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            snapshot.execute_batch("PRAGMA trusted_schema=OFF;")?;
            let read = snapshot.transaction()?;
            verify(&read, db)?;
            db.flush_prepared_statement_cache();
            media::restore(&read, storage, || {
                let restore = Backup::new(&read, db)?;
                if !matches!(restore.step(-1)?, StepResult::Done) {
                    return Err("База данных занята".into());
                }
                Ok(())
            })
        })
        .await
    }
}

fn schema(db: &Connection) -> DbResult<Vec<String>> {
    let mut stmt =
        db.prepare("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY sql")?;
    Ok(stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?)
}

fn verify(snapshot: &Connection, db: &Connection) -> DbResult<()> {
    let id: i32 = snapshot.pragma_query_value(None, "application_id", |row| row.get(0))?;
    let version: u32 = snapshot.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if id != APP_ID || version as usize != MIGRATIONS.len() || schema(snapshot)? != schema(db)? {
        return Err("Несовместимая резервная копия".into());
    }
    let check: String = snapshot.pragma_query_value(None, "quick_check", |row| row.get(0))?;
    if check != "ok" || snapshot.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Err("Повреждённая резервная копия".into());
    }
    Ok(())
}
