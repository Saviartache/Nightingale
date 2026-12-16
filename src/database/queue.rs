use rusqlite::{Connection, Transaction, params};

use super::{Database, DbResult, catalog::store_unknown, context, query};
use crate::core::{Track, queue::Queue};

#[derive(Default)]
pub(crate) struct SavedPlayback {
    pub queue: Queue,
    pub position_ms: u64,
    pub resume: bool,
}

#[cfg(any(feature = "desktop", test))]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ContextCursor {
    pub slot: usize,
    pub index: usize,
    pub boundary: Option<usize>,
    pub search_end: Option<usize>,
}

#[cfg(any(feature = "desktop", test))]
pub(crate) struct PlaybackAppend {
    pub offset: usize,
    pub last: (usize, String),
    pub shuffle: bool,
    pub tracks: Vec<Track>,
    pub index: usize,
    pub position_ms: u64,
    pub context: Option<ContextCursor>,
}

fn insert_slots(
    tx: &Transaction<'_>,
    tracks: &[Track],
    offset: usize,
    index: usize,
    position_ms: i64,
    rank: impl Fn(usize) -> usize,
) -> DbResult<()> {
    let mut insert = tx.prepare_cached(
        "INSERT INTO playback_queue(slot, track_id, position_ms, shuffle_rank)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (i, track) in tracks.iter().enumerate() {
        let slot = offset + i;
        insert.execute(params![
            i64::try_from(slot)?,
            track.id,
            (slot == index).then_some(position_ms),
            i64::try_from(rank(slot))?
        ])?;
    }
    Ok(())
}

fn replace_slots(tx: &Transaction<'_>, queue: &Queue, position_ms: u64) -> DbResult<()> {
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
            ranks[slot] = rank + 1;
        }
    }
    let position_ms = i64::try_from(position_ms)?;
    tx.execute("DELETE FROM playback_queue", [])?;
    insert_slots(tx, tracks, 0, queue.index, position_ms, |slot| {
        ranks.get(slot).copied().unwrap_or_default()
    })
}

pub(super) fn clear_position(tx: &Transaction<'_>) -> DbResult<()> {
    tx.prepare_cached(
        "UPDATE playback_queue SET position_ms=NULL, resume=0 WHERE position_ms IS NOT NULL",
    )?
    .execute([])?;
    Ok(())
}

#[cfg(any(feature = "desktop", test))]
fn verify_prefix(
    tx: &Transaction<'_>,
    offset: usize,
    last: (usize, String),
    shuffle: bool,
) -> DbResult<()> {
    // A cascade can leave holes in slots or shuffle ranks. Check the last
    // rank in playback order without scanning the entire shuffle column.
    let len = i64::try_from(offset)?;
    let rank = if shuffle { len } else { 0 };
    let mut check = tx.prepare_cached(
        "SELECT 1 FROM playback_queue
         WHERE slot=?1 AND track_id=?2 AND shuffle_rank=?3
           AND (SELECT min(slot) FROM playback_queue)=0
           AND (SELECT max(slot) FROM playback_queue)+1=?4
           AND (SELECT count(*) FROM playback_queue)=?4",
    )?;
    if !check.exists(params![i64::try_from(last.0)?, last.1, rank, len])? {
        return Err("Нужно заново сохранить очередь".into());
    }
    Ok(())
}

impl Database {
    pub async fn save_playback(&self, queue: Queue, position_ms: u64) -> Result<(), String> {
        self.save_session(SavedPlayback {
            queue,
            position_ms,
            resume: false,
        })
        .await
    }

