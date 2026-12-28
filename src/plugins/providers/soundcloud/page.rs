mod catalog;

use super::sound::{Sound, artwork};
use super::{INCOMPLETE, SEARCH_SIZE, UNAVAILABLE, feed::Media, links};
use crate::core::Track;
use reqwest::Url;
use serde::Deserialize;
use std::collections::HashMap;

const CHART: &str = "soundcloud:system-playlists:trending-by-genre:all-genres";
const SET_LIMIT: usize = 20;

#[derive(Deserialize)]
struct NextData {
    props: Props,
    #[serde(rename = "runtimeConfig")]
    runtime: Option<Runtime>,
}

#[derive(Deserialize)]
struct Runtime {
    #[serde(rename = "clientId")]
    client_id: Option<String>,
}

#[derive(Deserialize)]
struct Props {
    #[serde(rename = "pageProps")]
    page: Page,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Page {
    #[serde(skip)]
    client_id: Option<String>,
    user_urn: Option<String>,
    track_urn: Option<String>,
    playlist_urn: Option<String>,
    system_playlist_urn: Option<String>,
    initial_store_state: State,
}

#[derive(Deserialize)]
struct State {
    entities: Entities,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entities {
    tracks: Records<Sound>,
    users: Records<User>,
    #[serde(default)]
    playlists: Records<Playlist>,
    #[serde(default)]
    system_playlists: Records<Chart>,
    #[serde(default)]
    search_results_collections: Records<Results>,
    #[serde(default)]
    albums_collections: Records<Collection>,
    #[serde(default)]
    tracks_collections: Records<Collection>,
}

type Records<T> = HashMap<String, Record<T>>;

#[derive(Deserialize)]
struct Record<T> {
    data: Option<T>,
}

fn lookup<'a, T>(records: &'a Records<T>, id: &str) -> Result<&'a T, String> {
    records
        .get(id)
        .and_then(|item| item.data.as_ref())
        .ok_or_else(|| INCOMPLETE.into())
}

#[derive(Deserialize)]
struct Results {
    collection: Vec<Hit>,
}

#[derive(Deserialize)]
struct Collection {
    collection: Vec<String>,
}

#[derive(Deserialize)]
struct Hit {
    schema: String,
    id: String,
}

#[derive(Deserialize)]
struct Playlist {
    title: Option<String>,
    user: Option<String>,
    is_album: Option<bool>,
    release_date: Option<String>,
    artwork_url: Option<String>,
    kind: String,
    urn: String,
    permalink_url: String,
    public: bool,
    sharing: String,
    track_count: usize,
    tracks: Vec<String>,
}

#[derive(Deserialize)]
struct Chart {
    kind: String,
    urn: String,
    is_public: bool,
    collection: Vec<String>,
}

#[derive(Deserialize)]
struct User {
    urn: Option<String>,
    permalink_url: Option<String>,
    username: Option<String>,
}

impl Entities {
    fn listed(&self, urn: &str) -> Option<Track> {
        let sound = lookup(&self.tracks, urn).ok()?;
        if !sound.discoverable() {
            return None;
        }
        self.describe(urn, sound).ok()
    }

    fn track(&self, urn: &str) -> Result<Track, String> {
        self.describe(urn, lookup(&self.tracks, urn)?)
    }

    fn describe(&self, urn: &str, sound: &Sound) -> Result<Track, String> {
        let user = lookup(&self.users, sound.user.as_deref().ok_or(INCOMPLETE)?)?;
        sound.track(urn, user.username.as_deref().ok_or(INCOMPLETE)?)
    }
}

impl Page {
    pub(super) fn parse(html: &str) -> Result<Self, String> {
        let data = html
            .split_once(r#"<script id="__NEXT_DATA__""#)
            .and_then(|(_, script)| script.split_once('>'))
            .and_then(|(_, body)| body.split_once("</script>"))
            .ok_or(INCOMPLETE)?
            .0;
        let data = serde_json::from_str::<NextData>(data).map_err(|_| INCOMPLETE)?;
        let mut page = data.props.page;
        page.client_id = data.runtime.and_then(|runtime| runtime.client_id);
        Ok(page)
    }

    pub(super) fn metadata(&self, id: &str) -> Result<Track, String> {
        let entities = &self.initial_store_state.entities;
        let track = entities.track(self.track_urn.as_deref().ok_or(UNAVAILABLE)?)?;
        if track.source_id != id {
            return Err("SoundCloud вернул другой трек".into());
        }
        Ok(track)
    }

    pub(super) fn media(&self, id: &str) -> Result<Media, String> {
        let urn = self.track_urn.as_deref().ok_or(UNAVAILABLE)?;
        let track = lookup(&self.initial_store_state.entities.tracks, urn)?;
        track.media(urn, id, self.client_id.as_deref())
    }

    pub(super) fn search(
        &self,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Track>, String> {
        let entities = &self.initial_store_state.entities;
        let results = lookup(
            &entities.search_results_collections,
            &format!("sounds:{query}"),
        )?;
        let tracks = results
            .collection
            .iter()
            .filter(|item| item.schema == "track")
            .take(SEARCH_SIZE)
            .skip(offset)
            .take(limit)
            .filter_map(|item| entities.listed(&item.id))
            .collect();
        Ok(tracks)
    }

    pub(super) fn playlist(&self, id: &str) -> Result<Vec<Track>, String> {
        let entities = &self.initial_store_state.entities;
        let urn = self.playlist_urn.as_deref().ok_or(UNAVAILABLE)?;
        let set = lookup(&entities.playlists, urn)?;
        let url = Url::parse(&set.permalink_url).map_err(|_| INCOMPLETE)?;
        if set.kind != "playlist"
            || set.urn != urn
            || !set.public
            || set.sharing != "public"
            || links::path(&url) != Some(id)
        {
            return Err(UNAVAILABLE.into());
        }
        if set.track_count > SET_LIMIT {
            return Err("В Nightingale можно открыть сет SoundCloud до 20 треков".into());
        }
        if set.track_count == 0 || set.track_count != set.tracks.len() {
            return Err(INCOMPLETE.into());
        }
        let album_cover = set
            .artwork_url
            .as_deref()
            .filter(|_| set.is_album == Some(true))
            .and_then(artwork);
        set.tracks
            .iter()
            .map(|id| {
                let mut track = entities.track(id)?;
                if track.artwork.is_none() {
                    track.artwork.clone_from(&album_cover);
                }
                Ok(track)
            })
            .collect()
    }

    pub(super) fn trending(&self) -> Result<Vec<Track>, String> {
        let entities = &self.initial_store_state.entities;
        let chart = lookup(&entities.system_playlists, CHART)?;
        if self.system_playlist_urn.as_deref() != Some(CHART)
            || chart.urn != CHART
            || chart.kind != "system-playlist"
            || !chart.is_public
        {
            return Err(INCOMPLETE.into());
        }
        let tracks = chart
            .collection
            .iter()
            .take(SET_LIMIT)
            .filter_map(|id| entities.listed(id))
            .collect();
        Ok(tracks)
    }
}
