use super::{Database, query};
use crate::core::Track;
use std::collections::HashSet;
use std::sync::Arc;

const PER_SOURCE: usize = 12;

impl Database {
    pub(crate) async fn suggestions(
        &self,
        artists: Vec<String>,
        queued: Arc<HashSet<String>>,
        available: impl Fn(&Track) -> bool + Send + 'static,
    ) -> Result<Vec<Track>, String> {
        self.run(move |db, _| {
            let mut catalog = db.prepare_cached("SELECT * FROM catalog WHERE id=?")?;
            let mut matches = db.prepare_cached(
                "SELECT t.id FROM track_search CROSS JOIN tracks t ON t.rid=track_search.rowid
                 WHERE track_search MATCH ? AND (
                    EXISTS (SELECT 1 FROM favorites WHERE track_id=t.id) OR
                    EXISTS (SELECT 1 FROM playlist_tracks WHERE track_id=t.id) OR
                    EXISTS (SELECT 1 FROM local_files WHERE track_id=t.id)
                 ) ORDER BY track_search.rowid DESC",
            )?;
            let mut tracks = Vec::new();
            // Read only IDs until we find a song outside the live (possibly unsaved) queue.
            let mut collect = |mut rows: rusqlite::Rows<'_>| -> super::DbResult<()> {
                let limit = tracks.len() + PER_SOURCE;
                while let Some(row) = rows.next()? {
                    let id = row.get_ref(0)?.as_str()?;
                    if queued.contains(id) || tracks.iter().any(|t: &Track| t.id == id) {
                        continue;
                    }
                    let track = catalog.query_row([id], query::track)?;
                    if available(&track) {
                        tracks.push(track);
                        if tracks.len() == limit {
                            break;
                        }
                    }
                }
                Ok(())
            };
            for artist in artists {
                let name = artist.replace('"', "\"\"");
                let phrase = format!("artist:\"{name}\" OR title:^\"{name}\"");
                collect(matches.query([phrase])?)?;
            }
            for sql in [
                "SELECT track_id FROM favorites ORDER BY rowid DESC",
                "SELECT track_id FROM playlist_tracks ORDER BY rowid DESC",
            ] {
                collect(db.prepare_cached(sql)?.query([])?)?;
            }
            Ok(tracks)
        })
        .await
    }
}
