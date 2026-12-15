use super::{Database, Page, ProviderRegistry, Results, Track};
use futures::{StreamExt, stream};

const PAGE_SIZE: usize = 200;
pub(super) const REMOTE_SIZE: usize = 10;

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
    offset: usize,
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
        .map(|p| p.search(query.clone(), offset, REMOTE_SIZE))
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

async fn local_page(
    db: &Database,
    providers: &ProviderRegistry,
    query: Option<String>,
    offset: usize,
) -> Result<Vec<Track>, String> {
    let local = providers.local()?;
    let disabled: Vec<_> = providers
        .registered_remote()
        .map(|p| p.id())
        .filter(|id| providers.is_disabled(id))
        .collect();
    let limit = PAGE_SIZE + 1;
    if !disabled.is_empty() {
        return db
            .search_excluding(query.unwrap_or_default(), offset, limit, disabled)
            .await;
    }
    match query {
        Some(query) => local.search(query, offset, limit).await,
        None => local.library(offset, limit).await,
    }
}

pub(super) async fn fetch(
    db: Database,
    providers: ProviderRegistry,
    page: Page,
    offset: usize,
) -> Result<Results, String> {
    let paginated = matches!(page, Page::Home | Page::Search(_) | Page::History);
    let mut rule = page.filterable().then(super::Rule::default);
    let mut tracks = match page {
        Page::Home => local_page(&db, &providers, None, offset).await?,
        Page::Search(query) => local_page(&db, &providers, Some(query), offset).await?,
        Page::Downloaded => db.downloaded().await?,
        Page::History => db.history(offset, PAGE_SIZE + 1).await?,
        Page::Favorites => db.collection().await?,
        Page::Playlist(id, _) => providers.local()?.playlist(id.to_string()).await?,
        Page::Smart(id, _) => {
            let (source, json) = db.smart_rule(id).await?;
            rule = Some(
                serde_json::from_str(&json)
                    .map_err(|_| "Не удалось прочитать условия смарт-плейлиста".to_owned())?,
            );
            match source {
                Some(playlist) => db.playlist(playlist).await?,
                None => db.collection().await?,
            }
        }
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
        _ => Vec::new(),
    };
    let more = paginated && tracks.len() > PAGE_SIZE;
    if paginated {
        tracks.truncate(PAGE_SIZE);
    } else {
        tracks.retain(|t| t.local_path.is_some() || !providers.is_disabled(&t.provider));
    }
    let (playlists, smart) = db.playlist_index().await?;
    let (tracks, keys) = if let Some(rule) = rule {
        tokio::task::spawn_blocking(move || rule.apply(tracks))
            .await
            .map_err(|_| "Не удалось обработать плейлист".to_owned())?
    } else {
        (tracks, Vec::new())
    };
    Ok(Results {
        tracks,
        keys,
        playlists,
        smart,
        more,
        append: offset != 0,
        local_count: offset + PAGE_SIZE,
    })
}
