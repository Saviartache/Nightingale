mod account;
mod api;
#[cfg(feature = "desktop")]
mod captions;
mod catalog;
#[cfg(feature = "desktop")]
pub(crate) mod embed;
mod page;
mod playlist;
mod stream;
#[cfg(feature = "desktop")]
pub(crate) mod video;

use super::{AudioSource, Call, MusicProvider, ProviderCapabilities, registry::parse_url};
use crate::core::Track;
use reqwest::{Client, Url};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::timeout;

const HOSTS: &[&str] = &["music.youtube.com", "www.youtube.com"];
const TIMEOUT: &str = "YouTube не отвечает. Проверьте сеть и обновите список";

fn valid_id(id: &str) -> bool {
    id.len() == 11 && identifier(id)
}

fn track_id(track: &Track) -> Result<&str, String> {
    if track.provider != "youtube"
        || !valid_id(&track.source_id)
        || track.id.strip_prefix("youtube:") != Some(&track.source_id)
    {
        return Err("Неверный источник YouTube Music".into());
    }
    Ok(&track.source_id)
}

fn identifier(id: &str) -> bool {
    id.bytes()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn bookmark(id: &str) -> Track {
    Track {
        id: format!("youtube:{id}"),
        provider: "youtube".into(),
        source_id: id.into(),
        title: format!("YouTube · {id}"),
        ..Track::default()
    }
}

fn from_url(url: &Url) -> Option<Track> {
    let id = match url.domain()? {
        "youtu.be" => url.path().strip_prefix('/')?.to_owned(),
        "www.youtube.com" | "music.youtube.com" | "youtube.com" if url.path() == "/watch" => {
            let mut ids = url.query_pairs().filter(|(k, _)| k == "v");
            let id = ids.next()?.1.into_owned();
            if ids.next().is_some() {
                return None;
            }
            id
        }
        _ => return None,
    };
    valid_id(&id).then(|| bookmark(&id))
}

pub struct YouTubeMusicProvider {
    client: Client,
    account: account::Account,
    search: Mutex<Option<api::Search>>,
}

impl YouTubeMusicProvider {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            account: account::Account::default(),
            search: Mutex::default(),
        }
    }

    fn signed_in(&self) -> Result<Arc<account::Session>, String> {
        self.account
            .session()
            .ok_or_else(|| "Войдите в Google для доступа к YouTube".into())
    }

    async fn find(&self, query: &str, offset: usize, limit: usize) -> Result<Vec<Track>, String> {
        let query = query.trim();
        if query.is_empty() || limit == 0 || offset >= 200 {
            return Ok(Vec::new());
        }
        if let Some(track) = parse_url(query).as_ref().and_then(from_url) {
            return Ok(if offset == 0 { vec![track] } else { Vec::new() });
        }
        if query.len() > 1024 || query.chars().any(char::is_control) || query.contains("//") {
            return Err("Недопустимый поисковый запрос".into());
        }
        let Some(session) = self.account.session() else {
            let tracks = catalog::search(&self.client, query, offset.saturating_add(limit)).await?;
            return Ok(tracks.into_iter().skip(offset).collect());
        };
        let mut search = self.search.lock().await;
        if offset == 0 || search.as_ref().is_none_or(|s| !s.matches(&session, query)) {
            *search = Some(api::Search::new(&session, query));
        }
        let page = search.as_mut().expect("search initialized");
        let result = page.read(&session, offset, limit).await;
        if result.is_err() {
            *search = None;
        }
        result
    }
}

impl MusicProvider for YouTubeMusicProvider {
    fn id(&self) -> &'static str {
        "youtube"
    }

    fn name(&self) -> &'static str {
        "YouTube Music"
    }

    fn icon(&self) -> Option<char> {
        Some('\u{f05c3}')
    }

    fn badge(&self) -> Option<&'static str> {
        Some("YouTube")
    }

    fn track_link(&self, url: &Url) -> Result<Option<Track>, String> {
        Ok(from_url(url))
    }

    fn playlist_link(&self, url: &Url) -> Option<String> {
        playlist::from_url(url)
    }

    fn allows_artwork(&self, url: &Url) -> bool {
        url.domain() == Some("i.ytimg.com") && url.as_str().len() <= 4096
    }

    fn cover_url(&self, source_id: &str, large: bool) -> Option<String> {
        let variant = if large { "maxresdefault" } else { "hqdefault" };
        valid_id(source_id).then(|| format!("https://i.ytimg.com/vi/{source_id}/{variant}.jpg"))
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            account: true,
            login_configured: self.account.configured(),
            external_link: true,
            favorites: self.account.session().is_some(),
            search: true,
            recommendations: true,
            metadata: true,
            playlists: true,
            playback: true,
            download: true,
            filtering: true,
            temporary_urls: true,
            ..Default::default()
        }
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            timeout(Duration::from_secs(30), self.find(&query, offset, limit))
                .await
                .map_err(|_| TIMEOUT)?
        })
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            if let Some(session) = self.account.session() {
                api::charts(&session).await
            } else {
                catalog::recommendations(&self.client).await
            }
        })
    }

    fn account(&self) -> Call<'_, (bool, Option<String>)> {
        Box::pin(self.account.restore())
    }

    fn open_client_console(&self) -> Call<'_, ()> {
        let url =
            Url::parse("https://console.developers.google.com/auth/clients").expect("static URL");
        Box::pin(account::open(url))
    }

    fn login(
        &self,
        client_id: String,
        client_secret: String,
        cancel: tokio::sync::oneshot::Receiver<()>,
    ) -> Call<'_, ()> {
        Box::pin(async move {
            self.account
                .login(&client_id, &client_secret, cancel)
                .await?;
            *self.search.lock().await = None;
            Ok(())
        })
    }

    fn logout(&self) -> Call<'_, ()> {
        Box::pin(async move {
            self.account.logout().await?;
            *self.search.lock().await = None;
            Ok(())
        })
    }

    fn playlists(&self) -> Call<'_, Vec<(String, String)>> {
        Box::pin(async move {
            let session = self.signed_in()?;
            timeout(Duration::from_secs(90), api::playlists(&session))
                .await
                .map_err(|_| TIMEOUT)?
        })
    }

    fn favorites(&self) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            let session = self.signed_in()?;
            timeout(Duration::from_secs(60), api::favorites(&session))
                .await
                .map_err(|_| TIMEOUT)?
        })
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            if !playlist::valid_playlist(&id) {
                return Err("Неверный идентификатор плейлиста".into());
            }
            if let Some(session) = self.account.session() {
                timeout(Duration::from_secs(120), api::playlist(&session, &id))
                    .await
                    .map_err(|_| TIMEOUT)?
            } else {
                playlist::read(&self.client, id).await
            }
        })
    }

    fn open_original(&self, track: Track) -> Call<'_, ()> {
        Box::pin(async move {
            let mut url = Url::parse("https://music.youtube.com/watch").expect("static URL");
            url.query_pairs_mut().append_pair("v", track_id(&track)?);
            account::open(url).await
        })
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move {
            let id = id.strip_prefix("youtube:").unwrap_or(&id);
            if let Some(session) = self.account.session() {
                return api::metadata(&session, id).await;
            }
            stream::read(&self.client, id).await.map(|page| page.track)
        })
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move { stream::read(&self.client, track_id(&track)?).await?.audio })
    }

    fn bookmark(&self, track: &Track) -> Track {
        let mut saved = track.clone();
        if saved
            .artwork
            .as_ref()
            .is_some_and(|p| p.starts_with("https://"))
        {
            saved.artwork = None;
        }
        saved
    }
}
