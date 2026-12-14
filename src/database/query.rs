use rusqlite::{Connection, OptionalExtension, Params, Row, params};

use super::{Database, DbResult};
use crate::core::Track;

pub(super) fn track(row: &Row<'_>) -> rusqlite::Result<Track> {
    let duration: i64 = row.get(7)?;
    Ok(Track {
        id: row.get(1)?,
        provider: row.get(2)?,
        source_id: row.get(3)?,
        title: row.get(4)?,
        artist: row.get(5)?,
        album: row.get(6)?,
        duration_ms: u64::try_from(duration)
            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(7, duration))?,
        format: row.get(8)?,
        quality: row.get(9)?,
        artwork: row.get(10)?,
        local_path: row.get(11)?,
        favorite: row.get(12)?,
    })
}

pub(super) fn select(db: &Connection, sql: &str, values: impl Params) -> DbResult<Vec<Track>> {
    let mut statement = db.prepare_cached(sql)?;
    Ok(statement
        .query_map(values, track)?
        .collect::<Result<_, _>>()?)
}

impl Database {
    pub async fn get(&self, id: String) -> Result<Option<Track>, String> {
        self.run(move |db, _| {
            Ok(db
                .prepare_cached("SELECT * FROM catalog WHERE id=?")?
                .query_row([id], track)
                .optional()?)
        })
        .await
    }

    pub async fn search(
        &self,
        query: String,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Track>, String> {
        if query.len() > 4096 {
            return Err("Слишком длинный поисковый запрос".into());
        }
        self.run(move |db, _| {
            let limit = i64::try_from(limit)?;
            let offset = i64::try_from(offset)?;
            if query.trim().is_empty() {
                return select(
                    db,
                    "WITH page AS MATERIALIZED (
                         SELECT rid FROM tracks ORDER BY title COLLATE NOCASE, id LIMIT ? OFFSET ?
                     )
                     SELECT c.* FROM page p CROSS JOIN catalog c ON c.rid=p.rid
                     ORDER BY c.title COLLATE NOCASE, c.id",
                    [limit, offset],
                );
            }
            let terms: Vec<_> = query
                .split(|c: char| !c.is_alphanumeric())
                .filter(|s| !s.is_empty())
                .take(32)
                .map(|s| format!("\"{s}\"*"))
                .collect();
            if terms.is_empty() {
                return Ok(Vec::new());
            }
            select(
                db,
                "WITH page AS MATERIALIZED (
                     SELECT rowid AS rid FROM track_search WHERE track_search MATCH ?1
                     ORDER BY rowid DESC LIMIT ?2 OFFSET ?3
                 )
                 SELECT c.* FROM page p CROSS JOIN catalog c ON c.rid=p.rid ORDER BY p.rid DESC",
                params![terms.join(" "), limit, offset],
            )
        })
        .await
    }

    pub async fn favorites(&self) -> Result<Vec<Track>, String> {
        self.run(|db, _| {
            select(
                db,
                "SELECT c.* FROM favorites f JOIN catalog c ON c.id=f.track_id
                 ORDER BY f.created DESC, f.rowid DESC",
                [],
            )
        })
        .await
    }

    pub async fn downloaded(&self) -> Result<Vec<Track>, String> {
        self.run(|db, _| {
            select(
                db,
                "SELECT * FROM catalog WHERE path IS NOT NULL AND provider!='local'
                 ORDER BY title COLLATE NOCASE, id",
                [],
            )
        })
        .await
    }

    pub async fn album(&self, album: String) -> Result<Vec<Track>, String> {
        self.run(move |db, _| {
            select(
                db,
                "SELECT * FROM catalog WHERE album=? ORDER BY rid",
                [album],
            )
        })
        .await
    }

    pub async fn artist(&self, artist: String) -> Result<Vec<Track>, String> {
        self.run(move |db, _| {
            select(
                db,
                "SELECT * FROM catalog WHERE artist=? ORDER BY album COLLATE NOCASE, rid",
                [artist],
            )
        })
        .await
    }
}
