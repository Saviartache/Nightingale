use super::{
    BROWSE, CatalogItem, CatalogKind, CatalogPage, Cursors, INVALID, album, identifier,
    release_year, request, text, valid,
};
use futures::{StreamExt, stream};
use reqwest::Client;
use serde_json::{Value, json};
use std::collections::HashSet;

const LIMIT: usize = 1000;
const LARGE: &str = "Слишком много релизов исполнителя в YouTube Music";

enum Releases {
    Inline(Vec<CatalogItem>),
    Grid { id: String, params: String },
}

pub(super) async fn read(client: &Client, data: Value) -> Result<CatalogPage, String> {
    let (mut artist, sections) = parse(&data)?;
    drop(data);
    let mut ids = HashSet::new();
    let mut requests = stream::iter(sections)
        .map(|section| section.load(client))
        .buffered(2);
    while let Some(section) = requests.next().await {
        for item in section? {
            if ids.insert(item.id.clone()) {
                if artist.items.len() == LIMIT {
                    return Err(LARGE.into());
                }
                artist.items.push(item);
            }
        }
    }
    Ok(artist)
}

fn parse(data: &Value) -> Result<(CatalogPage, Vec<Releases>), String> {
    let header = [
        "musicImmersiveHeaderRenderer",
        "musicVisualHeaderRenderer",
        "musicHeaderRenderer",
    ]
    .into_iter()
    .find_map(|name| data["header"].get(name))
    .ok_or("YouTube Music не вернул страницу исполнителя")?;
    let mut artist = CatalogPage {
        title: text(&header["title"]).ok_or(INVALID)?,
        subtitle: text(&header["monthlyListenerCount"]).unwrap_or_default(),
        ..Default::default()
    };
    let mut sections = Vec::new();
    for section in contents(data)? {
        if let Some(rows) = section["musicShelfRenderer"]["contents"].as_array() {
            artist.tracks.extend(
                rows.iter()
                    .filter_map(|row| album::track(row, &artist.title, ""))
                    .take(20usize.saturating_sub(artist.tracks.len())),
            );
        }
        if let Some(shelf) = section.get("musicCarouselShelfRenderer")
            && let Some(releases) = Releases::parse(shelf)?
        {
            if sections.len() >= 8 {
                return Err(LARGE.into());
            }
            sections.push(releases);
        }
    }
    Ok((artist, sections))
}

fn contents(data: &Value) -> Result<&[Value], String> {
    data["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"]["contents"]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| INVALID.into())
}

impl Releases {
    fn parse(shelf: &Value) -> Result<Option<Self>, String> {
        let header = &shelf["header"]["musicCarouselShelfBasicHeaderRenderer"];
        let endpoint = header["moreContentButton"]["buttonRenderer"]["navigationEndpoint"]
            .get("browseEndpoint")
            .unwrap_or(&header["title"]["runs"][0]["navigationEndpoint"]["browseEndpoint"]);
        if let Some(id) = endpoint["browseId"]
            .as_str()
            .filter(|s| s.starts_with("MPAD"))
        {
            let params = endpoint["params"]
                .as_str()
                .filter(|s| {
                    (1..=1024).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_graphic())
                })
                .ok_or(INVALID)?;
            if id.len() > 128 || !identifier(id) {
                return Err(INVALID.into());
            }
            return Ok(Some(Self::Grid {
                id: id.into(),
                params: params.into(),
            }));
        }
        let Some(rows) = shelf["contents"].as_array() else {
            return Ok(None);
        };
        let items: Vec<_> = rows.iter().filter_map(card).take(LIMIT + 1).collect();
        Ok((!items.is_empty()).then_some(Self::Inline(items)))
    }

    async fn load(self, client: &Client) -> Result<Vec<CatalogItem>, String> {
        let (id, params) = match self {
            Self::Inline(items) => return Ok(items),
            Self::Grid { id, params } => (id, params),
        };
        let body = json!({"browseId":id, "params":params});
        let mut data = request(client, BROWSE, body).await?;
        let mut grid = contents(&data)?
            .iter()
            .find_map(|s| s.get("gridRenderer"))
            .ok_or(INVALID)?;
        let mut items = Vec::new();
        let mut cursors = Cursors::default();
        loop {
            let rows = grid["items"].as_array().ok_or(INVALID)?;
            if rows.len() > LIMIT - items.len() {
                return Err(LARGE.into());
            }
            for row in rows {
                items.push(card(row).ok_or(INVALID)?);
            }
            let Some(token) = cursors.next(grid)? else {
                return Ok(items);
            };
            data = request(client, BROWSE, json!({"continuation":token})).await?;
            grid = &data["continuationContents"]["gridContinuation"];
        }
    }
}

fn card(row: &Value) -> Option<CatalogItem> {
    let item = &row["musicTwoRowItemRenderer"];
    let id = item["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str()?;
    if !valid(CatalogKind::Album, id) {
        return None;
    }
    let subtitle = text(&item["subtitle"]).unwrap_or_default();
    Some(CatalogItem {
        kind: CatalogKind::Album,
        id: id.into(),
        title: text(&item["title"])?,
        year: release_year(&subtitle),
        subtitle,
    })
}
