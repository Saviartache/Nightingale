use crate::Services;
use nightingale::core::Track;
use nightingale::plugins::providers::MusicProvider;
use std::time::Duration;
use tokio::time::timeout;

const LOCAL_PAGE: usize = 100;
const REMOTE_PAGE: usize = 10;
const REMOTE_LIMIT: usize = 200;

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    Home,
    All,
    History,
    Favorites,
    Downloads,
    Playlist(i64),
    Search(String, Option<&'static str>),
    Link(String),
}

pub(super) struct Batch {
    pub tracks: Vec<Track>,
    pub next: Option<Page>,
}

pub(super) fn providers(s: &Services) -> impl Iterator<Item = &dyn MusicProvider> {
    s.providers.remote().filter(|p| {
        let caps = p.capabilities();
        caps.playback && !caps.file_links
    })
}

impl Page {
    pub fn browse(name: &str, id: i64) -> Result<Self, String> {
        match name {
            "home" => Ok(Self::Home),
            "all" => Ok(Self::All),
            "favorites" => Ok(Self::Favorites),
            "history" => Ok(Self::History),
            "downloads" => Ok(Self::Downloads),
            "playlist" if id > 0 => Ok(Self::Playlist(id)),
            _ => Err("Неизвестный раздел медиатеки".into()),
        }
    }

    pub fn search(s: &Services, input: &str, index: i64) -> Result<Self, String> {
        let text = input.trim();
        if text.contains("//") || reqwest::Url::parse(text).is_ok() {
            // A pasted link, even when invalid, must never reach unrelated search providers.
            return Ok(Self::Link(text.into()));
        }
        if text.len() > 1024 || text.chars().any(char::is_control) {
            return Err("Недопустимый поисковый запрос".into());
        }
        if index == 0 {
            return Ok(if text.is_empty() {
                Self::Home
            } else {
                Self::Search(text.into(), None)
            });
        }
        let key = usize::try_from(index).map_err(|_| "Неверный номер сервиса")?;
        let provider = providers(s).nth(key - 1).ok_or("Сервис недоступен")?;
        Ok(Self::Search(text.into(), Some(provider.id())))
    }

    pub fn identity(&self) -> (&'static str, i64) {
        match self {
            Self::Home => ("home", 0),
            Self::All => ("all", 0),
            Self::Favorites => ("favorites", 0),
            Self::Downloads => ("downloads", 0),
            Self::History => ("history", 0),
            Self::Playlist(id) => ("playlist", *id),
            Self::Search(..) | Self::Link(_) => ("search", 0),
        }
    }

    pub async fn load(self, s: Services, number: usize) -> Result<Batch, String> {
        let seconds = if matches!(self, Self::Link(_)) {
            120
        } else {
            20
        };
        let (mut tracks, limit) = timeout(Duration::from_secs(seconds), self.rows(&s, number))
            .await
            .map_err(|_| "Истекло время ожидания ответа")??;
        let next = match limit {
            Some(size) if tracks.len() >= size => {
                tracks.truncate(size);
                Some(self)
            }
            _ => None,
        };
        tracks.retain(|t| t.local_path.is_some() || s.providers.find(&t.provider).is_some());
        Ok(Batch { tracks, next })
    }

    async fn rows(&self, s: &Services, n: usize) -> Result<(Vec<Track>, Option<usize>), String> {
        let db = &s.db;
        let offset = n * LOCAL_PAGE;
        let tracks = match self {
            Self::Home if !s.search_artists => return Ok((Vec::new(), None)),
            Self::Home => return Ok((nightingale::home::discover(db, &s.providers).await?, None)),
            Self::All => db.search(String::new(), offset, LOCAL_PAGE + 1).await?,
            Self::History => db.history(offset, LOCAL_PAGE + 1).await?,
            Self::Favorites => return Ok((db.collection().await?, None)),
            Self::Downloads => return Ok((db.downloaded().await?, None)),
            Self::Playlist(id) => return Ok((db.playlist(*id).await?, None)),
            Self::Link(raw) => return Ok((resolve_link(s, raw).await?, None)),
            Self::Search(text, None) => db.search(text.clone(), offset, LOCAL_PAGE + 1).await?,
            Self::Search(text, Some(id)) => {
                let provider = s.providers.get(id)?;
                let caps = provider.capabilities();
                if (text.is_empty() && !caps.recommendations) || (!text.is_empty() && !caps.search)
                {
                    let rows = db
                        .service_tracks(id, text.clone(), offset, LOCAL_PAGE + 1)
                        .await?;
                    let more = (rows.len() > LOCAL_PAGE).then_some(LOCAL_PAGE);
                    return Ok((rows, more));
                }
                let (tracks, limit) = if text.is_empty() {
                    (provider.recommendations().await?, None)
                } else {
                    let offset = n * REMOTE_PAGE;
                    let call = provider.search(text.clone(), offset, REMOTE_PAGE);
                    let more = (offset + REMOTE_PAGE < REMOTE_LIMIT).then_some(REMOTE_PAGE);
                    (call.await?, more)
                };
                return Ok((merge(s, id, tracks).await?, limit));
            }
        };
        let more = (tracks.len() > LOCAL_PAGE).then_some(LOCAL_PAGE);
        Ok((tracks, more))
    }
}

fn valid_remote(provider: &str, t: &Track) -> bool {
    t.provider == provider
        && !t.id.is_empty()
        && !t.source_id.is_empty()
        && t.local_path.is_none()
        && t.artwork.as_ref().is_none_or(|p| p.starts_with("https://"))
}

async fn merge(s: &Services, provider: &str, tracks: Vec<Track>) -> Result<Vec<Track>, String> {
    if !tracks.iter().all(|t| valid_remote(provider, t)) {
        return Err("Сервис вернул недопустимый источник трека".into());
    }
    s.db.merge_saved(tracks).await
}

async fn resolve_link(s: &Services, raw: &str) -> Result<Vec<Track>, String> {
    let providers = &s.providers;
    if let Some((id, playlist)) = providers.playlist_link(raw) {
        return merge(s, id, providers.get(id)?.playlist(playlist).await?).await;
    }
    if let Some((id, item)) = providers.catalog_link(raw) {
        let page = providers.get(id)?.browse(item).await?;
        return merge(s, id, page.tracks).await;
    }
    let track = providers.track_link(raw)?;
    let provider = providers.get(&track.provider)?;
    let result = if let Some(saved) = s.db.get(track.id.clone()).await? {
        saved
    } else if provider.capabilities().metadata {
        let fresh = provider.metadata(track.id.clone()).await?;
        if !valid_remote(provider.id(), &fresh) {
            return Err("Сервис вернул недопустимый источник трека".into());
        }
        fresh
    } else {
        return Ok(vec![track]);
    };
    if result.provider != track.provider
        || result.id != track.id
        || result.source_id != track.source_id
    {
        return Err("Сервис вернул данные другого трека".into());
    }
    Ok(vec![result])
}
