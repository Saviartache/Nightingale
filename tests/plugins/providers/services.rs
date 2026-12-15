use super::{Database, Error, Probe};
use nightingale::plugins::providers::builtins;

const CASES: &[(&str, &str, &str, &str)] = &[
    (
        "audius",
        "https://audius.co/masego/you-gon-learn-some-jazz-today-52158",
        "jazz",
        "https://audius.co/masego/album/loose-thoughts-5614",
    ),
    (
        "archive",
        "https://archive.org/download/DWK123/ProleteR_-_01_-_April_Showers.mp3",
        "ProleteR",
        "https://archive.org/details/DWK123",
    ),
    (
        "soundcloud",
        "https://soundcloud.com/faddydj/droope-x-faddy-x-edusx-que-no-pare-original-mix",
        "Forss",
        "https://soundcloud.com/forss/sets/soulhack",
    ),
    (
        "spotify",
        "https://open.spotify.com/track/1301WleyT98MSxVHPZCA6M",
        "",
        "",
    ),
];

pub(super) async fn check(mut probe: Probe) -> Result<(), Box<dyn Error>> {
    probe.registry = builtins(Database::open(&probe.storage)?, probe.client.clone())?;
    let selected = std::env::args().nth(2);
    let mut checked = 0;
    for &(id, link, query, collection) in CASES {
        if selected.as_ref().is_some_and(|s| s != id) {
            continue;
        }
        let provider = probe.registry.get(id)?;
        let stub = probe.registry.track_link(link)?;
        let track = provider.metadata(stub.id.clone()).await?;
        if track.id != stub.id || track.provider != id || track.title.is_empty() {
            return Err(format!("{id} returned inconsistent metadata").into());
        }
        println!("{id} metadata verified");
        if !query.is_empty() {
            let results = provider.search(query.into(), 0, 10).await?;
            let chart = provider.recommendations().await?;
            let (owner, key) = probe.registry.playlist_link(collection).ok_or("Bad link")?;
            let tracks = provider.playlist(key).await?;
            if owner != id || results.is_empty() || chart.is_empty() || tracks.is_empty() {
                return Err(format!("{id} returned an incomplete catalog").into());
            }
            println!(
                "{id} search {}, chart {}, collection {}",
                results.len(),
                chart.len(),
                tracks.len()
            );
        }
        if matches!(id, "audius" | "archive" | "soundcloud") {
            probe.play(track, false).await?;
        } else if provider.capabilities().playback || provider.capabilities().download {
            return Err(format!("{id} advertised unsupported audio").into());
        }
        checked += 1;
    }
    if checked == 0 {
        return Err("Unknown provider".into());
    }
    Ok(())
}
