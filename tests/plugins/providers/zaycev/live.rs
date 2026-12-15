use super::{Error, Probe};
use nightingale::plugins::providers::{CatalogKind, MusicProvider, ZaycevProvider};

pub(super) async fn check(mut probe: Probe) -> Result<(), Box<dyn Error>> {
    probe
        .registry
        .register(ZaycevProvider::new(probe.client.clone()))?;
    let service = probe.registry.get("zaycev")?;
    catalog(service).await?;
    let track = service.metadata("zaycev:6717082".into()).await?;
    let url = service
        .downloads(track.clone())
        .await?
        .pop()
        .and_then(|item| item.download)
        .ok_or("Missing download URL")?;
    let response = probe
        .client
        .get(url)
        .header("range", "bytes=0-127")
        .send()
        .await
        .map_err(|_| "Download unavailable")?;
    if response.status() != reqwest::StatusCode::PARTIAL_CONTENT
        || response.content_length() != Some(128)
        || !response
            .headers()
            .get("content-type")
            .is_some_and(|v| v == "audio/mpeg")
        || response.bytes().await.map_err(|_| "Read error")?.len() != 128
    {
        return Err("Expected an MP3 download".into());
    }
    println!("Verified MP3 range download");
    probe.play(service.bookmark(&track), false).await
}

async fn catalog(service: &dyn MusicProvider) -> Result<(), Box<dyn Error>> {
    let recommendations = service.recommendations().await?;
    if recommendations.is_empty() {
        return Err("Missing Zaycev.net recommendations".into());
    }
    let mut ids = std::collections::HashSet::new();
    for offset in [0, 10, 20] {
        let tracks = service.search("Кино".into(), offset, 10).await?;
        if tracks.len() != 10 || tracks.into_iter().any(|t| !ids.insert(t.id)) {
            return Err("Missing or repeated search results".into());
        }
    }
    println!("Verified recommendations and {} search results", ids.len());
    let artists = service
        .search_catalog(CatalogKind::Artist, "VEL94EV".into(), 0, 10)
        .await?;
    let artist = artists
        .into_iter()
        .find(|i| i.id == "101569816")
        .ok_or("Artist missing")?;
    let page = service.browse(artist).await?;
    if page.tracks.is_empty() {
        return Err("No artist tracks".into());
    }
    let list = service
        .playlist("other/VyborRedakcii14122026".into())
        .await?;
    if list.is_empty() {
        return Err("Empty music collection".into());
    }
    println!(
        "Verified {} artist tracks and {} playlist tracks",
        page.tracks.len(),
        list.len()
    );
    Ok(())
}
