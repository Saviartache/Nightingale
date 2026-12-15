use rusqlite::{Connection, Transaction, params};

use super::{Database, DbResult, catalog::store_playlist_tracks, query::select};
use crate::core::Track;

pub(super) fn create(db: &Connection, name: &str) -> DbResult<i64> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 256 || name.chars().any(char::is_control) {
        return Err("Введите название длиной от 1 до 256 символов".into());
    }
    if db
        .prepare_cached("SELECT 1 FROM playlists WHERE name=?")?
        .exists([name])?
    {
        return Err("Плейлист с таким названием уже есть".into());
    }
    Ok(db
        .prepare_cached("INSERT INTO playlists(name) VALUES (?)")?
        .insert([name])?)
}

fn append<'a>(
    tx: &Transaction<'_>,
    playlist: i64,
    ids: impl IntoIterator<Item = &'a str>,
) -> DbResult<usize> {
    if tx
        .prepare_cached("SELECT 1 FROM smart_playlists WHERE playlist_id=?")?
        .exists([playlist])?
    {
        return Err("Состав смарт-плейлиста определяется его условиями".into());
    }
    let mut last: i64 = tx
        .prepare_cached(
            "SELECT coalesce(max(position), -1) FROM playlist_tracks WHERE playlist_id=?",
        )?
        .query_row([playlist], |row| row.get(0))?;
    let mut insert = tx.prepare_cached(
        "INSERT INTO playlist_tracks(playlist_id, track_id, position)
         VALUES (?1, ?2, ?3) ON CONFLICT(playlist_id, track_id) DO NOTHING",
    )?;
    let mut added = 0;
    for id in ids {
        let next = last.checked_add(1).ok_or("Плейлист переполнен")?;
        if insert.execute(params![playlist, id, next])? > 0 {
            last = next;
            added += 1;
        }
    }
    Ok(added)
}

impl Database {
    pub async fn playlists(&self) -> Result<Vec<(i64, String)>, String> {
        self.run(|db, _| {
            let mut stmt = db.prepare_cached("SELECT id, name FROM playlists ORDER BY id")?;
            Ok(stmt
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<Result<_, _>>()?)
        })
        .await
    }

    pub async fn create_playlist(&self, name: String) -> Result<i64, String> {
        self.run(move |db, _| create(db, &name)).await
    }

    pub async fn import_playlist(&self, name: String, tracks: Vec<Track>) -> Result<i64, String> {
        if tracks.is_empty() {
            return Err("Плейлист пуст".into());
        }
        self.run(move |db, storage| {
            let tx = db.transaction()?;
            let id = create(&tx, &name)?;
            store_playlist_tracks(&tx, storage, &tracks)?;
            append(&tx, id, tracks.iter().map(|t| t.id.as_str()))?;
            tx.commit()?;
            Ok(id)
        })
        .await
    }

    pub async fn delete_playlist(&self, id: i64) -> Result<(), String> {
        self.run(move |db, _| {
            if db
                .prepare_cached("SELECT 1 FROM smart_playlists WHERE source_id=?")?
                .exists([id])?
            {
                return Err("Сначала удалите смарт-плейлисты на основе этого плейлиста".into());
            }
            db.execute("DELETE FROM playlists WHERE id=?", [id])?;
            Ok(())
        })
        .await
    }

    pub async fn add_to_playlist(&self, playlist: i64, id: String) -> Result<(), String> {
        self.run(move |db, _| {
            let tx = db.transaction()?;
            append(&tx, playlist, [id.as_str()])?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn add_track(&self, playlist: i64, track: Track) -> Result<bool, String> {
        Ok(self.add_tracks(playlist, vec![track]).await? != 0)
    }

    pub async fn add_tracks(&self, playlist: i64, tracks: Vec<Track>) -> Result<usize, String> {
        if tracks.is_empty() {
            return Err("Нет треков для добавления".into());
        }
        self.run(move |db, storage| {
            let tx = db.transaction()?;
            store_playlist_tracks(&tx, storage, &tracks)?;
            let added = append(&tx, playlist, tracks.iter().map(|t| t.id.as_str()))?;
            tx.commit()?;
            Ok(added)
        })
        .await
    }

    pub async fn remove_from_playlist(&self, playlist: i64, id: String) -> Result<(), String> {
        self.run(move |db, _| {
            db.prepare_cached("DELETE FROM playlist_tracks WHERE playlist_id=?1 AND track_id=?2")?
                .execute(params![playlist, id])?;
            Ok(())
        })
        .await
    }

    pub async fn playlist(&self, playlist: i64) -> Result<Vec<Track>, String> {
        self.run(move |db, _| {
            select(
                db,
                "SELECT c.* FROM playlist_tracks p JOIN catalog c ON c.id=p.track_id
                 WHERE p.playlist_id=? ORDER BY p.position",
                [playlist],
            )
        })
        .await
    }
}
