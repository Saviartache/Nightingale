use super::Database;
use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};

impl Database {
    pub(crate) async fn artwork_previews(
        &self,
        keys: Vec<String>,
    ) -> Result<Vec<(String, Option<Vec<u8>>)>, String> {
        self.run(move |db, _| {
            let mut query = db.prepare_cached(
                "SELECT rgba FROM artwork_previews WHERE digest=? AND length(rgba)=256",
            )?;
            let mut previews = Vec::with_capacity(keys.len());
            for key in keys {
                let digest = Sha256::digest(&key);
                let rgba = query
                    .query_row([digest.as_slice()], |row| row.get(0))
                    .optional()?;
                previews.push((key, rgba));
            }
            Ok(previews)
        })
        .await
    }

    pub(crate) async fn store_artwork_preview(
        &self,
        key: String,
        rgba: Vec<u8>,
    ) -> Result<(), String> {
        self.run(move |db, _| {
            db.prepare_cached(
                "INSERT INTO artwork_previews(digest, rgba) VALUES (?, ?)
                 ON CONFLICT(digest) DO UPDATE SET rgba=excluded.rgba
                 WHERE rgba != excluded.rgba",
            )?
            .execute(params![Sha256::digest(key).as_slice(), rgba])?;
            Ok(())
        })
        .await
    }

    pub(crate) async fn clear_artwork_previews(&self) -> Result<(), String> {
        self.run(|db, _| {
            db.execute("DELETE FROM artwork_previews", [])?;
            Ok(())
        })
        .await
    }
}
