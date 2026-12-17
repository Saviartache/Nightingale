use super::{Database, Page, ProviderRegistry, Results, Scope, Track, search};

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
    let mut paginated = matches!(page, Page::AllTracks | Page::Search(_) | Page::History);
    let mut rule = page.filterable().then(super::Rule::default);
    let mut detail = None;
    let mut tracks = match page {
        Page::AllTracks => local_page(&db, &providers, None, offset).await?,
        Page::Search(query) if query.scope == Scope::default() => {
            local_page(&db, &providers, Some(query.text), offset).await?
        }
        Page::Search(query) if query.scope.kind.is_none() => {
            let id = query.scope.provider.ok_or("Не выбран сервис")?;
            let caps = providers.get(id)?.capabilities();
            if caps.external_link && !caps.search && !search::is_link(&query.text) {
                db.service_tracks(id, query.text, offset, PAGE_SIZE + 1)
                    .await?
            } else {
                Vec::new()
            }
        }
        Page::Downloaded => db.downloaded().await?,
        Page::History => db.history(offset, PAGE_SIZE + 1).await?,
        Page::Favorites => db.collection().await?,
        Page::Playlist(id, _) => providers.local()?.playlist(id.to_string()).await?,
        Page::Service(id) if !providers.get(id)?.capabilities().recommendations => {
            paginated = true;
            db.service_tracks(id, String::new(), offset, PAGE_SIZE + 1)
                .await?
        }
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
            search::validate_tracks(provider, &tracks)?;
            db.merge_saved(tracks).await?
        }
        Page::Artist(name) => db.artist(name).await?,
        Page::Album(name, artist) => db.album(name, artist).await?,
        Page::Browse(id, item) => {
            let provider = providers.get(id)?;
            if !provider.capabilities().supports(item.kind) {
                return Err("Раздел недоступен у провайдера".into());
            }
            let mut page = provider.browse(item).await?;
            search::validate_tracks(id, &page.tracks)?;
            let tracks = db.merge_saved(std::mem::take(&mut page.tracks)).await?;
            detail = Some(page);
            tracks
        }
        Page::Service(provider) => {
            let tracks = providers.get(provider)?.recommendations().await?;
            search::validate_tracks(provider, &tracks)?;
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
        detail,
        keys,
        playlists,
        smart,
        more,
        append: offset != 0,
        local_count: offset + PAGE_SIZE,
    })
}
