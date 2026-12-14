use super::*;
use crate::providers::youtube;
use iced::futures::{StreamExt, stream};
use iced::widget::operation;
use std::collections::HashSet;

const PAGE_SIZE: usize = 200;

pub(super) fn looks_like_url(query: &str) -> bool {
    query.contains("//") || reqwest::Url::parse(query.trim()).is_ok()
}

#[derive(Clone)]
pub struct Results {
    tracks: Vec<Track>,
    playlists: Vec<(i64, String)>,
    more: bool,
    append: bool,
    local_count: usize,
}

impl Model {
    pub(super) fn navigate(&mut self, page: Page) -> Task<Message> {
        self.catalog.page = page;
        self.catalog.first = 0;
        self.catalog.more = false;
        self.catalog.visible = 24;
        self.catalog.tracks.clear();
        self.dialog = None;
        Task::batch([
            self.load(false),
            operation::snap_to("songs", operation::RelativeOffset::START),
        ])
    }

    pub(super) fn rows(&self) -> &[Track] {
        if self.catalog.page == Page::Queue {
            &self.player.queue.tracks
        } else {
            &self.catalog.tracks
        }
    }

    pub(super) fn range(&self) -> std::ops::Range<usize> {
        self.range_for(self.rows().len())
    }

    pub(super) fn range_for(&self, len: usize) -> std::ops::Range<usize> {
        let start = self
            .catalog
            .first
            .min(len.saturating_sub(self.catalog.visible));
        start.saturating_sub(4)..(start + self.catalog.visible + 4).min(len)
    }

    pub(super) fn load(&mut self, append: bool) -> Task<Message> {
        let catalog = &mut self.catalog;
        if let Some(task) = catalog.request.take() {
            task.abort();
        }
        catalog.generation += 1;
        let ticket = catalog.generation;
        let offset = if append { catalog.local_count } else { 0 };
        let future = fetch(
            self.db.clone(),
            self.providers.clone(),
            catalog.page.clone(),
            offset,
        );
        let (task, handle) = Task::perform(future, move |r| Message::Loaded(ticket, r)).abortable();
        catalog.request = Some(handle);
        task
    }

    pub(super) fn loaded(&mut self, ticket: u64, result: Result<Results, String>) -> Task<Message> {
        if ticket != self.catalog.generation {
            return Task::none();
        }
        self.catalog.request = None;
        match result {
            Ok(mut data) => {
                if data.append {
                    self.catalog.tracks.append(&mut data.tracks);
                } else {
                    self.catalog.tracks = data.tracks;
                }
                self.catalog.playlists = data.playlists;
                self.catalog.local_count = data.local_count;
                self.catalog.more = data.more;
                if !data.append
                    && let Page::Search(query) = &self.catalog.page
                {
                    let providers = self.providers.clone();
                    let query = query.clone();
                    let (task, handle) =
                        Task::perform(remote(self.db.clone(), providers, query), move |result| {
                            Message::Remote(ticket, result)
                        })
                        .abortable();
                    self.catalog.request = Some(handle);
                    return Task::batch([task, self.load_art()]);
                }
            }
            Err(error) => self.notify(Err(error)),
        }
        self.load_art()
    }

    pub(super) fn remote_loaded(
        &mut self,
        ticket: u64,
        result: Result<Vec<Track>, String>,
    ) -> Task<Message> {
        if ticket != self.catalog.generation {
            return Task::none();
        }
        self.catalog.request = None;
        match result {
            Ok(found) => {
                let mut seen: HashSet<_> =
                    self.catalog.tracks.iter().map(|t| t.id.clone()).collect();
                self.catalog
                    .tracks
                    .extend(found.into_iter().filter(|t| seen.insert(t.id.clone())));
            }
            Err(error) => self.notify(Err(error)),
        }
        self.load_art()
    }
}

async fn remote(
    db: Database,
    providers: ProviderRegistry,
    query: String,
) -> Result<Vec<Track>, String> {
    if let Some(track) = youtube::from_link(&query) {
        if let Some(local) = db.get(track.id.clone()).await? {
            return Ok(vec![local]);
        }
        return providers
            .get("youtube")?
            .metadata(track.id)
            .await
            .map(|t| vec![t]);
    }
    if looks_like_url(&query) {
        return Ok(Vec::new());
    }
    let calls = providers
        .iter()
        .filter(|p| p.id() != "local" && p.capabilities().search)
        .map(|p| p.search(query.clone(), 0, 30))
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

async fn fetch(
    db: Database,
    providers: ProviderRegistry,
    page: Page,
    offset: usize,
) -> Result<Results, String> {
    let local = providers.get("local")?;
    let mut more = false;
    let tracks = match page {
        Page::Home => local.recommendations().await?,
        Page::Library => {
            let mut tracks = local.library(offset, PAGE_SIZE + 1).await?;
            more = tracks.len() > PAGE_SIZE;
            tracks.truncate(PAGE_SIZE);
            tracks
        }
        Page::Downloaded => db.downloaded().await?,
        Page::History => db.recent().await?,
        Page::Favorites => local.favorites().await?,
        Page::Playlist(id, _) => local.playlist(id.to_string()).await?,
        Page::PublicPlaylist(id) => {
            let tracks = providers.get("youtube")?.playlist(id).await?;
            db.merge_saved(tracks).await?
        }
        Page::Artist(name) => db.artist(name).await?,
        Page::Album(name) => db.album(name).await?,
        Page::YouTube => {
            let tracks = providers.get("youtube")?.recommendations().await?;
            db.merge_saved(tracks).await?
        }
        Page::Search(query) => {
            let mut tracks = local.search(query, offset, PAGE_SIZE + 1).await?;
            more = tracks.len() > PAGE_SIZE;
            tracks.truncate(PAGE_SIZE);
            tracks
        }
        _ => Vec::new(),
    };
    Ok(Results {
        tracks,
        playlists: db.playlists().await?,
        more,
        append: offset != 0,
        local_count: offset + PAGE_SIZE,
    })
}
