use super::{Database, catalog::store_unknown, query};
use crate::core::Track;

const HISTORY_LIMIT: i64 = 10_000;

impl Database {
    pub async fn record_playback(&self, track: Track) -> Result<(), String> {
        self.run(move |db, storage| {
            let tx = db.transaction()?;
            store_unknown(&tx, storage, std::slice::from_ref(&track))?;
            tx.prepare_cached("INSERT INTO playback_history(track_id) VALUES (?)")?
                .execute([track.id])?;
            tx.prepare_cached("DELETE FROM playback_history WHERE id<=?")?
                .execute([tx.last_insert_rowid() - HISTORY_LIMIT])?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn history(&self, offset: usize, limit: usize) -> Result<Vec<Track>, String> {
        self.run(move |db, _| {
            query::select(
                db,
                "SELECT c.* FROM playback_history h JOIN catalog c ON c.id=h.track_id
                 ORDER BY h.id DESC LIMIT ?1 OFFSET ?2",
                [i64::try_from(limit)?, i64::try_from(offset)?],
            )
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
