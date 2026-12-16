use super::query::{self, Batch, Page};
use crate::{Selection, Services, track};
use futures::{FutureExt, future::BoxFuture, stream::FuturesUnordered};
use nightingale::core::Track;
use serde_json::json;
use std::collections::HashSet;

const MAX_ROWS: usize = 2_000;

#[derive(Default)]
pub(super) struct Browser {
    pub page: Page,
    pub pending: FuturesUnordered<BoxFuture<'static, Result<Batch, String>>>,
    tracks: Vec<Track>,
    next: Vec<Page>,
    number: usize,
    failure: Option<String>,
}

impl Browser {
    pub async fn open(&mut self, s: &Services, page: Page) {
        let changed = self.page != page;
        self.pending.clear();
        self.next.clear();
        self.tracks.clear();
        self.number = 0;
        self.page = page;
        self.next.push(self.page.clone());
        if let Page::Search(text, None) = &self.page {
            for provider in query::providers(s) {
                self.next
                    .push(Page::Search(text.clone(), Some(provider.id())));
            }
        }
        self.more(s).await;
        if changed {
            self.publish(s).await;
        }
    }

    pub async fn more(&mut self, s: &Services) {
        if !self.pending.is_empty() || self.next.is_empty() {
            return;
        }
        self.failure = None;
        for page in self.next.drain(..) {
            self.pending.push(page.load(s.clone(), self.number).boxed());
        }
        self.number += 1;
        s.emit(json!({"type": "busy", "busy": true})).await;
    }

    pub async fn loaded(&mut self, s: &Services, result: Result<Batch, String>) {
        let before = self.tracks.len();
        match result {
            Ok(batch) => self.merge(batch),
            Err(error) => self.failure = Some(error),
        }
        if self.pending.is_empty() || self.tracks.len() != before {
            self.publish(s).await;
        }
        if self.pending.is_empty() {
            s.emit(json!({"type": "busy", "busy": false})).await;
            if let Some(error) = self.failure.take() {
                s.error(error).await;
            }
        }
    }

    fn merge(&mut self, mut batch: Batch) {
        if let Some(page) = batch.next {
            self.next.push(page);
        }
        let known: HashSet<_> = self.tracks.iter().map(|t| t.id.as_str()).collect();
        let mut seen = HashSet::new();
        batch
            .tracks
            .retain(|t| !known.contains(t.id.as_str()) && seen.insert(t.id.clone()));
        let remaining = MAX_ROWS - self.tracks.len();
        if batch.tracks.len() > remaining
            || batch.tracks.len() == remaining && !self.next.is_empty()
        {
            self.next.clear();
            batch.tracks.truncate(remaining);
            self.failure = Some(format!("Показаны первые {MAX_ROWS} треков. Уточните поиск"));
        }
        self.tracks.append(&mut batch.tracks);
    }

    async fn publish(&mut self, s: &Services) {
        let (page, playlist) = self.page.identity();
        let mut event = json!({
            "type": "catalog", "page": page, "playlist": playlist,
            "more": self.pending.is_empty() && !self.next.is_empty(),
        });
        event["tracks"] = self.tracks.iter().map(|t| track(&s.storage, t)).collect();
        s.emit(event).await;
    }

    pub async fn changed(&mut self, s: &Services, track: &Track) {
        if matches!(self.page, Page::Favorites) {
            self.open(s, self.page.clone()).await;
        } else if let Some(row) = self.tracks.iter_mut().find(|t| t.id == track.id) {
            row.clone_from(track);
            self.publish(s).await;
        } else if track.local_path.is_some() && matches!(self.page, Page::Home | Page::Downloads) {
            self.open(s, self.page.clone()).await;
        }
    }

    pub async fn find(&mut self, s: &Services, id: &str) -> Result<Track, String> {
        if let Some(track) = self.tracks.iter().find(|t| t.id == id) {
            return Ok(track.clone());
        }
        s.db.get(id.to_owned())
            .await?
            .ok_or("Трек не найден".into())
    }

    pub async fn select(
        &mut self,
        s: &Services,
        id: &str,
        append: bool,
    ) -> Result<Selection, String> {
        if !append
            && !matches!(self.page, Page::Search(..))
            && let Some(index) = self.tracks.iter().position(|t| t.id == id)
        {
            return Ok(Selection::Play {
                tracks: self.tracks.clone(),
                index,
                append,
            });
        }
        Ok(Selection::Play {
            tracks: vec![self.find(s, id).await?],
            index: 0,
            append,
        })
    }
}
