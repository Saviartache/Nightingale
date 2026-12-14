use rusqlite::params;

use super::{Database, catalog::store_unknown, query};
use crate::core::Track;
use crate::core::queue::Queue;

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
        self.save_playback(Queue::restore(tracks, index), position_ms)
            .await
    }

    pub async fn save_playback(&self, queue: Queue, position_ms: u64) -> Result<(), String> {
        self.run(move |db, storage| {
            let tracks = &queue.tracks;
            if queue.index >= tracks.len().max(1) {
                return Err("Позиция вне очереди".into());
            }
            let mut ranks = Vec::new();
            if let Some(order) = queue.shuffle_order() {
                if order.len() != tracks.len() {
                    return Err("Неверный порядок очереди".into());
                }
                ranks.resize(tracks.len(), 0);
                for (rank, &slot) in order.iter().enumerate() {
                    ranks[slot] = i64::try_from(rank + 1)?;
                }
            }
            let position_ms = i64::try_from(position_ms)?;
            let tx = db.transaction()?;
            store_unknown(&tx, storage, tracks)?;
            tx.execute("DELETE FROM playback_queue", [])?;
            {
                let mut insert = tx.prepare_cached(
                    "INSERT INTO playback_queue(slot, track_id, position_ms, shuffle_rank)
                     VALUES (?1, ?2, ?3, ?4)",
                )?;
                for (slot, track) in tracks.iter().enumerate() {
                    insert.execute(params![
                        i64::try_from(slot)?,
                        track.id,
                        (slot == queue.index).then_some(position_ms),
                        ranks.get(slot).copied().unwrap_or_default()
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
            // Normal saves assign consecutive slots. Only a cascading library
            // deletion can leave holes requiring an ordinal lookup.
            let affected = tx
                .prepare_cached(
                    "UPDATE playback_queue SET position_ms=?2 WHERE slot=CASE
                         WHEN (SELECT min(slot) FROM playback_queue)=0
                          AND (SELECT max(slot) FROM playback_queue)+1=(SELECT count(*) FROM playback_queue)
                         THEN ?1
                         ELSE (SELECT slot FROM playback_queue ORDER BY slot LIMIT 1 OFFSET ?1)
                     END",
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
        let (queue, ms) = self.playback(false).await?;
        Ok((queue.tracks, queue.index, ms))
    }

    pub async fn playback(&self, legacy_shuffle: bool) -> Result<(Queue, u64), String> {
        self.run(move |db, _| {
            let mut stmt = db.prepare_cached(
                "SELECT c.*, q.position_ms, q.shuffle_rank FROM playback_queue q
                 JOIN catalog c ON c.id=q.track_id ORDER BY q.slot",
            )?;
            let mut rows = stmt.query([])?;
            let mut tracks = Vec::new();
            let mut ranks = Vec::new();
            let mut legacy = true;
            let mut current = (0, 0);
            while let Some(row) = rows.next()? {
                if let Some(position) = row.get::<_, Option<i64>>("position_ms")? {
                    current = (tracks.len(), u64::try_from(position)?);
                }
                if let Some(rank) = row.get::<_, Option<i64>>("shuffle_rank")? {
                    legacy = false;
                    if rank > 0 {
                        ranks.push((rank, tracks.len()));
                    }
                }
                tracks.push(query::track(row)?);
            }
            let mut queue = Queue::restore(tracks, current.0);
            if !ranks.is_empty() {
                // A cascade can leave gaps after removing a file from the library.
                ranks.sort_unstable();
                if ranks.windows(2).any(|pair| pair[0].0 == pair[1].0)
                    || !queue.restore_order(ranks.into_iter().map(|(_, slot)| slot).collect())
                {
                    return Err("Неверный порядок очереди".into());
                }
            } else if legacy && legacy_shuffle {
                queue.toggle_shuffle();
            }
            Ok((queue, current.1))
        })
        .await
    }
}
