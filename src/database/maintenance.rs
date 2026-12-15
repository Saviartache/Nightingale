use rusqlite::backup::{Backup, NO_PROGRESS, StepResult};
use rusqlite::{Connection, MAIN_DB, OpenFlags};
use tempfile::NamedTempFile;

use super::{APP_ID, Database, DbResult, MIGRATIONS, context, media, migrate};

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
            let version =
                read.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))? as usize;
            let temp;
            let mut upgraded;
            let source: &Connection = if (1..MIGRATIONS.len()).contains(&version) {
                // Verify the exact historic schema before migrating a private copy.
                let expected = Connection::open_in_memory()?;
                for sql in &MIGRATIONS[..version] {
                    expected.execute_batch(sql)?;
                }
                verify_schema(&read, &expected, version)?;
                temp = NamedTempFile::new_in(storage.resolve("temp")?)?.into_temp_path();
                upgraded = Connection::open(&temp)?;
                upgraded.execute_batch("PRAGMA trusted_schema=OFF;")?;
                copy(&read, &mut upgraded)?;
                migrate(&mut upgraded)?;
                &upgraded
            } else {
                &read
            };
            verify(source, db)?;
            db.flush_prepared_statement_cache();
            media::restore(source, storage, || copy(source, db))
        })
        .await
    }
}

fn copy(source: &Connection, db: &mut Connection) -> DbResult<()> {
    let restore = Backup::new(source, db)?;
    if !matches!(restore.step(-1)?, StepResult::Done) {
        return Err("База данных занята".into());
    }
    Ok(())
}

fn schema(db: &Connection) -> DbResult<Vec<String>> {
    let mut stmt =
        db.prepare("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY sql")?;
    Ok(stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?)
}

fn verify(snapshot: &Connection, db: &Connection) -> DbResult<()> {
    verify_schema(snapshot, db, MIGRATIONS.len())?;
    // A cascade can leave gaps or remove the current slot. Surviving slots must
    // all resolve and share one order: legacy, sequential or unique positive ranks.
    let valid: bool = snapshot.query_row(
        "SELECT count(q.position_ms) <= 1 AND count(s.track_id) = count(*)
            AND (count(q.shuffle_rank) = 0
                 OR count(*) FILTER (WHERE q.shuffle_rank = 0) = count(*)
                 OR count(DISTINCT q.shuffle_rank) FILTER (WHERE q.shuffle_rank > 0) = count(*))
         FROM playback_queue q
         LEFT JOIN track_sources s ON s.track_id = q.track_id AND s.preferred = 1",
        [],
        |row| row.get(0),
    )?;
    if !valid || context::load(snapshot).is_err() {
        return Err("Повреждена очередь в резервной копии".into());
    }
    Ok(())
}

fn verify_schema(snapshot: &Connection, db: &Connection, expected: usize) -> DbResult<()> {
    let id: i32 = snapshot.pragma_query_value(None, "application_id", |row| row.get(0))?;
    let version: u32 = snapshot.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if id != APP_ID || version as usize != expected || schema(snapshot)? != schema(db)? {
        return Err("Несовместимая резервная копия".into());
    }
    let check: String = snapshot.pragma_query_value(None, "quick_check", |row| row.get(0))?;
    if check != "ok" || snapshot.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Err("Повреждённая резервная копия".into());
    }
    Ok(())
}
