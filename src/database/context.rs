#[cfg(any(feature = "desktop", test))]
use rusqlite::OptionalExtension;
use rusqlite::{Connection, Transaction, params};

#[cfg(any(feature = "desktop", test))]
use super::{ContextCursor, Database, queue};
use super::{DbResult, catalog};
use crate::core::Track;
use crate::core::queue::{Context, Queue};
use crate::storage::media_digest;

const INVALID: &str = "Некорректная очередь текущего списка";

fn validate(track: &Track, provider: Option<&str>) -> DbResult<()> {
    catalog::validate(track)?;
    if provider.is_some_and(|id| id != track.provider)
        || track
            .local_path
            .as_deref()
            .is_some_and(|path| !path.starts_with("music/") || media_digest(path).is_none())
        || track.artwork.as_deref().is_some_and(|path| {
            !path.starts_with("https://")
                && (!path.starts_with("artwork/") || media_digest(path).is_none())
        })
    {
        return Err(INVALID.into());
    }
    Ok(())
}

pub(super) fn save(tx: &Transaction<'_>, queue: &Queue) -> DbResult<()> {
    tx.execute("DELETE FROM playback_context", [])?;
    tx.execute("DELETE FROM playback_context_tracks", [])?;
    let Some(context) = queue.context.as_deref() else {
        return Ok(());
    };
    let list = &context.list;
    let current = list.current().ok_or(INVALID)?;
    if let Some(end) = context.search_end
        && (end >= queue.tracks.len()
            || queue.rank() > end
            || context.slot.is_some_and(|slot| {
                slot != queue.index && !(0..=end).any(|rank| queue.slot(rank) == Some(slot))
            }))
    {
        return Err(INVALID.into());
    }
    if list.context.is_some()
        || list.shuffle != queue.shuffle
        || context
            .slot
            .is_some_and(|slot| queue.tracks.get(slot).is_none_or(|t| t.id != current.id))
        || context
            .boundary
            .is_some_and(|rank| rank >= list.tracks.len())
        || list
            .shuffle_order()
            .is_some_and(|s| s.len() != list.tracks.len())
    {
        return Err(INVALID.into());
    }
    let mut insert = tx.prepare_cached(
        "INSERT INTO playback_context_tracks(slot, bookmark, shuffled_slot)
         VALUES (?1, ?2, ?3)",
    )?;
    for (slot, track) in list.tracks.iter().enumerate() {
        validate(track, context.provider.as_deref())?;
        let shuffled = list
            .shuffle_order()
            .map(|order| i64::try_from(order[slot]))
            .transpose()?;
        insert.execute(params![
            i64::try_from(slot)?,
            serde_json::to_string(track)?,
            shuffled
        ])?;
    }
    tx.execute(
        "INSERT INTO playback_context(id, provider, queue_slot, current_slot, boundary, search_end)
         VALUES (1, ?1, ?2, ?3, ?4, ?5)",
        params![
            context.provider,
            context.slot.map(i64::try_from).transpose()?,
            i64::try_from(list.index)?,
            context.boundary.map(i64::try_from).transpose()?,
            context.search_end.map(i64::try_from).transpose()?
        ],
    )?;
    Ok(())
}

fn load_list(db: &Connection, index: usize, provider: Option<&str>) -> DbResult<Queue> {
    let mut statement = db.prepare_cached(
        "SELECT slot, bookmark, shuffled_slot FROM playback_context_tracks ORDER BY slot",
    )?;
    let mut rows = statement.query([])?;
    let mut tracks = Vec::new();
    let mut order = Vec::new();
    while let Some(row) = rows.next()? {
        if row.get::<_, i64>(0)? != i64::try_from(tracks.len())? {
            return Err(INVALID.into());
        }
        let track = serde_json::from_str(row.get_ref(1)?.as_str()?)?;
        validate(&track, provider)?;
        tracks.push(track);
        if let Some(slot) = row.get::<_, Option<i64>>(2)? {
            order.push(usize::try_from(slot)?);
        }
    }
    if index >= tracks.len() {
        return Err(INVALID.into());
    }
    let mut list = Queue::restore(tracks, index);
    if !order.is_empty() && !list.restore_order(order) {
        return Err(INVALID.into());
    }
    Ok(list)
}

fn search_end(db: &Connection, end: i64, slot: Option<i64>) -> DbResult<usize> {
    // Cascades can remove slots on either side of the saved playback rank.
    let mut statement = db.prepare_cached(
        "SELECT count(*) FILTER (WHERE rank <= ?1) - 1
         FROM (SELECT iif(shuffle_rank > 0, shuffle_rank - 1, slot) AS rank, slot, position_ms
               FROM playback_queue)
         HAVING max(rank) >= ?1 AND count(*) FILTER (
             WHERE rank > ?1 AND (slot = ?2 OR position_ms IS NOT NULL)
         ) = 0",
    )?;
    let rank: i64 = statement.query_row(params![end, slot], |r| r.get(0))?;
    Ok(usize::try_from(rank)?)
}

