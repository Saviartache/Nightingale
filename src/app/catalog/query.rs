use super::{Database, Page, ProviderRegistry, Results, Track};
use futures::{StreamExt, stream};

const PAGE_SIZE: usize = 200;

pub(in crate::app) async fn lookup(
    db: &Database,
    providers: &ProviderRegistry,
    track: Track,
) -> Result<Track, String> {
    let result = if let Some(saved) = db.get(track.id.clone()).await? {
        saved
    } else {
        let provider = providers.get(&track.provider)?;
        if !provider.capabilities().metadata {
            return Ok(track);
        }
        provider.metadata(track.id.clone()).await?
    };
    if result.provider != track.provider
        || result.id != track.id
        || result.source_id != track.source_id
    {
        return Err("Провайдер вернул данные другого трека".into());
    }
    Ok(result)
}

pub(super) async fn remote(
    db: Database,
    providers: ProviderRegistry,
    query: String,
) -> Result<Vec<Track>, String> {
    // Unknown links may contain credentials. Never submit them as full-text queries.
    if query.contains("//") || reqwest::Url::parse(query.trim()).is_ok() {
        return match providers.track_link(&query) {
            Ok(track) => lookup(&db, &providers, track).await.map(|t| vec![t]),
            Err(_) => Ok(Vec::new()),
        };
    }
    let calls = providers
        .remote()
        .filter(|p| p.capabilities().search)
        .map(|p| p.search(query.clone(), 0, 30))
        .collect::<Vec<_>>();
    let mut results = stream::iter(calls).buffered(4);
    let mut tracks = Vec::new();
    let mut error = None;
    while let Some(result) = results.next().await {
        match result {
            Ok(found) => tracks.extend(found),
            Err(e) => error = Some(e),
        }
    }
    if tracks.is_empty()
        && let Some(error) = error
    {
        return Err(error);
    }
    db.merge_saved(tracks).await
}

pub(super) async fn fetch(
    db: Database,
    providers: ProviderRegistry,
    page: Page,
    offset: usize,
) -> Result<Results, String> {
    let mut more = false;
    let tracks = match page {
        Page::Home => providers.local()?.recommendations().await?,
        Page::Library => {
            let mut tracks = providers.local()?.library(offset, PAGE_SIZE + 1).await?;
            more = tracks.len() > PAGE_SIZE;
            tracks.truncate(PAGE_SIZE);
            tracks
        }
        Page::Downloaded => db.downloaded().await?,
        Page::History => db.recent().await?,
        Page::Favorites => providers.local()?.favorites().await?,
        Page::Playlist(id, _) => providers.local()?.playlist(id.to_string()).await?,
        Page::PublicPlaylist(provider, id) => {
            let tracks = providers.get(provider)?.playlist(id).await?;
            db.merge_saved(tracks).await?
        }
        Page::Artist(name) => db.artist(name).await?,
        Page::Album(name) => db.album(name).await?,
        Page::Service(provider) => {
            let tracks = providers.get(provider)?.recommendations().await?;
            db.merge_saved(tracks).await?
        }
        Page::Search(query) => {
            let mut tracks = providers
                .local()?
                .search(query, offset, PAGE_SIZE + 1)
                .await?;
            more = tracks.len() > PAGE_SIZE;
            tracks.truncate(PAGE_SIZE);
            tracks
        }
        _ => Vec::new(),
    };
    Ok(Results {
        tracks,
        playlists: db.playlists().await?,
        more,
        append: offset != 0,
        local_count: offset + PAGE_SIZE,
    })
}
