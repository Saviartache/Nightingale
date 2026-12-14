use super::*;
use crate::downloads::Download;
use crate::providers::youtube;
use std::path::PathBuf;

impl Model {
    pub(super) fn library_action(&mut self, action: Library) -> Task<Message> {
        let db = self.db.clone();
        let storage = self.storage.clone();
        match action {
            Library::Pick => {
                return Task::perform(pick(), |paths| Message::Library(Library::Import(paths)));
            }
            Library::Attach => {
                let Some(Dialog::Details(track)) = self.dialog.take() else {
                    return Task::none();
                };
                let track = self.providers.bookmark(&track);
                self.importing += 1;
                return Task::perform(
                    async move {
                        let Some(file) = picker().pick_file().await else {
                            return Ok(None);
                        };
                        let path = file.path().to_owned();
                        let saved = crate::library::attach(&storage, &db, track, path).await?;
                        Ok(Some(Box::new(saved)))
                    },
                    Message::Attached,
                );
            }
            Library::Import(paths) if !paths.is_empty() => {
                self.importing += 1;
                let job = import(storage, db, paths);
                return Task::perform(job, Message::Imported);
            }
            Library::Favorite(i) => {
                if let Some(track) = self.rows().get(i).cloned() {
                    let providers = self.providers.clone();
                    let job = async move {
                        if db.get(track.id.clone()).await?.is_none() {
                            db.upsert(providers.bookmark(&track)).await?;
                        }
                        let mut updated = track;
                        updated.favorite = !updated.favorite;
                        providers
                            .get("local")?
                            .favorite(updated.id.clone(), updated.favorite)
                            .await?;
                        Ok(Box::new(updated))
                    };
                    return Task::perform(job, Message::Changed);
                }
            }
            Library::Create | Library::CopyPlaylist => {
                let name = std::mem::take(&mut self.playlist_name);
                if name.trim().is_empty() {
                    self.notify(Err("Введите название".into()));
                    return Task::none();
                }
                self.dialog = None;
                let tracks = matches!(action, Library::CopyPlaylist).then(|| {
                    self.rows()
                        .iter()
                        .map(|t| self.providers.bookmark(t))
                        .collect()
                });
                return Task::perform(
                    async move {
                        let id = match tracks {
                            Some(rows) => db.import_playlist(name.clone(), rows).await?,
                            None => db.create_playlist(name.clone()).await?,
                        };
                        Ok(Page::Playlist(id, name))
                    },
                    |result| match result {
                        Ok(page) => Message::Navigate(page),
                        Err(error) => Message::Notice(Err(error)),
                    },
                );
            }
            Library::Delete(id) => {
                self.dialog = None;
                return Task::perform(async move { db.delete_playlist(id).await }, |r| match r {
                    Ok(()) => Message::Navigate(Page::Library),
                    Err(error) => Message::Notice(Err(error)),
                });
            }
            Library::Unlink(playlist, id) => {
                self.dialog = None;
                return Task::perform(
                    async move {
                        db.remove_from_playlist(playlist, id)
                            .await
                            .map(|_| "Удалено из плейлиста".into())
                    },
                    Message::Updated,
                );
            }
            Library::Add(id) => {
                if let Some(Dialog::Details(track)) = self.dialog.take() {
                    let track = self.providers.bookmark(&track);
                    return Task::perform(
                        async move {
                            if db.get(track.id.clone()).await?.is_none() {
                                db.upsert(track.clone()).await?;
                            }
                            db.add_to_playlist(id, track.id)
                                .await
                                .map(|_| "Добавлено в плейлист".into())
                        },
                        Message::Notice,
                    );
                }
            }
            Library::Edit => {
                if let Some(Dialog::Details(track)) = self.dialog.take() {
                    let saved = self.providers.bookmark(&track);
                    return Task::perform(
                        async move {
                            if db.get(saved.id.clone()).await?.is_none() {
                                db.upsert(saved).await?;
                            }
                            db.edit(*track.clone()).await?;
                            Ok(track)
                        },
                        Message::Changed,
                    );
                }
            }
            Library::Remove(id) => {
                self.dialog = None;
                if self.player.queue.current().is_some_and(|t| t.id == id) {
                    self.stop();
                    self.player.position = 0;
                }
                let target = id.clone();
                return Task::perform(async move { db.remove_local(target).await }, move |r| {
                    Message::Removed(id.clone(), r)
                });
            }
            Library::Backup => {
                return Task::perform(
                    async move {
                        db.backup()
                            .await
                            .map(|_| "Резервная копия базы сохранена".into())
                    },
                    Message::Notice,
                );
            }
            Library::ClearCache => {
                self.artwork = Artwork::default();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || storage.clear_cache())
                            .await
                            .map_err(|e| e.to_string())??;
                        Ok("Кеш очищен".into())
                    },
                    Message::Notice,
                );
            }
            Library::Restore => {
                self.dialog = None;
                return self.close(true);
            }
            Library::Direct(download) => return self.direct(download),
            Library::Import(_) => {}
        }
        Task::none()
    }

    fn direct(&mut self, download: bool) -> Task<Message> {
        let raw = self.link.trim();
        if let Some(id) = youtube::playlist_link(raw) {
            self.link.clear();
            return self.navigate(Page::PublicPlaylist(id));
        }
        let track = match youtube::from_link(raw) {
            Some(track) => track,
            None => match Download::direct(raw) {
                Ok(job) => job.track,
                Err(error) => return self.error(error),
            },
        };
        self.link.clear();
        self.dialog = None;
        let db = self.db.clone();
        let providers = self.providers.clone();
        let resolve = async move {
            if let Some(saved) = db.get(track.id.clone()).await? {
                return Ok(saved);
            }
            let provider = providers.get(&track.provider)?;
            if provider.capabilities().metadata {
                return provider.metadata(track.id).await;
            }
            Ok(track)
        };
        if download {
            return self.choose_quality(async move { Ok(vec![resolve.await?]) });
        }
        self.importing += 1;
        let db = self.db.clone();
        let providers = self.providers.clone();
        Task::perform(
            async move {
                let track = resolve.await?;
                if db.get(track.id.clone()).await?.is_none() {
                    db.upsert(providers.bookmark(&track)).await?;
                }
                Ok("Добавлено в медиатеку".into())
            },
            Message::Imported,
        )
    }

    pub(super) fn changed(&mut self, track: Track) -> Task<Message> {
        for item in self
            .catalog
            .tracks
            .iter_mut()
            .chain(&mut self.player.queue.tracks)
        {
            if item.id == track.id {
                *item = track.clone();
            }
        }
        self.publish();
        if matches!(
            self.catalog.page,
            Page::Favorites | Page::Artist(_) | Page::Album(_)
        ) {
            self.load(false)
        } else {
            self.load_art()
        }
    }

    pub(super) fn removed(&mut self, id: String) -> Task<Message> {
        let queue = &mut self.player.queue;
        for i in (0..queue.tracks.len()).rev() {
            if queue.tracks[i].id == id {
                if queue.tracks[i].provider == "local" {
                    queue.remove(i);
                } else {
                    queue.tracks[i].local_path = None;
                }
            }
        }
        self.downloads.remove(&id);
        Task::batch([self.save(true), self.load(false)])
    }
}

fn picker() -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new()
        .set_title("Импорт музыки")
        .add_filter(
            "Аудио",
            &["mp3", "m4a", "flac", "wav", "ogg", "aiff", "aif"],
        )
}

async fn pick() -> Vec<PathBuf> {
    picker()
        .pick_files()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|file| file.path().to_owned())
        .collect()
}

async fn import(storage: Storage, db: Database, paths: Vec<PathBuf>) -> Result<String, String> {
    let total = paths.len();
    let mut count = 0;
    let mut failure = None;
    for path in paths {
        match crate::library::import(&storage, &db, path).await {
            Ok(_) => count += 1,
            Err(error) => failure = Some(error),
        }
    }
    let report = format!("Обработано файлов {count} из {total}");
    match failure {
        Some(error) => Err(format!("{report} · {error}")),
        None => Ok(report),
    }
}
