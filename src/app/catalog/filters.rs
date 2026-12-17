use super::rule::Key;
use super::{Dialog, Message, Model, Page, Rule, Sort, Task, Track};
use crate::app::artists;
use std::collections::BTreeMap;
use uikit::widgets::operation;

#[derive(Clone)]
pub enum Filter {
    Query(String),
    OpenArtists,
    FindArtist(String),
    ScrollArtists(usize, usize),
    Artist(Option<String>),
    Sort(Sort),
    Reverse,
    Favorites,
    Reset,
}

#[derive(Default)]
pub(in crate::app) struct Picker {
    pub query: String,
    pub first: usize,
    pub visible: usize,
    pub names: Vec<(String, String)>,
    pub matches: Vec<usize>,
}

impl Picker {
    fn invalidate(&mut self, tracks: &[Track], open: bool) {
        let query = std::mem::take(&mut self.query);
        *self = Self::default();
        if open {
            self.open(tracks);
            self.search(query);
        }
    }

    fn open(&mut self, tracks: &[Track]) {
        if self.names.is_empty() {
            let mut names = BTreeMap::new();
            for name in tracks.iter().flat_map(artists::performers) {
                names
                    .entry(artists::key(name))
                    .or_insert_with(|| name.to_owned());
            }
            self.names = names.into_iter().collect();
        }
        self.visible = 8;
        self.search(String::new());
    }

    fn search(&mut self, query: String) {
        self.query = query;
        self.first = 0;
        let needle = self.query.trim().to_lowercase();
        self.matches.clear();
        self.matches
            .extend((0..self.names.len()).filter(|&i| self.names[i].0.contains(&needle)));
    }
}

#[derive(Default)]
pub(in crate::app) struct PlaylistFilters {
    pub rule: Rule,
    pub picker: Picker,
    pub downloadable: Option<bool>,
    keys: Vec<Key>,
    order: Vec<usize>,
    visible: Vec<usize>,
}

impl Page {
    pub(in crate::app) fn filterable(&self) -> bool {
        matches!(
            self,
            Self::Playlist(..) | Self::Smart(..) | Self::Favorites | Self::PublicPlaylist(..)
        )
    }
}

impl PlaylistFilters {
    pub(in crate::app) fn slots(&self) -> Option<&[usize]> {
        (!self.order.is_empty()).then_some(&self.visible)
    }

    pub(super) fn load(&mut self, keys: Vec<Key>, tracks: &[Track], picking: bool) {
        self.keys = keys;
        self.picker.invalidate(tracks, picking);
        self.refresh(tracks, true);
    }

    fn refresh(&mut self, tracks: &[Track], reorder: bool) {
        if self.rule == Rule::default() {
            self.order.clear();
            self.visible.clear();
            return;
        }
        if reorder || self.order.len() != tracks.len() {
            self.order.clear();
            self.order.extend(0..tracks.len());
            self.rule.sort_slots(&mut self.order, &self.keys, tracks);
        }
        self.visible.clear();
        self.visible.extend(
            self.order
                .iter()
                .copied()
                .filter(self.rule.matches(&self.keys, tracks)),
        );
    }
}

impl Model {
    pub(in crate::app) fn filter_playlist(&mut self, action: Filter) -> Task<Message> {
        if !self.catalog.page.filterable() {
            return Task::none();
        }
        let tracks = &self.catalog.tracks;
        let state = &mut self.catalog.filters;
        let reorder = matches!(action, Filter::Sort(_) | Filter::Reverse);
        let mut narrower = false;
        match action {
            Filter::Query(text) | Filter::FindArtist(text) if text.len() > 4096 => {
                return self.error("Слишком длинный поисковый запрос".into());
            }
            Filter::Query(text) => {
                narrower = !state.order.is_empty()
                    && !text.is_empty()
                    && text
                        .to_lowercase()
                        .starts_with(&state.rule.query.to_lowercase());
                state.rule.query = text;
            }
            Filter::OpenArtists => {
                state.picker.open(tracks);
                return self.show_dialog(Some(Dialog::Artists));
            }
            Filter::FindArtist(query) => {
                state.picker.search(query);
                return operation::scroll_to(
                    "artist-rows",
                    operation::AbsoluteOffset { x: 0.0, y: 0.0 },
                );
            }
            Filter::ScrollArtists(first, visible) => {
                state.picker.first = first;
                state.picker.visible = visible.clamp(1, 96);
                return Task::none();
            }
            Filter::Artist(artist) => {
                self.dialog = None;
                state.rule.artist = artist;
            }
            Filter::Sort(sort) => state.rule.sort = sort,
            Filter::Reverse => state.rule.descending = !state.rule.descending,
            Filter::Favorites => state.rule.favorites = !state.rule.favorites,
            Filter::Reset => {
                state.rule = Rule::default();
                state.picker.query.clear();
                if matches!(self.dialog, Some(Dialog::Artists)) {
                    self.dialog = None;
                }
            }
        }
        if state.keys.len() != tracks.len() {
            state.keys = tracks.iter().map(Key::new).collect();
        }
        if narrower {
            state
                .visible
                .retain(state.rule.matches(&state.keys, tracks));
        } else {
            state.refresh(tracks, reorder);
        }
        if !narrower || state.downloadable != Some(false) {
            self.check_downloads();
        }
        self.catalog.first = 0;
        Task::batch([
            self.scroll_catalog(),
            self.refilter_queue(),
            self.load_art(),
        ])
    }

    pub(super) fn check_downloads(&mut self) {
        let downloadable = self.ordered_rows().any(|t| self.can_download(t));
        self.catalog.filters.downloadable = Some(downloadable);
    }

    pub(in crate::app) fn update_catalog_track(&mut self, changed: &Track) {
        let tracks = &mut self.catalog.tracks;
        let state = &mut self.catalog.filters;
        let mut artist = false;
        let mut reorder = false;
        let mut refresh = false;
        for (slot, track) in tracks.iter_mut().enumerate() {
            if track.id != changed.id {
                continue;
            }
            if let Some(key) = state.keys.get_mut(slot) {
                artist |= track.artist != changed.artist || track.title != changed.title;
                let metadata = artist || track.album != changed.album;
                if metadata {
                    *key = Key::new(changed);
                }
                reorder |= metadata || track.duration_ms != changed.duration_ms;
                refresh |= reorder
                    || state.rule.favorites && track.favorite != changed.favorite
                    || track.local_path != changed.local_path;
            }
            track.clone_from(changed);
        }
        if artist {
            state
                .picker
                .invalidate(tracks, matches!(self.dialog, Some(Dialog::Artists)));
        }
        if refresh {
            state.refresh(tracks, reorder);
            self.check_downloads();
        }
    }
}
