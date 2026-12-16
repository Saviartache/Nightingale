use super::{
    Call, Catalog, CatalogItem, CatalogKind, CatalogPage, Details, INCOMPLETE, Playlists, Provider,
    Site, Track, Url, html, links,
};
use serde_json::Value;

pub(super) const SITE: Site = Site {
    artwork: &[
        "p1.music.126.net",
        "p2.music.126.net",
        "p3.music.126.net",
        "p4.music.126.net",
    ],
    icon: '\u{f0c2}',
    list: Some(list),
    search: true,
    load,
    chart: true,
    catalog: Some(&Catalog {
        artists: true,
        albums: false,
        parse: |url| Some((CatalogKind::Artist, key(url, "artist")?)),
        search: artists,
        browse: profile,
    }),
    playlists: Some(&Playlists {
        parse: |url| key(url, "playlist"),
        load: |p, id, _| Box::pin(async move { playlist(p, &id).await }),
    }),
    ..Site::new(
        "netease_cloud_music",
        "NetEase Cloud Music",
        "music.163.com",
        parse,
        [217, 51, 57],
    )
};

fn parse(url: &Url) -> Option<String> {
    key(url, "song")
}

fn key(url: &Url, kind: &str) -> Option<String> {
    let id = if url.path() == "/" {
        let (name, query) = url.fragment()?.strip_prefix('/')?.split_once('?')?;
        (name == kind).then_some(())?;
        let mut target = url.clone();
        target.set_query(Some(query));
        links::param(&target, "id")?
    } else {
        (links::path(url) == kind).then_some(())?;
        links::param(url, "id")?
    };
    links::number(&id).then(|| format!("{kind}?id={id}"))
}

fn song(p: &Provider, data: &Value) -> Option<Track> {
    let id = data["id"].as_u64().filter(|n| *n > 0)?;
    let mut track = p.site.track(format!("song?id={id}"));
    track.title = html::label(data["name"].as_str()?)?;
    track.artist = data["artists"]
        .as_array()?
        .iter()
        .filter_map(|a| html::label(a["name"].as_str()?))
        .take(10)
        .collect::<Vec<_>>()
        .join(", ");
    track.album = data["album"]["name"]
        .as_str()
        .and_then(html::label)
        .unwrap_or_default();
    track.artwork = data["album"]["picUrl"].as_str().and_then(|v| p.artwork(v));
    track.duration_ms = data["duration"].as_u64().filter(|n| *n <= 86_400_000)?;
    Some(track)
}

fn list(p: &Provider, query: Option<String>, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
    Box::pin(async move {
        let Some(query) = query else {
            let mut tracks = playlist(p, "playlist?id=3778678").await?;
            tracks.truncate(limit);
            return Ok(tracks);
        };
        let data = search(p, &query, "1", offset, limit).await?;
        if data["result"]["songCount"] == 0 {
            return Ok(Vec::new());
        }
        let rows = data["result"]["songs"].as_array().ok_or(INCOMPLETE)?;
        Ok(rows.iter().filter_map(|v| song(p, v)).take(limit).collect())
    })
}

async fn search(
    p: &Provider,
    query: &str,
    kind: &str,
    offset: usize,
    limit: usize,
) -> Result<Value, String> {
    let mut url = Url::parse("https://music.163.com/api/search/get").expect("static URL");
    url.query_pairs_mut()
        .append_pair("s", query)
        .append_pair("type", kind)
        .append_pair("limit", &limit.to_string())
        .append_pair("offset", &offset.to_string());
    serde_json::from_str(&p.get(url).await?).map_err(|_| INCOMPLETE.into())
}

async fn api(p: &Provider, path: &str) -> Result<Value, String> {
    let url = Url::parse(&format!("https://music.163.com/api/{path}")).map_err(|_| INCOMPLETE)?;
    let data: Value = serde_json::from_str(&p.get(url).await?).map_err(|_| INCOMPLETE)?;
    if data["code"] != 200 {
        return Err("Каталог NetEase временно недоступен".into());
    }
    Ok(data)
}

fn load(p: &Provider, track: Track, _: Url) -> Call<'_, Details> {
    Box::pin(async move {
        let id = track.source_id.strip_prefix("song?id=").ok_or(INCOMPLETE)?;
        let data = api(p, &format!("song/detail/?id={id}&ids=%5B{id}%5D")).await?;
        let track = song(p, &data["songs"][0])
            .filter(|t| t.id == track.id)
            .ok_or(INCOMPLETE)?;
        Ok(Details { track, audio: None })
    })
}

fn artist(row: &Value) -> Option<CatalogItem> {
    let id = row["id"].as_u64().filter(|n| *n > 0)?;
    Some(CatalogItem {
        kind: CatalogKind::Artist,
        id: format!("artist?id={id}"),
        title: html::label(row["name"].as_str()?)?,
        subtitle: String::new(),
    })
}

fn artists(
    p: &Provider,
    _: CatalogKind,
    query: String,
    offset: usize,
    limit: usize,
) -> Call<'_, Vec<CatalogItem>> {
    Box::pin(async move {
        let data = search(p, &query, "100", offset, limit).await?;
        if data["result"]["artistCount"] == 0 {
            return Ok(Vec::new());
        }
        let rows = data["result"]["artists"].as_array().ok_or(INCOMPLETE)?;
        Ok(rows.iter().filter_map(artist).take(limit).collect())
    })
}

fn profile(p: &Provider, item: CatalogItem, _: Url) -> Call<'_, CatalogPage> {
    Box::pin(async move {
        let id = item.id.strip_prefix("artist?id=").ok_or(INCOMPLETE)?;
        let data = api(p, &format!("artist/{id}")).await?;
        let artist = artist(&data["artist"])
            .filter(|a| a.id == item.id)
            .ok_or(INCOMPLETE)?;
        let tracks = data["hotSongs"].as_array().ok_or(INCOMPLETE)?;
        Ok(CatalogPage {
            title: artist.title,
            subtitle: "Популярные треки".into(),
            tracks: tracks
                .iter()
                .filter_map(|row| song(p, row))
                .take(100)
                .collect(),
            items: Vec::new(),
        })
    })
}

async fn playlist(p: &Provider, key: &str) -> Result<Vec<Track>, String> {
    let id = key.strip_prefix("playlist?id=").ok_or(INCOMPLETE)?;
    let data = api(p, &format!("playlist/detail?id={id}")).await?;
    let list = &data["result"];
    let rows = list["tracks"].as_array().ok_or(INCOMPLETE)?;
    if list["id"].as_u64() != id.parse().ok()
        || list["trackCount"].as_u64() != Some(rows.len() as u64)
        || rows.len() > 1000
    {
        return Err(INCOMPLETE.into());
    }
    rows.iter()
        .map(|row| song(p, row).ok_or_else(|| INCOMPLETE.into()))
        .collect()
}
