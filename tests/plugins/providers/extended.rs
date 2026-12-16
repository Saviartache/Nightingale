use super::{Database, Error, Probe};
use nightingale::plugins::providers::builtins;

const CASES: &[(&str, &str, &str)] = &[
    (
        "bandcamp",
        "memoriarecords.bandcamp.com/track/olekhar-api-call",
        "ambient",
    ),
    (
        "jamendo",
        "www.jamendo.com/track/1337174/beers-over-tears",
        "jazz",
    ),
    (
        "promodj",
        "promodj.com/dja.r.1.o.n/tracks/8010161/Evgenarion_Art_Rock_178",
        "rock",
    ),
    (
        "realmusic",
        "www.realrocks.ru/id207566/music/2123082/",
        "rock",
    ),
];

pub(super) async fn check(mut probe: Probe) -> Result<(), Box<dyn Error>> {
    probe.registry = builtins(Database::open(&probe.storage)?, probe.client.clone())?;
    let selected = std::env::args().nth(2);
    let mut failures = Vec::new();
    let mut count = 0;
    for &(id, link, query) in CASES {
        if selected.as_ref().is_some_and(|s| s != id) {
            continue;
        }
        count += 1;
        if let Err(error) = check_one(&probe, id, link, query).await {
            eprintln!("{id} {}", super::safe_message(error.to_string()));
            failures.push(id);
        }
    }
    if count == 0 || !failures.is_empty() {
        return Err(format!("Extended service checks failed {failures:?}").into());
    }
    Ok(())
}

async fn check_one(probe: &Probe, id: &str, link: &str, query: &str) -> Result<(), Box<dyn Error>> {
    let service = probe.registry.get(id)?;
    let stub = probe.registry.track_link(&format!("https://{link}"))?;
    let track = service.metadata(stub.id.clone()).await?;
    if track.id != stub.id || track.title == stub.title || track.title.is_empty() {
        return Err("Missing title or wrong record".into());
    }
    println!("{id} metadata verified");
    let mode = std::env::args().nth(3);
    if mode.as_deref() == Some("--recording") {
        return probe.play(track, true).await;
    }
    if service.capabilities().search {
        let results = service.search(query.into(), 0, 10).await?;
        if results.is_empty()
            || results
                .iter()
                .any(|t| t.provider != id || t.title.is_empty())
        {
            return Err("Missing search results".into());
        }
        println!("{id} search {}", results.len());
        probe.play(results[0].clone(), false).await?;
        if matches!(id, "promodj" | "realmusic") {
            let later = service.search(query.into(), 30, 10).await?;
            if later.is_empty() || later.iter().all(|t| results.iter().any(|r| r.id == t.id)) {
                return Err("Missing second page".into());
            }
            println!("{id} later page {}", later.len());
        }
    }
    if service.capabilities().recommendations {
        let results = service.recommendations().await?;
        if results.is_empty() {
            return Err("Missing chart".into());
        }
        println!("{id} chart {}", results.len());
        probe.play(results[0].clone(), false).await?;
    }
    if id == "bandcamp" {
        let album = "memoriarecords.bandcamp.com/album/digi-catalog-10";
        catalog(probe, id, album, query).await?;
    }
    if !service.capabilities().playback {
        return Err("Missing native playback".into());
    }
    let full = mode.as_deref() == Some("--full");
    probe.play(track.clone(), full).await?;
    if id == "promodj" {
        let mut bookmark = service.bookmark(&track);
        bookmark.artwork = None;
        bookmark.format.clear();
        bookmark.quality.clear();
        let saved = probe
            .download(super::Download::temporary(bookmark)?)
            .await?;
        if saved.format != track.format || saved.quality != track.quality {
            return Err("Did not download the highest quality".into());
        }
        probe.play(saved, false).await?;
    }
    Ok(())
}

async fn catalog(probe: &Probe, id: &str, link: &str, query: &str) -> Result<(), Box<dyn Error>> {
    let service = probe.registry.get(id)?;
    let (owner, item) = probe
        .registry
        .catalog_link(&format!("https://{link}"))
        .ok_or("Missing catalog link")?;
    let kind = item.kind;
    let results = service.search_catalog(kind, query.into(), 0, 10).await?;
    if owner != id
        || results.is_empty()
        || results.iter().any(|r| r.kind != kind || r.title.is_empty())
    {
        return Err("Missing catalog search".into());
    }
    let page = service.browse(item).await?;
    if page.title.is_empty()
        || (page.tracks.is_empty() && page.items.is_empty())
        || page.tracks.iter().any(|t| t.provider != id)
    {
        return Err("Missing catalog page".into());
    }
    println!(
        "{id} {kind:?} {} releases, {} tracks",
        page.items.len(),
        page.tracks.len()
    );
    Ok(())
}
