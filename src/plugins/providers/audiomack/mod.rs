use super::{Call, INCOMPLETE, Playlists, Provider, Site, Track, Url, html, links};

pub(super) const SITE: Site = Site {
    aliases: &["www.audiomack.com"],
    artwork: &["i.audiomack.com"],
    icon: '\u{f0386}',
    playlists: Some(&Playlists {
        parse: album_link,
        load: album,
    }),
    ..Site::new(
        "audiomack",
        "Audiomack",
        "audiomack.com",
        parse,
        [255, 158, 0],
    )
};

fn parse(url: &Url) -> Option<String> {
    let path = links::path(url);
    let (artist, title) = path.split_once("/song/")?;
    (links::slug(artist) && links::slug(title)).then(|| path.to_owned())
}

fn album_link(url: &Url) -> Option<String> {
    let path = links::path(url);
    let (artist, title) = path.split_once("/album/")?;
    (links::slug(artist) && links::slug(title)).then(|| path.to_owned())
}

fn album(p: &Provider, _: String, url: Url) -> Call<'_, Vec<Track>> {
    Box::pin(async move {
        let body = p.get(url.clone()).await?;
        let data = html::schema(&body, "MusicAlbum").ok_or(INCOMPLETE)?;
        let rows = data["track"].as_array().ok_or(INCOMPLETE)?;
        if data["url"] != url.as_str()
            || rows.len() > 1000
            || data["numTracks"].as_u64() != Some(rows.len() as u64)
        {
            return Err(INCOMPLETE.into());
        }
        let title = html::label(data["name"].as_str().ok_or(INCOMPLETE)?).ok_or(INCOMPLETE)?;
        let artwork = data["image"].as_str().and_then(|s| p.artwork(s));
        let mut tracks = Vec::with_capacity(rows.len());
        for row in rows {
            let link =
                Url::parse(row["url"].as_str().ok_or(INCOMPLETE)?).map_err(|_| INCOMPLETE)?;
            let mut track = p.site.track(p.site.key(&link).ok_or(INCOMPLETE)?);
            html::recording(row, &mut track).ok_or(INCOMPLETE)?;
            track.album.clone_from(&title);
            track.artwork.clone_from(&artwork);
            tracks.push(track);
        }
        Ok(tracks)
    })
}
