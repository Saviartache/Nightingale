use super::{Database, playlists::create};
use rusqlite::params;
use std::collections::BTreeMap;

impl Database {
    pub(crate) async fn create_smart(
        &self,
        name: String,
        source: Option<i64>,
        rule: String,
    ) -> Result<i64, String> {
        self.run(move |db, _| {
            let tx = db.transaction()?;
            if let Some(id) = source
                && !tx
                    .prepare_cached(
                        "SELECT 1 FROM playlists WHERE id=?1
                         AND NOT EXISTS (SELECT 1 FROM smart_playlists WHERE playlist_id=?1)",
                    )?
                    .exists([id])?
            {
                return Err("Исходный плейлист недоступен".into());
            }
            let id = create(&tx, &name)?;
            tx.execute(
                "INSERT INTO smart_playlists(playlist_id, source_id, rule) VALUES (?, ?, ?)",
                params![id, source, rule],
            )?;
            tx.commit()?;
            Ok(id)
        })
        .await
    }

    pub(crate) async fn smart_rule(&self, id: i64) -> Result<(Option<i64>, String), String> {
        self.run(move |db, _| {
            Ok(db
                .prepare_cached("SELECT source_id, rule FROM smart_playlists WHERE playlist_id=?")?
                .query_row([id], |row| Ok((row.get(0)?, row.get(1)?)))?)
        })
        .await
    }

    pub(crate) async fn playlist_index(
        &self,
    ) -> Result<(Vec<(i64, String)>, BTreeMap<i64, Option<i64>>), String> {
        self.run(|db, _| {
            let mut query = db.prepare_cached(
                "SELECT p.id, p.name, s.playlist_id, s.source_id FROM playlists p
                 LEFT JOIN smart_playlists s ON s.playlist_id=p.id ORDER BY p.id",
            )?;
            let mut rows = query.query([])?;
            let mut entries = Vec::new();
            let mut smart = BTreeMap::new();
            while let Some(row) = rows.next()? {
                entries.push((row.get(0)?, row.get(1)?));
                if let Some(id) = row.get(2)? {
                    smart.insert(id, row.get(3)?);
                }
            }
            Ok((entries, smart))
        })
        .await
    }
}
