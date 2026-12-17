use super::*;
use uikit::widgets::operation;

pub(super) fn loading_delay(ticket: u64) -> Task<Message> {
    Task::future(async move {
        tokio::time::sleep(Duration::from_millis(150)).await;
        Message::ShowLoading(ticket)
    })
}

impl Page {
    pub(in crate::app) fn service_id(&self) -> Option<&'static str> {
        match self {
            Self::Service(id) | Self::PublicPlaylist(id, _) | Self::Browse(id, _) => Some(id),
            Self::Search(query) => query.scope.provider,
            _ => None,
        }
    }

    pub(in crate::app) fn is_album(&self) -> bool {
        matches!(self, Self::Album(..))
            || matches!(self, Self::Browse(_, item) if item.kind == CatalogKind::Album)
    }

    pub(in crate::app) fn from_link(providers: &ProviderRegistry, raw: &str) -> Option<Self> {
        if let Some((id, item)) = providers.catalog_link(raw) {
            return Some(Self::Browse(id, item));
        }
        providers
            .playlist_link(raw)
            .map(|(id, list)| Self::PublicPlaylist(id, list))
    }

    fn needs_catalog(&self) -> bool {
        !matches!(self, Self::Queue | Self::Settings | Self::Downloads)
    }
}

impl Catalog {
    pub(in crate::app) fn target(&self) -> &Page {
        self.pending_page.as_ref().unwrap_or(&self.page)
    }

    pub(in crate::app) fn playlist_page(&self, id: i64, name: &str) -> Page {
        if self.smart.contains_key(&id) {
            Page::Smart(id, name.to_owned())
        } else {
            Page::Playlist(id, name.to_owned())
        }
    }

    pub(super) fn set_playlists(&mut self, playlists: Vec<(i64, String)>, recent: &mut Vec<i64>) {
        const LIMIT: usize = 5;
        self.playlists = playlists;
        if let Page::Playlist(id, _) | Page::Smart(id, _) = self.page
            && recent.first() != Some(&id)
        {
            recent.insert(0, id);
        }

        // Resolve IDs once per catalog load, keeping the library in database ID order.
        let shortcuts = &mut self.quick_access;
        shortcuts.clear();
        recent.retain(|id| {
            let Ok(index) = self.playlists.binary_search_by_key(id, |p| p.0) else {
                return false;
            };
            if shortcuts.len() == LIMIT || shortcuts.contains(&index) {
                return false;
            }
            shortcuts.push(index);
            true
        });
        for index in (0..self.playlists.len()).rev() {
            if shortcuts.len() == LIMIT {
                break;
            }
            if !shortcuts.contains(&index) {
                shortcuts.push(index);
            }
        }
    }
}

impl Model {
    pub(in crate::app) fn find_artist(&mut self, name: String) -> Task<Message> {
        if name.trim().is_empty()
            || name.len() > 4096
            || name.contains(char::is_control)
            || search::is_link(&name)
        {
            return self.error("Некорректное имя исполнителя".into());
        }
        self.equalizer_focus = None;
        self.catalog.query = name;
        self.catalog.search_kind = None;
        let search = self.find(Some(Page::Home));
        if self.fullscreen.open() {
            return Task::batch([search, self.toggle_fullscreen()]);
        }
        search
    }

    pub(in crate::app) fn set_search_kind(&mut self, kind: Option<CatalogKind>) -> Task<Message> {
        self.catalog.search_kind = kind;
        if let Page::Search(query) = self.catalog.target()
            && query.text == self.catalog.query.trim()
            && !search::is_link(&query.text)
        {
            return self.find(None);
        }
        operation::focus("global-search")
    }

