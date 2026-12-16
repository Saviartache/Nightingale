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

fn search_terms(query: &str) -> String {
    let mut terms = String::new();
    for word in query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .take(32)
    {
        if !terms.is_empty() {
            terms.push(' ');
        }
        terms.push('"');
        terms.push_str(word);
        terms.push_str("\"*");
    }
    terms
}

impl Database {
    pub async fn merge_saved(&self, mut tracks: Vec<Track>) -> Result<Vec<Track>, String> {
        if tracks.is_empty() {
            return Ok(tracks);
        }
        self.run(move |db, _| {
            let tx = db.transaction()?;
            let mut query = tx.prepare_cached(
                "SELECT c.*, t.edited FROM catalog c JOIN tracks t ON t.rid=c.rid
                 WHERE c.id=?1 AND c.provider=?2 AND c.source_id=?3",
            )?;
            for item in &mut tracks {
                let mut rows = query.query([&item.id, &item.provider, &item.source_id])?;
                if let Some(row) = rows.next()? {
                    merge(item, row)?;
                }
            }
            Ok(tracks)
        })
        .await
    }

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
        self.search_excluding(query, offset, limit, Vec::new())
            .await
    }

    pub(crate) async fn search_excluding(
        &self,
        query: String,
        offset: usize,
        limit: usize,
        disabled: Vec<&'static str>,
    ) -> Result<Vec<Track>, String> {
        if query.len() > 4096 {
            return Err("Слишком длинный поисковый запрос".into());
        }
        self.run(move |db, _| {
            let limit = i64::try_from(limit)?;
            let offset = i64::try_from(offset)?;
            let excluded = (!disabled.is_empty())
                .then(|| serde_json::to_string(&disabled))
                .transpose()?;
            if query.trim().is_empty() {
                return select(
                    db,
                    "WITH page AS MATERIALIZED (
                         SELECT t.rid FROM tracks t
                         WHERE ?3 IS NULL OR NOT EXISTS (
                             SELECT 1 FROM track_sources s
                             WHERE s.track_id=t.id AND s.preferred=1
                             AND s.provider IN (SELECT value FROM json_each(?3))
                             AND NOT EXISTS (SELECT 1 FROM local_files WHERE track_id=t.id)
                         )
                         ORDER BY t.title COLLATE NOCASE, t.id LIMIT ?1 OFFSET ?2
                     )
                     SELECT c.* FROM page p CROSS JOIN catalog c ON c.rid=p.rid
                     ORDER BY c.title COLLATE NOCASE, c.id",
                    params![limit, offset, excluded],
                );
            }
            let terms = search_terms(&query);
            if terms.is_empty() {
                return Ok(Vec::new());
            }
            select(
                db,
                "WITH page AS MATERIALIZED (
                     SELECT rowid AS rid FROM track_search WHERE track_search MATCH ?1
                     AND (?4 IS NULL OR NOT EXISTS (
                         SELECT 1 FROM tracks t JOIN track_sources s ON s.track_id=t.id
                         WHERE t.rid=track_search.rowid AND s.preferred=1
                         AND s.provider IN (SELECT value FROM json_each(?4))
                         AND NOT EXISTS (SELECT 1 FROM local_files WHERE track_id=t.id)
                     ))
                     ORDER BY rowid DESC LIMIT ?2 OFFSET ?3
                 )
                 SELECT c.* FROM page p CROSS JOIN catalog c ON c.rid=p.rid ORDER BY p.rid DESC",
                params![terms, limit, offset, excluded],
            )
        })
        .await
    }

    pub async fn service_tracks(
        &self,
        provider: &'static str,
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
            if !query.trim().is_empty() {
                let terms = search_terms(&query);
                if terms.is_empty() {
                    return Ok(Vec::new());
                }
                return select(
                    db,
                    "SELECT c.* FROM track_search JOIN catalog c ON c.rid=track_search.rowid
                     WHERE track_search MATCH ?1 AND c.provider=?2
                     ORDER BY track_search.rowid DESC LIMIT ?3 OFFSET ?4",
                    params![terms, provider, limit, offset],
                );
            }
            select(
                db,
                "SELECT * FROM catalog WHERE provider=?1
                 ORDER BY title COLLATE NOCASE, id LIMIT ?2 OFFSET ?3",
                params![provider, limit, offset],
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

    pub async fn collection(&self) -> Result<Vec<Track>, String> {
        self.run(|db, _| {
            select(
                db,
                "WITH saved AS (
                    SELECT track_id FROM favorites UNION SELECT track_id FROM local_files
                    UNION SELECT track_id FROM playlist_tracks
                 )
                 SELECT c.* FROM saved s JOIN catalog c ON c.id=s.track_id
                 ORDER BY c.favorite DESC, c.rid DESC",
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

    pub async fn album(&self, album: String, artist: String) -> Result<Vec<Track>, String> {
        self.run(move |db, _| {
            select(
                db,
                "SELECT * FROM catalog WHERE album=?1 AND artist=?2 ORDER BY rid",
                [album, artist],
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

fn merge(item: &mut Track, row: &Row<'_>) -> DbResult<()> {
    item.favorite = row.get("favorite")?;
    item.local_path = row.get("path")?;
    let local = item.local_path.is_some();
    let edited = row.get::<_, bool>("edited")?;
    if local || edited || item.title.is_empty() {
        item.title = row.get("title")?;
    }
    if local || edited || item.artist.is_empty() {
        item.artist = row.get("artist")?;
    }
    if local || edited || item.album.is_empty() {
        let album: String = row.get("album")?;
        if edited || !album.is_empty() {
            item.album = album;
        }
    }
    let duration = u64::try_from(row.get::<_, i64>("duration_ms")?)?;
    if duration > 0 && (local || item.duration_ms == 0) {
        item.duration_ms = duration;
    }
    if local || item.format.is_empty() {
        item.format = row.get("format")?;
    }
    if local || item.quality.is_empty() {
        item.quality = row.get("quality")?;
    }
    let art = row.get::<_, Option<String>>("artwork")?;
    if item.artwork.is_none()
        || art
            .as_ref()
            .is_some_and(|path| path.starts_with("artwork/"))
    {
        item.artwork = art;
    }
    Ok(())
}
