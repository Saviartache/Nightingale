use rusqlite::params;

use super::{Database, catalog::store_unknown, query};
use crate::core::Track;

impl Database {
    pub async fn save_queue(
        &self,
        tracks: Vec<Track>,
        index: usize,
        position_ms: u64,
    ) -> Result<(), String> {
        if index >= tracks.len().max(1) {
            return Err("Позиция вне очереди".into());
        }
        self.run(move |db, storage| {
            let position_ms = i64::try_from(position_ms)?;
            let tx = db.transaction()?;
            store_unknown(&tx, storage, &tracks)?;
            tx.execute("DELETE FROM playback_queue", [])?;
            {
                let mut insert = tx.prepare_cached(
                    "INSERT INTO playback_queue(slot, track_id, position_ms) VALUES (?1, ?2, ?3)",
                )?;
                for (slot, track) in tracks.iter().enumerate() {
                    insert.execute(params![
                        i64::try_from(slot)?,
                        track.id,
                        (slot == index).then_some(position_ms)
                    ])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn checkpoint(&self, index: usize, position_ms: u64) -> Result<(), String> {
        self.run(move |db, _| {
            let tx = db.transaction()?;
            tx.prepare_cached(
                "UPDATE playback_queue SET position_ms=NULL WHERE position_ms IS NOT NULL",
            )?
            .execute([])?;
            let affected = tx
                .prepare_cached(
                    "UPDATE playback_queue SET position_ms=?2 WHERE slot=(
                         SELECT slot FROM playback_queue ORDER BY slot LIMIT 1 OFFSET ?1
                     )",
                )?
                .execute([i64::try_from(index)?, i64::try_from(position_ms)?])?;
            if affected == 0 {
                return Err("Позиция вне очереди".into());
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn queue(&self) -> Result<(Vec<Track>, usize, u64), String> {
        self.run(|db, _| {
            let mut stmt = db.prepare_cached(
                "SELECT c.*, q.position_ms FROM playback_queue q
                 JOIN catalog c ON c.id=q.track_id ORDER BY q.slot",
            )?;
            let mut rows = stmt.query([])?;
            let mut tracks = Vec::new();
            let mut current = (0, 0);
            while let Some(row) = rows.next()? {
                if let Some(position) = row.get::<_, Option<i64>>("position_ms")? {
                    current = (tracks.len(), u64::try_from(position)?);
                }
                tracks.push(query::track(row)?);
            }
            Ok((tracks, current.0, current.1))
        })
        .await
    }

    pub async fn record(&self, id: String) -> Result<(), String> {
        self.run(move |db, _| {
            let tx = db.transaction()?;
            tx.prepare_cached("INSERT INTO playback_history(track_id) VALUES (?)")?
                .execute([id])?;
            tx.prepare_cached("DELETE FROM playback_history WHERE id<=?")?
                .execute([tx.last_insert_rowid() - 10_000])?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn recent(&self) -> Result<Vec<Track>, String> {
        self.run(|db, _| {
            query::select(
                db,
                "SELECT c.* FROM (
                    SELECT track_id, max(id) AS latest FROM playback_history
                    GROUP BY track_id ORDER BY latest DESC LIMIT 50
                 ) h JOIN catalog c ON c.id=h.track_id ORDER BY h.latest DESC",
                [],
            )
        })
        .await
    }
}
