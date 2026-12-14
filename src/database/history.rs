use super::{Database, DbResult, catalog::store_unknown, query};
use crate::core::Track;
use rusqlite::Transaction;

impl Database {
    pub async fn record_playback(&self, track: Track) -> Result<(), String> {
        self.run(move |db, storage| {
            let tx = db.transaction()?;
            store_unknown(&tx, storage, std::slice::from_ref(&track))?;
            record(tx, track.id)
        })
        .await
    }

    pub async fn record(&self, id: String) -> Result<(), String> {
        self.run(move |db, _| record(db.transaction()?, id)).await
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

fn record(tx: Transaction<'_>, id: String) -> DbResult<()> {
    tx.prepare_cached("INSERT INTO playback_history(track_id) VALUES (?)")?
        .execute([id])?;
    tx.prepare_cached("DELETE FROM playback_history WHERE id<=?")?
        .execute([tx.last_insert_rowid() - 10_000])?;
    tx.commit()?;
    Ok(())
}
