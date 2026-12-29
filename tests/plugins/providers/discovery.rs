use super::{Database, Download, Error, Probe, YouTubeMusicProvider};
use nightingale::plugins::providers::{CatalogKind, HitmoProvider};

pub(super) async fn home(mut probe: Probe) -> Result<(), Box<dyn Error>> {
    probe
        .registry
        .register(HitmoProvider::new(probe.client.clone()))?;
    probe
        .registry
        .register(YouTubeMusicProvider::new(probe.client.clone()))?;
    let db = Database::open(&probe.storage)?;
    let service = probe.registry.get("hitmo")?;
    let seed = service
        .search("Джизус".into(), 0, 10)
        .await?
        .into_iter()
        .find(|t| t.artist.to_lowercase() == "джизус")
        .ok_or("Missing artist in search")?;
    db.record_playback(seed.clone()).await?;
    if !nightingale::home::discover(&db, &probe.registry)
        .await?
        .is_empty()
    {
        return Err("A single play should not select an artist".into());
    }
    db.favorite(seed.id.clone(), true).await?;
    let picks = nightingale::home::discover(&db, &probe.registry).await?;
    if picks.is_empty()
        || picks.iter().any(|t| {
            t.id == seed.id
                || t.title.to_lowercase() == seed.title.to_lowercase()
                || !t.artist.to_lowercase().contains("джизус")
                || !probe.registry.can_stream(t)
        })
    {
        return Err("Missing or unrelated Home recommendations".into());
    }
    println!("Verified {} unheard songs by a saved artist", picks.len());
    Ok(())
}

/// The track list and the albums overlap only partially, so both have to be complete.
pub(super) async fn artist(mut probe: Probe) -> Result<(), Box<dyn Error>> {
    probe
        .registry
        .register(HitmoProvider::new(probe.client.clone()))?;
    let service = probe.registry.get("hitmo")?;
    let (_, artist) = probe
        .registry
        .catalog_link("https://music.hitmo.net/artists/4443713")
        .ok_or("Unknown artist link")?;
    let page = service.browse(artist.clone()).await?;
    let found = service.artist_tracks(artist.id).await?;
    let ids: std::collections::HashSet<_> = found.tracks.iter().map(|t| &t.id).collect();
    if found.skipped > 0 || ids.len() != found.tracks.len() || ids.len() <= page.tracks.len() {
        return Err("Incomplete artist collection".into());
    }
    println!(
        "Collected {} tracks, the artist page lists {}",
        ids.len(),
        page.tracks.len()
    );
    let mut bookmark = service.bookmark(&found.tracks[0]);
    bookmark.format.clear();
    bookmark.quality.clear();
    bookmark.artwork = None;
    let saved = probe.download(Download::temporary(bookmark)?).await?;
    println!("Downloaded {} · {}", saved.title, saved.format);
    Ok(())
}

pub(super) async fn check(mut probe: Probe) -> Result<(), Box<dyn Error>> {
    probe
        .registry
        .register(HitmoProvider::new(probe.client.clone()))?;
    probe
        .registry
        .register(YouTubeMusicProvider::new(probe.client.clone()))?;
    let db = Database::open(&probe.storage)?;
    for (provider, link) in [
        ("hitmo", "https://music.hitmo.net/artists/4443713/albums"),
        (
            "youtube",
            "https://music.youtube.com/channel/UCeBKIifh6MrfEEG2aS2okjA",
        ),
    ] {
        let service = probe.registry.get(provider)?;
        let (owner, artist) = probe
            .registry
            .catalog_link(link)
            .ok_or("Unknown artist link")?;
        let results = service
            .search_catalog(CatalogKind::Artist, "Джизус".into(), 0, 10)
            .await?;
        if provider != owner || !results.iter().any(|entry| entry.id == artist.id) {
            return Err(format!("{provider} artist search and link disagree").into());
        }
        let page = service.browse(artist).await?;
        let album = page
            .items
            .iter()
            .find(|album| album.title == "Проводник")
            .or_else(|| page.items.first())
            .ok_or("Empty discography")?;
        let record = service.browse(album.clone()).await?;
        if record.tracks.is_empty()
            || record.tracks.iter().any(|track| {
                track.provider != owner || track.album != record.title || track.title.is_empty()
            })
        {
            return Err(format!("Invalid {provider} album metadata").into());
        }
        let tracks: Vec<_> = record.tracks.iter().map(|t| service.bookmark(t)).collect();
        let id = db
            .import_playlist(format!("{provider} · {}", record.title), tracks.clone())
            .await?;
        let saved = db.playlist(id).await?;
        if !saved.iter().map(|t| &t.id).eq(tracks.iter().map(|t| &t.id)) {
            return Err("The playlist does not preserve track order".into());
        }
        println!(
            "{provider} · {} · {} releases · {} · {} tracks",
            page.title,
            page.items.len(),
            record.title,
            saved.len()
        );
        if provider == "hitmo" {
            probe.play(saved[0].clone(), false).await?;
        }
    }
    Ok(())
}
