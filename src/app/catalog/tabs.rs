use super::*;
use std::mem;

#[derive(Default)]
pub(in crate::app) struct Tabs {
    text: String,
    kind: Option<CatalogKind>,
    pages: BTreeMap<Option<&'static str>, Tab>,
    invalid_list: u64,
}

struct Tab {
    list_id: u64,
    first: usize,
    tracks: Vec<Track>,
    items: Vec<(&'static str, CatalogItem)>,
    search: Search,
    remote_page: Option<RemotePage>,
    local_count: usize,
    more: bool,
}

impl Tabs {
    fn matches(&self, query: &SearchQuery) -> bool {
        !self.text.is_empty() && self.text == query.text && self.kind == query.scope.kind
    }
}

impl Catalog {
    pub(in crate::app) fn invalidate_tabs(&mut self) {
        self.tabs.pages.clear();
        self.tabs.invalid_list = self.list_id;
    }

    fn loading_current(&self) -> bool {
        self.request.is_some() && self.pending_page.is_none()
    }

    pub(super) fn prepare_tabs(&mut self, page: &Page) {
        // The visible list stays in place during the loading delay. Never save a
        // cancelled lookup or the old results of an explicit refresh.
        if self.loading_current() || page == &self.page {
            self.tabs.invalid_list = self.list_id;
        }
        let Page::Search(query) = page else {
            return;
        };
        if query.text.is_empty() || search::is_link(&query.text) {
            self.invalidate_tabs();
            return;
        }
        if !self.tabs.matches(query) {
            self.tabs.pages.clear();
            self.tabs.text.clone_from(&query.text);
            self.tabs.kind = query.scope.kind;
        }
        self.tabs.pages.remove(&query.scope.provider);
    }

    fn complete_tab(&self) -> bool {
        self.list_id != 0 && self.list_id != self.tabs.invalid_list && self.search.complete()
    }

    pub(super) fn save_tab(&mut self) {
        let Page::Search(query) = &self.page else {
            return;
        };
        if !self.tabs.matches(query) || !self.complete_tab() {
            return;
        }
        self.tabs.pages.insert(
            query.scope.provider,
            Tab {
                list_id: self.list_id,
                first: self.first,
                tracks: mem::take(&mut self.tracks),
                items: mem::take(&mut self.items),
                search: mem::take(&mut self.search),
                remote_page: self.remote_page,
                local_count: self.local_count,
                more: self.more,
            },
        );
    }
}

impl Model {
    pub(super) fn restore_tab(&mut self, query: &SearchQuery) -> Option<Task<Message>> {
        let catalog = &mut self.catalog;
        if !catalog.tabs.matches(query) {
            return None;
        }
        if matches!(&catalog.page, Page::Search(current) if current == query) {
            if !catalog.complete_tab() || catalog.loading_current() {
                return None;
            }
            if catalog.pending_page.is_none() {
                return Some(Task::none());
            }
        } else {
            let tab = catalog.tabs.pages.remove(&query.scope.provider)?;
            let page = Page::Search(query.clone());
            catalog.prepare_tabs(&page);
            self.show_page(page);
            let catalog = &mut self.catalog;
            catalog.query.clone_from(&query.text);
            catalog.list_id = tab.list_id;
            catalog.first = tab.first;
            catalog.tracks = tab.tracks;
            catalog.items = tab.items;
            catalog.search = tab.search;
            catalog.remote_page = tab.remote_page;
            catalog.local_count = tab.local_count;
            catalog.more = tab.more;
        }
        self.dialog = None;
        let catalog = &mut self.catalog;
        catalog.request = None;
        catalog.pending_page = None;
        catalog.show_loading = false;
        catalog.generation = catalog.generation.wrapping_add(1);
        Some(Task::batch([self.scroll_catalog(), self.load_art()]))
    }
}
