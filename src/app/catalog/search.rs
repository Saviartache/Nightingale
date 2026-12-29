use super::*;
use crate::plugins::providers::ProviderCapabilities;
use futures::{StreamExt, stream};

const SIZE: usize = 10;
const LIMIT: usize = 200;

#[derive(Clone)]
pub enum Matches {
    Tracks(Vec<Track>),
    Items(Vec<CatalogItem>),
}

#[derive(Default)]
pub(in crate::app) struct Search {
    pending: BTreeMap<&'static str, usize>,
    next: BTreeMap<&'static str, RemotePage>,
    first_error: Option<String>,
    received: bool,
}

impl Search {
    pub(in crate::app) fn retry_names(
        &self,
        providers: &ProviderRegistry,
        lang: crate::i18n::Language,
    ) -> String {
        self.next
            .iter()
            .filter(|(_, page)| matches!(page, RemotePage::Retry(_)))
            .filter_map(|(id, _)| providers.find(id).map(|p| lang.provider(p.name())))
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub(super) fn complete(&self) -> bool {
        self.pending.is_empty()
            && self
                .next
                .values()
                .all(|page| matches!(page, RemotePage::Next(_)))
    }
}

pub(super) fn is_link(text: &str) -> bool {
    text.contains("//") || reqwest::Url::parse(text.trim()).is_ok()
}

impl Scope {
    pub(in crate::app) fn supported_by(self, caps: ProviderCapabilities) -> bool {
        self.kind.map_or(caps.search, |kind| caps.supports(kind))
    }
}

impl SearchQuery {
    pub(super) fn services(&self, providers: &ProviderRegistry) -> Vec<&'static str> {
        // Never send an unrecognized link, including its query string, to a search service.
        if is_link(&self.text) {
            return providers
                .track_link(&self.text)
                .ok()
                .and_then(|track| providers.find(&track.provider))
                .map(|p| p.id())
                .into_iter()
                .collect();
        }
        providers
            .remote()
            .filter(|p| self.scope.provider.is_none_or(|id| id == p.id()))
            .filter(|p| self.scope.supported_by(p.capabilities()))
            .map(|p| p.id())
            .collect()
    }
}

pub(in crate::app) fn validate_tracks(id: &str, tracks: &[Track]) -> Result<(), String> {
    if tracks.iter().any(|t| {
        t.provider != id
            || t.source_id.is_empty()
            || t.id.is_empty()
            || t.local_path.is_some()
            || t.artwork
                .as_ref()
                .is_some_and(|url| !url.starts_with("https://"))
    }) {
        return Err("Провайдер вернул некорректный источник трека".into());
    }
    Ok(())
}

pub(super) async fn remote(
    db: Database,
    providers: ProviderRegistry,
    query: SearchQuery,
    id: &'static str,
    offset: usize,
) -> Result<Matches, String> {
    let provider = providers.get(id)?;
    if is_link(&query.text) {
        let track = providers.track_link(&query.text)?;
        return Ok(Matches::Tracks(vec![lookup(&db, &providers, track).await?]));
    }
    if let Some(kind) = query.scope.kind {
        let items = provider
            .search_catalog(kind, query.text, offset, SIZE)
            .await?;
        if items
            .iter()
            .any(|i| i.kind != kind || i.id.is_empty() || i.title.trim().is_empty())
        {
            return Err("Провайдер вернул некорректный раздел каталога".into());
        }
        return Ok(Matches::Items(items));
    }
    let tracks = provider.search(query.text, offset, SIZE).await?;
    validate_tracks(id, &tracks)?;
    Ok(Matches::Tracks(db.merge_saved(tracks).await?))
}

impl Model {
    pub(super) fn start_search(&mut self) -> Task<Message> {
        let Page::Search(query) = &self.catalog.page else {
            return Task::none();
        };
        let ids = query.services(&self.providers);
        for id in &ids {
            self.filters.prepare(id);
        }
        self.catalog.search = Search::default();
        self.search_remote(ids, 0)
    }

