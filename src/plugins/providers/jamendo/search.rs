use super::{Call, INCOMPLETE, Provider, Track, Url, html};
use std::collections::HashSet;

fn field<'a>(row: &'a str, class: &str) -> Option<&'a str> {
    let text = row.split_once(class)?.1.split_once('>')?.1;
    Some(text.split_once('<')?.0)
}

fn row(p: &Provider, block: &str) -> Option<Track> {
    let (tag, body) = block.split_once('>')?;
    if html::attr(tag, "data-service")? != "jamendo" {
        return None;
    }
    let (link, _) = body.split_once("class=\"row-listen\"")?.1.split_once('>')?;
    let target = Url::parse(html::attr(link, "href")?).ok()?;
    let mut track = p.site.track(p.site.key(&target)?);
    track.title = html::label(field(body, "class=\"row-title\"")?)?;
    track.artist = html::label(field(body, "class=\"row-author\"")?)?;
    track.duration_ms = html::attr(tag, "data-duration")
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|s| *s <= 86400)
        .unwrap_or_default()
        * 1000;
    Some(track)
}

pub(super) fn rows(p: &Provider, body: &str) -> Result<Vec<Track>, String> {
    if !body.contains("class=\"searchbar\"") {
        return Err(INCOMPLETE.into());
    }
    let mut seen = HashSet::new();
    Ok(body
        .split("<li class=\"row\"")
        .skip(1)
        .filter_map(|s| row(p, s.split_once("</li>")?.0))
        .filter(|t| seen.insert(t.source_id.clone()))
        .take(200)
        .collect())
}

pub(super) fn list(
    p: &Provider,
    query: Option<String>,
    offset: usize,
    limit: usize,
) -> Call<'_, Vec<Track>> {
    Box::pin(async move {
        let query = query.ok_or(INCOMPLETE)?;
        p.results
            .window(&query, offset..offset + limit, async {
                let mut url = Url::parse("https://ccmusicsearch.com/").expect("static URL");
                url.query_pairs_mut().append_pair("q", &query);
                rows(p, &p.get(url).await?)
            })
            .await
    })
}
