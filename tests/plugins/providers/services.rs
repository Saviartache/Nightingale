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
        if id == "spotify" {
            let provider = probe
                .registry
                .registered_remote()
                .find(|p| p.id() == id)
                .ok_or("Spotify is not registered")?;
            let account = provider.account().ok_or("Spotify account missing")?;
            if account.signed_in() || probe.registry.find(id).is_some() {
                return Err("Spotify is visible before login".into());
            }
            if selected.is_none() || std::env::args().nth(3).as_deref() != Some("--login") {
                println!(
                    "Spotify hidden before login. Pass --services spotify --login for playback"
                );
                checked += 1;
                continue;
            }
            let client_id = std::env::var("NIGHTINGALE_SPOTIFY_CLIENT_ID").unwrap_or_default();
            account.sign_in(client_id).await?;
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
        if id == "spotify" && provider.search("Daft Punk".into(), 0, 10).await?.is_empty() {
            return Err("Spotify returned no search results".into());
        }
        probe.play(track, false).await?;
        if id == "soundcloud" {
            let link = "https://soundcloud.com/forss/flickermood";
            let track = provider
                .metadata(probe.registry.track_link(link)?.id)
                .await?;
            probe.play(track, false).await?;
            println!("SoundCloud playback without RSS verified");
            use nightingale::plugins::providers::CatalogKind;
            for kind in [CatalogKind::Artist, CatalogKind::Album] {
                let results = provider.search_catalog(kind, "Forss".into(), 0, 10).await?;
                let item = results.first().ok_or("Missing SoundCloud result")?;
                let page = provider.browse(item.clone()).await?;
                if page.tracks.is_empty() || page.title.is_empty() {
                    return Err("Missing SoundCloud catalog data".into());
                }
                println!("SoundCloud {kind:?} verified");
            }
        }
        if let Some(account) = provider.account() {
            account.sign_out();
            if probe.registry.find(id).is_some() {
                return Err("Service is visible after logout".into());
            }
        }
        checked += 1;
    }
    if checked == 0 {
        return Err("Unknown provider".into());
    }
    Ok(())
}