    pub(crate) async fn save_session(&self, session: SavedPlayback) -> Result<(), String> {
        let SavedPlayback {
            queue,
            position_ms,
            resume,
        } = session;
        self.run(move |db, storage| {
            let tx = db.transaction()?;
            store_unknown(&tx, storage, &queue.tracks)?;
            replace_slots(&tx, &queue, position_ms)?;
            if resume {
                tx.execute(
                    "UPDATE playback_queue SET resume=1 WHERE slot=?1",
                    [i64::try_from(queue.index)?],
                )?;
            }
            context::save(&tx, &queue)?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    #[cfg(any(feature = "desktop", test))]
    pub(crate) async fn append_playback(&self, append: PlaybackAppend) -> Result<(), String> {
        let PlaybackAppend {
            offset,
            last,
            shuffle,
            tracks,
            index,
            position_ms,
            context,
        } = append;
        self.run(move |db, storage| {
            let len = offset
                .checked_add(tracks.len())
                .ok_or("Очередь переполнена")?;
            if tracks.is_empty()
                || index >= len
                || context.is_some_and(|cursor| {
                    cursor
                        .search_end
                        .is_some_and(|end| end >= len || end < index.max(cursor.slot))
                })
            {
                return Err("Позиция вне очереди".into());
            }
            let position_ms = i64::try_from(position_ms)?;
            let tx = db.transaction()?;
            verify_prefix(&tx, offset, last, shuffle)?;
            store_unknown(&tx, storage, &tracks)?;
            clear_position(&tx)?;
            if index < offset {
                tx.prepare_cached("UPDATE playback_queue SET position_ms=?2 WHERE slot=?1")?
                    .execute([i64::try_from(index)?, position_ms])?;
            }
            insert_slots(&tx, &tracks, offset, index, position_ms, |slot| {
                if shuffle { slot + 1 } else { 0 }
            })?;
            if let Some(cursor) = context {
                context::append_cursor(&tx, cursor, offset, &tracks)?;
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn checkpoint(&self, index: usize, position_ms: u64) -> Result<(), String> {
        self.run(move |db, _| {
            let tx = db.transaction()?;
            clear_position(&tx)?;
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

    pub async fn playback(&self, legacy_shuffle: bool) -> Result<(Queue, u64), String> {
        let session = self
            .run(move |db, _| read_session(db, legacy_shuffle))
            .await?;
        Ok((session.queue, session.position_ms))
    }

    #[cfg(any(feature = "desktop", test))]
    pub(crate) async fn take_session(&self, legacy_shuffle: bool) -> Result<SavedPlayback, String> {
        self.run(move |db, _| {
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let mut session = read_session(&tx, legacy_shuffle)?;
            if session.queue.deduplicate(true) {
                // Replacing slots clears the one-shot resume flag and detaches the catalog cursor.
                replace_slots(&tx, &session.queue, session.position_ms)?;
                if let Some(context) = session.queue.context.as_ref() {
                    tx.execute(
                        "UPDATE playback_context SET queue_slot=?1, search_end=?2 WHERE id=1",
                        params![
                            context.slot.map(i64::try_from).transpose()?,
                            context.search_end.map(i64::try_from).transpose()?
                        ],
                    )?;
                }
            } else if session.resume {
                tx.execute(
                    "UPDATE playback_queue SET resume=0 WHERE position_ms IS NOT NULL",
                    [],
                )?;
            }
            tx.commit()?;
            Ok(session)
        })
        .await
    }
}

fn read_session(db: &Connection, legacy_shuffle: bool) -> DbResult<SavedPlayback> {
    let mut stmt = db.prepare_cached(
        "SELECT c.*, q.position_ms, q.shuffle_rank, q.resume FROM playback_queue q
         JOIN catalog c ON c.id=q.track_id ORDER BY q.slot",
    )?;
    let mut rows = stmt.query([])?;
    let mut tracks = Vec::new();
    let mut ranks = Vec::new();
    let mut legacy = true;
    let (mut index, mut position_ms, mut resume) = (0, 0, false);
    while let Some(row) = rows.next()? {
        if let Some(position) = row.get::<_, Option<i64>>("position_ms")? {
            index = tracks.len();
            position_ms = u64::try_from(position)?;
            resume = row.get("resume")?;
        }
        if let Some(rank) = row.get::<_, Option<i64>>("shuffle_rank")? {
            legacy = false;
            if rank > 0 {
                ranks.push((rank, tracks.len()));
            }
        }
        tracks.push(query::track(row)?);
    }
    let mut queue = Queue::restore(tracks, index);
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
    match context::load(db) {
        Ok(context) => queue.context = context,
        Err(_) => eprintln!(r#"{{"event":"invalid_playback_context"}}"#),
    }
    Ok(SavedPlayback {
        queue,
        position_ms,
        resume,
    })
}
