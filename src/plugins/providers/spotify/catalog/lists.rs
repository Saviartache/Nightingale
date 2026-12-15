use super::{
    Api, CatalogItem, CatalogKind, CatalogPage, INVALID, Track, Value, data, items, links,
};
use futures::{StreamExt, stream};

const MAX_ITEMS: usize = 500;

pub(in super::super) async fn playlist(api: &Api, id: &str) -> Result<Vec<Track>, String> {
    if !links::valid_id(id) {
        return Err("Неверный идентификатор плейлиста Spotify".into());
    }
    let path = format!("/v1/playlists/{id}/items");
    let tracks = collect(api, &path, 100, None, playlist_track).await?;
    if tracks.is_empty() {
        return Err("Нет доступных треков в плейлисте Spotify".into());
    }
    Ok(tracks)
}

pub(super) fn playlist_track(row: &Value) -> Result<Option<Track>, String> {
    let item = row
        .get("item")
        .or_else(|| row.get("track"))
        .ok_or(INVALID)?;
    if row["is_local"] == true
        || item.is_null()
        || item["type"] == "episode"
        || !data::available(item)
        || !data::available(&item["album"])
    {
        return Ok(None);
    }
    data::track(item).map(Some).ok_or_else(|| INVALID.into())
}

pub(in super::super) async fn browse(api: &Api, item: CatalogItem) -> Result<CatalogPage, String> {
    if !links::valid_id(&item.id) {
        return Err("Неверный идентификатор каталога Spotify".into());
    }
    match item.kind {
        CatalogKind::Artist => artist(api, &item.id).await,
        CatalogKind::Album => album(api, &item.id).await,
    }
}

async fn artist(api: &Api, id: &str) -> Result<CatalogPage, String> {
    let artist_path = format!("/v1/artists/{id}");
    let albums_path = format!("{artist_path}/albums");
    let releases = collect(api, &albums_path, 10, None, |row| {
        data::album(row).map(Some).ok_or_else(|| INVALID.into())
    });
    let (info, items) = tokio::try_join!(api.get(&artist_path, &[]), releases)?;
    let artist = data::artist(&info).filter(|a| a.id == id).ok_or(INVALID)?;
    Ok(CatalogPage {
        title: artist.title,
        subtitle: artist.subtitle,
        items,
        ..Default::default()
    })
}

async fn album(api: &Api, id: &str) -> Result<CatalogPage, String> {
    let path = format!("/v1/albums/{id}");
    let mut info = api.get(&path, &[]).await?;
    let album = data::album(&info).filter(|a| a.id == id).ok_or(INVALID)?;
    let page = info["tracks"].take();
    if info["total_tracks"] != total(&page)? || info["total_tracks"] == 0 {
        return Err(INVALID.into());
    }
    let path = format!("{path}/tracks");
    let tracks = collect(api, &path, 50, Some(page), |row| {
        data::album_track(row, &info)
            .map(Some)
            .ok_or_else(|| "Не все треки альбома доступны в Spotify".into())
    })
    .await?;
    Ok(CatalogPage {
        title: album.title,
        subtitle: album.subtitle,
        tracks,
        ..Default::default()
    })
}

pub(super) fn total(page: &Value) -> Result<usize, String> {
    let count = page["total"].as_u64().ok_or(INVALID)?;
    if count > MAX_ITEMS as u64 {
        return Err("В этом списке Spotify больше 500 записей".into());
    }
    Ok(count as usize)
}

pub(super) fn rows(
    page: &Value,
    start: usize,
    size: usize,
    expected: usize,
) -> Result<&[Value], String> {
    let rows = items(page, start, size)?;
    if total(page)? != expected || rows.len() != expected.saturating_sub(start).min(size) {
        return Err(INVALID.into());
    }
    Ok(rows)
}

async fn fetch(api: &Api, path: &str, offset: usize, size: usize) -> Result<Value, String> {
    api.get(
        path,
        &[
            ("offset", &offset.to_string()),
            ("limit", &size.to_string()),
        ],
    )
    .await
}

async fn collect<T>(
    api: &Api,
    path: &str,
    size: usize,
    embedded: Option<Value>,
    parse: impl Fn(&Value) -> Result<Option<T>, String>,
) -> Result<Vec<T>, String> {
    let (first, limit) = if let Some(page) = embedded {
        let limit = page["limit"]
            .as_u64()
            .filter(|n| (1..=MAX_ITEMS as u64).contains(n))
            .ok_or(INVALID)?;
        (page, limit as usize)
    } else {
        (fetch(api, path, 0, size).await?, size)
    };
    let count = total(&first)?;
    let mut list = Vec::with_capacity(count);
    let mut append = |rows: &[Value]| -> Result<(), String> {
        for row in rows {
            if let Some(value) = parse(row)? {
                list.push(value);
            }
        }
        Ok(())
    };
    append(rows(&first, 0, limit, count)?)?;
    drop(first);
    // Keep service order and build all URLs locally, ignoring response-supplied links.
    let mut pages = stream::iter((limit..count).step_by(size))
        .map(|offset| async move { (offset, fetch(api, path, offset, size).await) })
        .buffered(2);
    while let Some((start, page)) = pages.next().await {
        append(rows(&page?, start, size, count)?)?;
    }
    Ok(list)
}
