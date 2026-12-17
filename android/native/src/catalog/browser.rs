use super::query::{self, Batch, Page};
use crate::{Selection, Services, track};
use futures::{FutureExt, future::BoxFuture, stream::FuturesUnordered};
use nightingale::core::Track;
use serde_json::json;
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::Semaphore;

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
        let clear_rows = self.page != page || page == Page::Home && !self.tracks.is_empty();
        self.pending.clear();
        self.next.clear();
        self.tracks.clear();
        self.number = 0;
        self.page = page;
        self.next.push(self.page.clone());
        if let Page::Search(text, None) = &self.page {
            for provider in query::providers(s).filter(|p| p.capabilities().search) {
                self.next
                    .push(Page::Search(text.clone(), Some(provider.id())));
            }
        }
        self.more(s).await;
        if clear_rows {
            self.publish(s).await;
        }
    }

    pub async fn more(&mut self, s: &Services) {
        if !self.pending.is_empty() || self.next.is_empty() {
            return;
        }
        self.failure = None;
        let permits = Arc::new(Semaphore::new(4));
        for page in self.next.drain(..) {
            let permits = permits.clone();
            let load = page.load(s.clone(), self.number);
            self.pending.push(
                async move {
                    let _permit = permits.acquire().await.map_err(|_| "Поиск отменён")?;
                    load.await
                }
                .boxed(),
            );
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
            if let Some(error) = self.failure.take()
                && (self.tracks.is_empty() || !matches!(self.page, Page::Search(_, None)))
            {
                s.notice(error).await;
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
        event["tracks"] = self.tracks.iter().map(|t| track(s, t)).collect();
        s.emit(event).await;
    }

    pub async fn changed(&mut self, s: &Services, track: &Track) {
        if matches!(self.page, Page::Favorites) {
            self.open(s, self.page.clone()).await;
        } else if let Some(row) = self.tracks.iter_mut().find(|t| t.id == track.id) {
            row.clone_from(track);
            self.publish(s).await;
        } else if track.local_path.is_some() && matches!(self.page, Page::All | Page::Downloads) {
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
        let item = self.find(s, id).await?;
        if item.local_path.is_none() && !s.providers.can_stream(&item) {
            return Err("Полная версия записи недоступна".into());
        }
        if !append && !matches!(self.page, Page::Search(..)) {
            let mut tracks = Vec::with_capacity(self.tracks.len());
            let mut index = None;
            for row in &self.tracks {
                if row.local_path.is_none() && !s.providers.can_stream(row) {
                    continue;
                }
                if row.id == id {
                    index = Some(tracks.len());
                }
                tracks.push(row.clone());
            }
            if let Some(index) = index {
                return Ok(Selection::Play {
                    tracks,
                    index,
                    append,
                });
            }
        }
        Ok(Selection::Play {
            tracks: vec![item],
            index: 0,
            append,
        })
    }
}
