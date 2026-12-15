mod edits;
mod import;

use super::*;
use crate::plugins::providers::LOCAL_LIBRARY;
pub(super) use import::Imports;

impl Model {
    pub(super) fn show_dialog(&mut self, dialog: Option<Dialog>) -> Task<Message> {
        let focus = match &dialog {
            Some(Dialog::Account(..)) => Some("provider-token"),
            Some(Dialog::Playlist | Dialog::CopyPlaylist | Dialog::SmartPlaylist) => {
                self.playlist_name.clear();
                if matches!(dialog, Some(Dialog::CopyPlaylist)) && self.catalog.page.is_album() {
                    let name = match &self.catalog.page {
                        Page::Browse(_, item) => &item.title,
                        Page::Album(title, _) => title,
                        _ => unreachable!(),
                    };
                    self.playlist_name.extend(name.chars().take(256));
                }
                Some("playlist-name")
            }
            Some(Dialog::BaseUrl(..)) => Some("provider-url"),
            Some(Dialog::Artists) => Some("playlist-artist"),
            Some(Dialog::Link) => Some("track-link"),
            _ => None,
        };
        self.notice = None;
        self.dialog = dialog;
        focus.map_or_else(Task::none, iced::widget::operation::focus)
    }

    pub(super) fn library_action(&mut self, action: Library) -> Task<Message> {
        match action {
            Library::Pick => Task::perform(import::pick(), |paths| {
                Message::Library(Library::Import(paths))
            }),
            Library::Attach => self.attach_file(),
            Library::Import(paths) => self.import_files(paths),
            Library::Link(download) => self.open_link(download),
            Library::ServiceSearch(id) => self.service_search(id),
            Library::Favorite(i) => self.toggle_favorite(i),
            Library::ChoosePlaylist(i) => {
                let Some(track) = self.rows().get(i).cloned() else {
                    return Task::none();
                };
                self.show_dialog(Some(Dialog::Add(Box::new(track))))
            }
            Library::Original => match &self.dialog {
                Some(Dialog::Details(track)) => self.open_original(track),
                _ => Task::none(),
            },
            Library::OriginalAt(i) => self
                .rows()
                .get(i)
                .filter(|t| self.providers.external_only(t))
                .map_or_else(Task::none, |track| self.open_original(track)),
            Library::Create | Library::CreateSmart | Library::CopyPlaylist => {
                self.create_playlist(action)
            }
            Library::Delete(id) => self.delete_playlist(id),
            Library::ClearHistory => self.clear_history(),
            Library::Unlink(playlist, id) => self.unlink_track(playlist, id),
            Library::Add(id) => self.add_to_playlist(id),
            Library::Edit => self.edit_track(),
            Library::Remove(id) => self.remove_copy(id),
            Library::Backup => self.backup(),
            Library::ClearCache => self.clear_cache(),
            Library::Restore => {
                self.dialog = None;
                self.close(true)
            }
        }
    }

    fn open_original(&self, track: &Track) -> Task<Message> {
        let providers = self.providers.clone();
        let track = track.clone();
        Task::perform(
            async move {
                let provider = providers.get(&track.provider)?;
                provider.open_original(track).await.map(|_| String::new())
            },
            Message::Notice,
        )
    }

    fn service_search(&mut self, id: &'static str) -> Task<Message> {
        if self.catalog.page != Page::Service(id)
            || !self
                .providers
                .find(id)
                .is_some_and(|p| p.capabilities().external_search)
        {
            return Task::none();
        }
        let query = match ProviderRegistry::external_query(&self.catalog.query) {
            Ok(text) => text.to_owned(),
            Err(error) => return self.error(error),
        };
        let providers = self.providers.clone();
        Task::perform(
            async move {
                providers.get(id)?.open_search(query).await?;
                Ok(String::new())
            },
            Message::Notice,
        )
    }

    fn backup(&self) -> Task<Message> {
        let db = self.db.clone();
        Task::perform(
            async move {
                db.backup()
                    .await
                    .map(|_| "Резервная копия базы сохранена".into())
            },
            Message::Notice,
        )
    }

    fn clear_cache(&mut self) -> Task<Message> {
        self.artwork.clear();
        self.clear_audio_cache();
        let storage = self.storage.clone();
        let db = self.db.clone();
        Task::perform(
            async move {
                db.clear_artwork_previews().await?;
                tokio::task::spawn_blocking(move || storage.clear_cache())
                    .await
                    .map_err(|e| e.to_string())??;
                Ok("Кеш очищен".into())
            },
            Message::Notice,
        )
    }

    fn remove_copy(&mut self, id: String) -> Task<Message> {
        self.dialog = None;
        self.saving.removals += 1;
        if self.player.queue.current().is_some_and(|t| t.id == id) {
            self.stop();
            self.player.position = 0;
        }
        let db = self.db.clone();
        let target = id.clone();
        Task::perform(async move { db.remove_local(target).await }, move |r| {
            Message::Removed(id.clone(), r)
        })
    }

    pub(super) fn changed(&mut self, track: Track) -> Task<Message> {
        self.catalog.invalidate_tabs();
        self.update_catalog_track(&track);
        let queue = &mut self.player.queue;
        update_queued_track(queue, &track);
        let changed = queue
            .context
            .as_mut()
            .is_some_and(|c| update_queued_track(&mut c.list, &track));
        self.publish();
        let task = if matches!(
            self.catalog.page,
            Page::Favorites | Page::Smart(..) | Page::Artist(_) | Page::Album(..)
        ) {
            self.load(false)
        } else {
            self.load_art()
        };
        let save = if changed {
            self.save(true)
        } else {
            Task::none()
        };
        Task::batch([task, save, self.prefetch()])
    }

    pub(super) fn removed(&mut self, id: String, result: Result<(), String>) -> Task<Message> {
        self.saving.removals -= 1;
        if let Err(error) = result {
            self.notify(Err(error));
            return self.finish();
        }
        self.catalog.invalidate_tabs();
        let current = self.player.queue.current().is_some_and(|t| t.id == id);
        if current && (self.player.active || self.player.starting()) {
            self.stop();
        }
        let queue = &mut self.player.queue;
        remove_copy_from_queue(queue, &id);
        if let Some(context) = &mut queue.context {
            remove_copy_from_queue(&mut context.list, &id);
            context.boundary = None;
            if context.list.tracks.is_empty() || queue.tracks.is_empty() {
                queue.context = None;
            }
        }
        if current {
            self.player.reset_position();
        }
        self.downloads.remove(&id);
        if self.saving.closing {
            return self.finish();
        }
        Task::batch([
            self.save(true),
            self.load(false),
            self.refresh_suggestions(),
        ])
    }
}

fn update_queued_track(queue: &mut Queue, track: &Track) -> bool {
    let mut changed = false;
    for item in &mut queue.tracks {
        if item.id == track.id && item != track {
            item.clone_from(track);
            changed = true;
        }
    }
    changed
}

fn remove_copy_from_queue(queue: &mut Queue, id: &str) {
    for i in (0..queue.tracks.len()).rev() {
        if queue.tracks[i].id != id {
            continue;
        }
        if queue.tracks[i].provider == LOCAL_LIBRARY {
            queue.remove(i);
        } else {
            queue.tracks[i].local_path = None;
        }
    }
}

async fn save_if_missing(
    db: &Database,
    providers: &ProviderRegistry,
    track: &Track,
) -> Result<(), String> {
    if db.get(track.id.clone()).await?.is_none() {
        db.upsert(providers.bookmark(track)).await?;
    }
    Ok(())
}
