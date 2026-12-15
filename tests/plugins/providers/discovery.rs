use super::{Database, Error, Probe, YouTubeMusicProvider};
use nightingale::plugins::providers::{CatalogKind, HitmoProvider};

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