    pub(in crate::app) fn find(&mut self, tab: Option<Page>) -> Task<Message> {
        self.catalog.lyrics_open = false;
        let text = self.catalog.query.trim();
        if search::is_link(text) {
            // Only an explicit submission should open a pasted link.
            let page = tab.unwrap_or_else(|| Page::Search(text.into()));
            self.catalog.invalidate_tabs();
            return self.select_page(page);
        }
        let target = tab.as_ref().unwrap_or_else(|| self.catalog.target());
        let provider = target.service_id();
        if text.is_empty() {
            self.catalog.invalidate_tabs();
            return self.select_page(provider.map_or(Page::Home, Page::Service));
        }
        if let Some(id) = provider {
            let searchable = self.providers.find(id).is_some_and(|service| {
                let caps = service.capabilities();
                caps.search || caps.artists || caps.albums || caps.external_link
            });
            if !searchable {
                return self.select_page(Page::Service(id));
            }
        }
        let query = SearchQuery {
            text: text.to_owned(),
            scope: Scope {
                kind: self.catalog.search_kind,
                provider,
            },
        };
        if tab.is_some()
            && let Some(task) = self.restore_tab(&query)
        {
            return task;
        }
        self.select_page(Page::Search(query))
    }

    pub(in crate::app) fn select_page(&mut self, page: Page) -> Task<Message> {
        self.catalog.lyrics_open = false;
        let page = if let Page::Search(query) = &page
            && let Some(link) = Page::from_link(&self.providers, &query.text)
        {
            link
        } else {
            page
        };
        if !page.needs_catalog() {
            return self.navigate(page);
        }
        self.catalog.prepare_tabs(&page);
        if let Page::Search(query) = &page
            && page != self.catalog.page
        {
            self.catalog.query.clone_from(&query.text);
            self.catalog.search_kind = query.scope.kind;
        }
        // Keep the displayed page and its row actions together until the next list is ready.
        self.dialog = None;
        self.catalog.pending_page = Some(page);
        self.load(false)
    }

    pub(in crate::app) fn show_loading(&mut self, ticket: u64) -> Task<Message> {
        if ticket != self.catalog.generation || self.catalog.pending_page.is_none() {
            return Task::none();
        }
        self.catalog.show_loading = true;
        self.commit_page()
    }

    pub(super) fn commit_page(&mut self) -> Task<Message> {
        match self.catalog.pending_page.take() {
            Some(page) if page != self.catalog.page => {
                self.show_page(page);
                self.scroll_catalog()
            }
            _ => Task::none(),
        }
    }

    pub(in crate::app) fn navigate(&mut self, page: Page) -> Task<Message> {
        self.catalog.lyrics_open = false;
        self.catalog.prepare_tabs(&page);
        self.dialog = None;
        self.catalog.pending_page = None;
        self.catalog.show_loading = page.needs_catalog();
        self.show_page(page);
        Task::batch([self.scroll_catalog(), self.load(false)])
    }

    pub(super) fn show_page(&mut self, page: Page) {
        let catalog = &mut self.catalog;
        catalog.save_tab();
        catalog.list_id = 0;
        if catalog.parents.last() == Some(&page) {
            catalog.parents.pop();
        } else if let Page::Browse(_, target) = &page
            && page != catalog.page
        {
            if matches!(catalog.page, Page::Search(_) | Page::Service(_))
                || target.kind == CatalogKind::Album
                    && matches!(&catalog.page, Page::Browse(_, i) if i.kind == CatalogKind::Artist)
            {
                catalog.parents.push(catalog.page.clone());
            } else {
                catalog.parents.clear();
            }
        } else if page != catalog.page {
            catalog.parents.clear();
        }
        catalog.items.clear();
        catalog.show_tracks = false;
        catalog.search = Search::default();
        self.catalog.first = if page == Page::Queue {
            self.player.queue.rank().saturating_sub(2)
        } else {
            0
        };
        self.catalog.page = page;
        self.catalog.filters = PlaylistFilters::default();
        self.catalog.more = false;
        self.catalog.remote_page = None;
        self.catalog.tracks.clear();
        if self.catalog.visible == 0 {
            self.catalog.visible = 24;
        }
    }

    pub(in crate::app) fn scroll_catalog(&self) -> Task<Message> {
        let row = if self.catalog.page == Page::Downloads {
            ui::DOWNLOAD_ROW
        } else {
            ui::TRACK_ROW
        };
        operation::scroll_to(
            "songs",
            operation::AbsoluteOffset {
                x: 0.0,
                y: self.catalog.first as f32 * row,
            },
        )
    }
}