    pub(in crate::app) fn more_remote(&mut self, ticket: u64, page: RemotePage) -> Task<Message> {
        let catalog = &self.catalog;
        if catalog.request.is_some()
            || ticket != catalog.generation
            || Some(page) != catalog.remote_page
        {
            return Task::none();
        }
        let offset = match page {
            RemotePage::Next(offset) => offset,
            RemotePage::Retry(offset) => {
                self.notice = None;
                offset
            }
        };
        let ids = catalog
            .search
            .next
            .iter()
            .filter_map(|(&id, &pending)| (pending == page).then_some(id))
            .collect();
        self.search_remote(ids, offset)
    }

    fn search_remote(&mut self, ids: Vec<&'static str>, offset: usize) -> Task<Message> {
        let catalog = &mut self.catalog;
        let Page::Search(query) = &catalog.page else {
            return Task::none();
        };
        if ids.is_empty() {
            return Task::none();
        }
        let ticket = catalog.generation;
        let query = query.clone();
        let db = self.db.clone();
        let providers = self.providers.clone();
        catalog.search.received = false;
        catalog.search.first_error = None;
        catalog
            .search
            .pending
            .extend(ids.iter().map(|&id| (id, offset)));
        let responses = stream::iter(ids)
            .map(move |id| {
                let call = remote(db.clone(), providers.clone(), query.clone(), id, offset);
                async move { Message::Remote(ticket, offset, id, bounded(call, 20).await) }
            })
            .buffer_unordered(4);
        let (task, handle) = Task::run(responses, std::convert::identity).abortable();
        catalog.show_loading = true;
        catalog.request = Some(handle.abort_on_drop());
        task
    }

    pub(in crate::app) fn remote_loaded(
        &mut self,
        ticket: u64,
        offset: usize,
        id: &'static str,
        result: Result<Matches, String>,
    ) -> Task<Message> {
        if ticket != self.catalog.generation
            || !matches!(self.catalog.page, Page::Search(_))
            || self
                .catalog
                .page
                .service_id()
                .is_some_and(|scope| scope != id)
            || offset >= LIMIT
        {
            return Task::none();
        }
        let previous = self.catalog.tracks.len();
        let search = &mut self.catalog.search;
        if !search.pending.is_empty() && search.pending.get(id) != Some(&offset) {
            return Task::none();
        }
        search.pending.remove(id);
        search.next.remove(id);
        search.received |= result.is_ok();
        let count = match result {
            Ok(Matches::Tracks(found)) => {
                let count = found.len();
                self.merge_tracks(found);
                count
            }
            Ok(Matches::Items(found)) => {
                let count = found.len();
                let entries = &mut self.catalog.items;
                for item in found {
                    if !entries.iter().any(|(p, i)| *p == id && i.id == item.id) {
                        entries.push((id, item));
                    }
                }
                // Stable: undated releases go last and ties keep the services' relevance order.
                entries.sort_by_key(|(_, item)| std::cmp::Reverse(item.year));
                count
            }
            Err(error) => {
                search.next.insert(id, RemotePage::Retry(offset));
                search.first_error.get_or_insert(error);
                0
            }
        };
        let search = &mut self.catalog.search;
        if count >= SIZE && offset + SIZE < LIMIT {
            search.next.insert(id, RemotePage::Next(offset + SIZE));
        }
        if search.pending.is_empty() {
            self.catalog.request = None;
            self.catalog.show_loading = false;
            self.catalog.remote_page =
                search.next.values().copied().min_by_key(|page| match page {
                    RemotePage::Next(n) => (false, *n),
                    RemotePage::Retry(n) => (true, *n),
                });
            if !search.received
                && let Some(error) = search.first_error.take()
            {
                self.notify(Err(error));
            }
        }
        Task::batch([self.extend_catalog_queue(previous), self.load_art()])
    }
}
