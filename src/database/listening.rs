use super::{Database, DbResult};
use crate::artists;
use rusqlite::Row;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct ArtistHistory {
    pub name: String,
    pub provider: String,
    pub saved: usize,
    pub plays: usize,
    pub recent: i64,
    pub titles: HashSet<String>,
    last_row: Option<i64>,
}

#[derive(Default)]
pub(crate) struct ListeningProfile {
    pub ids: HashSet<String>,
    pub artists: HashMap<String, ArtistHistory>,
}

impl Database {
    pub(crate) async fn listening_profile(&self) -> Result<ListeningProfile, String> {
        self.run(|db, _| {
            // Count plays before joining any collection. A song can belong to many playlists.
            let mut query = db.prepare_cached(
                "WITH played AS (
                    SELECT track_id, count(*) AS plays, max(id) AS recent
                    FROM playback_history GROUP BY track_id
                 ), known AS (
                    SELECT track_id FROM played UNION SELECT track_id FROM playlist_tracks
                    UNION SELECT track_id FROM favorites UNION SELECT track_id FROM local_files
                 )
                 SELECT c.rid, c.id, c.provider, c.artist, c.title,
                        c.favorite OR (c.path IS NOT NULL AND c.provider!='local')
                            OR EXISTS (SELECT 1 FROM playlist_tracks WHERE track_id=c.id),
                        coalesce(p.plays, 0), coalesce(p.recent, 0)
                 FROM known k JOIN catalog c ON c.id=k.track_id
                 LEFT JOIN played p ON p.track_id=k.track_id",
            )?;
            let mut rows = query.query([])?;
            let mut profile = ListeningProfile::default();
            while let Some(row) = rows.next()? {
                profile.add(row)?;
            }
            Ok(profile)
        })
        .await
    }
}

impl ListeningProfile {
    fn add(&mut self, row: &Row<'_>) -> DbResult<()> {
        self.ids.insert(row.get(1)?);
        let provider = row.get_ref(2)?.as_str()?;
        let (credits, title) = artists::recording(
            provider,
            row.get_ref(3)?.as_str()?,
            row.get_ref(4)?.as_str()?,
        );
        if !artists::safe_query(credits) {
            return Ok(());
        }
        let rid = row.get(0)?;
        let saved = row.get::<_, bool>(5)?;
        let plays = usize::try_from(row.get::<_, i64>(6)?)?;
        let recent = row.get(7)?;
        for name in artists::names(credits) {
            let key = artists::key(name);
            if !artists::known(&key) || !name.chars().any(char::is_alphabetic) {
                continue;
            }
            let artist = self.artists.entry(key).or_default();
            if artist.last_row == Some(rid) {
                continue;
            }
            artist.last_row = Some(rid);
            if artist.name.is_empty() || recent > artist.recent {
                name.clone_into(&mut artist.name);
                provider.clone_into(&mut artist.provider);
                artist.recent = recent;
            }
            artist.saved += usize::from(saved);
            artist.plays += plays;
            artist.titles.insert(title.trim().to_lowercase());
        }
        Ok(())
    }
}