pub(super) fn load(db: &Connection) -> DbResult<Option<Box<Context>>> {
    // A cascade can leave gaps in the saved slots. Playback uses dense indices.
    let mut statement = db.prepare_cached(
        "SELECT provider, current_slot, boundary, q.track_id,
                CASE WHEN queue_slot IS NOT NULL THEN
                    (SELECT count(*) FROM playback_queue WHERE slot < queue_slot)
                END, (SELECT shuffle_rank > 0 FROM playback_queue LIMIT 1), search_end, queue_slot
         FROM playback_context LEFT JOIN playback_queue q ON q.slot = queue_slot WHERE id=1",
    )?;
    let mut rows = statement.query([])?;
    let Some(row) = rows.next()? else {
        if db
            .prepare_cached("SELECT 1 FROM playback_context_tracks")?
            .exists([])?
        {
            return Err(INVALID.into());
        }
        return Ok(None);
    };
    let provider = row.get::<_, Option<String>>(0)?;
    let index = usize::try_from(row.get::<_, i64>(1)?)?;
    let list = load_list(db, index, provider.as_deref())?;
    let position = |column: usize| -> DbResult<Option<usize>> {
        Ok(row
            .get::<_, Option<i64>>(column)?
            .map(usize::try_from)
            .transpose()?)
    };
    let boundary = position(2)?;
    let slot = position(4)?;
    let shuffle = row.get::<_, Option<bool>>(5)?;
    let search_end = row
        .get::<_, Option<i64>>(6)?
        .map(|end| search_end(db, end, row.get(7)?))
        .transpose()?;
    if boundary.is_some_and(|rank| rank >= list.tracks.len())
        || shuffle.is_some_and(|enabled| enabled != list.shuffle)
        || slot.is_some() && row.get_ref(3)?.as_str()? != list.current().ok_or(INVALID)?.id
    {
        return Err(INVALID.into());
    }
    Ok(Some(Box::new(Context {
        list,
        provider,
        slot,
        boundary,
        search_end,
    })))
}

#[cfg(any(feature = "desktop", test))]
fn verify_bookmark(tx: &Transaction<'_>, index: i64, track: &Track) -> DbResult<()> {
    let mut statement = tx.prepare_cached(
        "SELECT 1 FROM playback_context_tracks c
         JOIN track_sources s ON s.track_id=?2 AND s.preferred=1
         WHERE c.slot=?1 AND s.provider=?3 AND s.source_id=?4
           AND json_extract(c.bookmark, '$.id')=?2
           AND json_extract(c.bookmark, '$.provider')=?3
           AND json_extract(c.bookmark, '$.source_id')=?4",
    )?;
    if !statement.exists(params![index, track.id, track.provider, track.source_id])? {
        return Err(INVALID.into());
    }
    Ok(())
}

#[cfg(any(feature = "desktop", test))]
pub(super) fn append_cursor(
    tx: &Transaction<'_>,
    cursor: ContextCursor,
    offset: usize,
    tracks: &[Track],
) -> DbResult<()> {
    let track = cursor
        .slot
        .checked_sub(offset)
        .and_then(|i| tracks.get(i))
        .ok_or(INVALID)?;
    let index = i64::try_from(cursor.index)?;
    verify_bookmark(tx, index, track)?;
    let updated = tx
        .prepare_cached(
            "UPDATE playback_context SET queue_slot=?1, current_slot=?2, boundary=?3, search_end=?4
             WHERE id=1 AND (provider IS NULL OR provider=?5)",
        )?
        .execute(params![
            i64::try_from(cursor.slot)?,
            index,
            cursor.boundary.map(i64::try_from).transpose()?,
            cursor.search_end.map(i64::try_from).transpose()?,
            track.provider
        ])?;
    if updated != 1 {
        return Err(INVALID.into());
    }
    Ok(())
}

#[cfg(any(feature = "desktop", test))]
impl Database {
    pub(crate) async fn checkpoint_context(
        &self,
        index: usize,
        position_ms: u64,
        track: Track,
        context_index: usize,
    ) -> Result<(), String> {
        self.run(move |db, storage| {
            let index = i64::try_from(index)?;
            let context_index = i64::try_from(context_index)?;
            let position_ms = i64::try_from(position_ms)?;
            let tx = db.transaction()?;
            catalog::store_unknown(&tx, storage, std::slice::from_ref(&track))?;
            verify_bookmark(&tx, context_index, &track)?;
            let slot = tx
                .prepare_cached(
                    "UPDATE playback_context SET current_slot=?2
                     WHERE id=1 AND (queue_slot=?1 OR (queue_slot>?1 AND
                         (SELECT count(*) FROM playback_queue WHERE slot < queue_slot)=?1))
                       AND (provider IS NULL OR provider=?3)
                     RETURNING queue_slot",
                )?
                .query_row(params![index, context_index, track.provider], |r| {
                    r.get::<_, i64>(0)
                })
                .optional()?
                .ok_or(INVALID)?;
            queue::clear_position(&tx)?;
            let changed = tx
                .prepare_cached(
                    "UPDATE playback_queue SET track_id=?2, position_ms=?3 WHERE slot=?1",
                )?
                .execute(params![slot, track.id, position_ms])?;
            if changed != 1 {
                return Err(INVALID.into());
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }
}
