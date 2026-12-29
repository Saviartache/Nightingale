use std::fs;

use rusqlite::OptionalExtension;
use tempfile::NamedTempFile;

use super::Database;

impl Database {
    pub async fn put_downloads(&self, records: Vec<(String, String)>) -> Result<(), String> {
        self.run(move |db, _| {
            let tx = db.transaction()?;
            let mut stmt = tx.prepare_cached(
                "INSERT INTO downloads(id, data) VALUES (?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET data=excluded.data",
            )?;
            for record in records {
                stmt.execute(record)?;
            }
            drop(stmt);
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn downloads(&self) -> Result<Vec<String>, String> {
        self.run(|db, _| {
            let mut stmt = db.prepare_cached("SELECT data FROM downloads ORDER BY rowid")?;
            Ok(stmt
                .query_map([], |row| row.get(0))?
                .collect::<Result<_, _>>()?)
        })
        .await
    }

    pub async fn remove_download(&self, id: String) -> Result<(), String> {
        self.remove_downloads(vec![id]).await
    }

    pub async fn remove_downloads(&self, ids: Vec<String>) -> Result<(), String> {
        self.run(move |db, _| {
            let tx = db.transaction()?;
            let mut stmt = tx.prepare_cached("DELETE FROM downloads WHERE id=?")?;
            for id in ids {
                stmt.execute([id])?;
            }
            drop(stmt);
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn remove_local(&self, id: String) -> Result<(), String> {
        self.run(move |db, storage| {
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let file = tx
                .query_row(
                    "SELECT path, provider FROM catalog WHERE id=? AND path IS NOT NULL",
                    [&id],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                )
                .optional()?;
            let Some((relative, provider)) = file else {
                return Ok(());
            };
            if !relative.starts_with("music/") {
                return Err("Файл вне медиатеки".into());
            }
            let path = storage.media_path(&relative)?;
            if provider == crate::config::LOCAL_LIBRARY {
                tx.execute("DELETE FROM tracks WHERE id=?", [id])?;
            } else {
                tx.execute("DELETE FROM local_files WHERE track_id=?", [id])?;
            }
            let shared = tx
                .prepare("SELECT 1 FROM local_files WHERE path=?")?
                .exists([relative])?;
            if shared || !path.try_exists()? {
                tx.commit()?;
                return Ok(());
            }
            let staging = NamedTempFile::new_in(&storage.root)?.into_temp_path();
            fs::rename(&path, &staging)?;
            if let Err(error) = tx.commit() {
                let recovery = staging.keep()?;
                fs::rename(recovery, path)?;
                return Err(error.into());
            }
            staging.close()?;
            Ok(())
        })
        .await
    }
}
