use rusqlite::{Connection, OptionalExtension, Transaction, params};

use super::{Database, DbResult};
use crate::core::Track;
use crate::storage::Storage;

impl Database {
    pub async fn upsert(&self, track: Track) -> Result<(), String> {
        self.run(move |db, storage| {
            let tx = db.transaction()?;
            store(&tx, storage, &track)?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn edit(&self, track: Track) -> Result<(), String> {
        self.run(move |db, _| {
            validate(&track)?;
            let tx = db.transaction()?;
            let album = album_id(&tx, &track)?;
            if tx.execute(
                "UPDATE tracks SET title=?2, album_id=?3, edited=1 WHERE id=?1",
                params![track.id, track.title.trim(), album],
            )? == 0
            {
                return Err("Трек не найден".into());
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn favorite(&self, id: String, enabled: bool) -> Result<(), String> {
        self.run(move |db, _| {
            let sql = if enabled {
                "INSERT INTO favorites(track_id) VALUES (?) ON CONFLICT DO NOTHING"
            } else {
                "DELETE FROM favorites WHERE track_id=?"
            };
            db.prepare_cached(sql)?.execute([id])?;
            Ok(())
        })
        .await
    }
}

pub(super) fn validate(track: &Track) -> DbResult<()> {
    for field in [&track.id, &track.provider, &track.source_id, &track.title] {
        if field.trim().is_empty() || field.len() > 8192 || field.contains('\0') {
            return Err("Некорректный идентификатор или название трека".into());
        }
    }
    if track.artist.len() > 4096 || track.album.len() > 4096 {
        return Err("Слишком длинные метаданные".into());
    }
    Ok(())
}

fn album_id(db: &Connection, track: &Track) -> DbResult<i64> {
    let artist = track.artist.trim();
    let album = track.album.trim();
    db.prepare_cached("INSERT INTO artists(name) VALUES (?) ON CONFLICT DO NOTHING")?
        .execute([artist])?;
    db.prepare_cached(
        "INSERT INTO albums(artist_id, title)
         SELECT id, ?2 FROM artists WHERE name=?1 ON CONFLICT DO NOTHING",
    )?
    .execute([artist, album])?;
    Ok(db
        .prepare_cached(
            "SELECT a.id FROM albums a JOIN artists ar ON a.artist_id=ar.id
             WHERE ar.name=?1 AND a.title=?2",
        )?
        .query_row([artist, album], |row| row.get(0))?)
}

pub(super) fn store_unknown(
    tx: &Transaction<'_>,
    storage: &Storage,
    tracks: &[Track],
) -> DbResult<()> {
    let mut known = tx.prepare_cached("SELECT 1 FROM tracks WHERE id=?")?;
    for track in tracks {
        if !known.exists([&track.id])? {
            store(tx, storage, track)?;
        }
    }
    Ok(())
}

pub(super) fn store_playlist_tracks(
    tx: &Transaction<'_>,
    storage: &Storage,
    tracks: &[Track],
) -> DbResult<()> {
    let mut known = tx.prepare_cached(
        "SELECT s.provider=?2 AND s.source_id=?3,
                CASE WHEN t.edited=0 AND a.title='' THEN a.artist_id END
         FROM tracks t JOIN albums a ON a.id=t.album_id
         JOIN track_sources s ON s.track_id=t.id AND s.preferred=1 WHERE t.id=?1",
    )?;
    for track in tracks {
        let fields = [&track.id, &track.provider, &track.source_id];
        let saved = known
            .query_row(fields, |row| {
                Ok((row.get::<_, bool>(0)?, row.get::<_, Option<i64>>(1)?))
            })
            .optional()?;
        match saved {
            None => store(tx, storage, track)?,
            Some((false, _)) => return Err("Источник трека не совпадает с сохранённым".into()),
            Some((true, Some(artist))) => fill_album(tx, artist, track)?,
            Some((true, None)) => {}
        }
    }
    Ok(())
}

fn fill_album(tx: &Transaction<'_>, artist: i64, track: &Track) -> DbResult<()> {
    let album = track.album.trim();
    if album.is_empty() {
        return Ok(());
    }
    validate(track)?;
    tx.prepare_cached(
        "INSERT INTO albums(artist_id, title) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
    )?
    .execute(params![artist, album])?;
    tx.prepare_cached(
        "UPDATE tracks SET album_id=(SELECT id FROM albums WHERE artist_id=?2 AND title=?3)
         WHERE id=?1",
    )?
    .execute(params![track.id, artist, album])?;
    Ok(())
}

fn store(tx: &Transaction<'_>, storage: &Storage, track: &Track) -> DbResult<()> {
    validate(track)?;
    if let Some(art) = &track.artwork
        && !art.starts_with("https://")
        && (!art.starts_with("artwork/") || !storage.media_path(art)?.is_file())
    {
        return Err("Недопустимый путь к обложке".into());
    }
    let album = album_id(tx, track)?;
    tx.prepare_cached("INSERT INTO providers(id) VALUES (?) ON CONFLICT DO NOTHING")?
        .execute([&track.provider])?;
    tx.prepare_cached(
        "INSERT INTO tracks(id, title, album_id, duration_ms, artwork) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET
           title=CASE WHEN edited THEN title ELSE excluded.title END,
           album_id=CASE WHEN edited THEN album_id ELSE excluded.album_id END,
           duration_ms=CASE WHEN excluded.duration_ms>0 THEN excluded.duration_ms ELSE duration_ms END,
           artwork=coalesce(excluded.artwork, artwork)",
    )?
    .execute(params![
        track.id,
        track.title.trim(),
        album,
        i64::try_from(track.duration_ms)?,
        track.artwork
    ])?;
    let written = tx
        .prepare_cached(
            "INSERT INTO track_sources(provider, source_id, track_id, format, quality)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(provider, source_id) DO UPDATE SET
                format=excluded.format, quality=excluded.quality
             WHERE track_id=excluded.track_id",
        )?
        .execute(params![
            track.provider,
            track.source_id,
            track.id,
            track.format,
            track.quality
        ])?;
    if written == 0 {
        return Err("Источник уже привязан к другому треку".into());
    }
    if let Some(path) = &track.local_path {
        if !path.starts_with("music/") || !storage.media_path(path)?.is_file() {
            return Err("Аудиофайл отсутствует в медиатеке".into());
        }
        tx.prepare_cached(
            "INSERT INTO local_files(track_id, path) VALUES (?1, ?2)
             ON CONFLICT(track_id) DO UPDATE SET path=excluded.path",
        )?
        .execute([&track.id, path])?;
    }
    if track.favorite {
        tx.prepare_cached("INSERT INTO favorites(track_id) VALUES (?) ON CONFLICT DO NOTHING")?
            .execute([&track.id])?;
    }
    Ok(())
}
