use super::*;
use std::path::PathBuf;

#[cfg(test)]
#[path = "../../../tests/app/library/import.rs"]
mod tests;

#[derive(Default)]
pub(in crate::app) struct Imports {
    // iced emits one drop per file. Group later drops while the current batch runs.
    pending: Option<Vec<PathBuf>>,
}

impl Model {
    pub(super) fn attach_file(&mut self) -> Task<Message> {
        let Some(Dialog::Details(track)) = self.dialog.take() else {
            return Task::none();
        };
        let track = self.providers.bookmark(&track);
        let storage = self.storage.clone();
        let db = self.db.clone();
        self.importing += 1;
        Task::perform(
            async move {
                let Some(file) = picker().pick_file().await else {
                    return Ok(None);
                };
                let path = file.path().to_owned();
                let saved = crate::library::attach(&storage, &db, track, path).await?;
                Ok(Some(Box::new(saved)))
            },
            Message::Attached,
        )
    }

    pub(super) fn import_files(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        if paths.is_empty() {
            return Task::none();
        }
        self.importing += 1;
        let job = import(self.storage.clone(), self.db.clone(), paths, |_| {});
        Task::perform(job, Message::Imported)
    }

    pub(in crate::app) fn mini_import(&mut self, paths: Option<Vec<PathBuf>>) -> Task<Message> {
        if self.saving.closing || paths.as_ref().is_some_and(Vec::is_empty) {
            return Task::none();
        }
        if let Some(pending) = &mut self.mini.imports.pending {
            if let Some(paths) = paths {
                pending.extend(paths);
            }
            return Task::none();
        }
        self.start_mini_import(paths)
    }

    fn start_mini_import(&mut self, paths: Option<Vec<PathBuf>>) -> Task<Message> {
        self.importing += 1;
        self.mini.imports.pending = Some(Vec::new());
        let job = import_for_queue(self.storage.clone(), self.db.clone(), paths);
        Task::perform(job, Message::MiniImported)
    }

    pub(in crate::app) fn mini_imported(
        &mut self,
        (tracks, error): (Vec<Track>, Option<String>),
    ) -> Task<Message> {
        let Some(pending) = self.mini.imports.pending.take() else {
            return Task::none();
        };
        self.importing -= 1;
        if let Some(error) = error {
            self.notify(Err(error));
        }
        let next = if pending.is_empty() {
            Task::none()
        } else {
            self.start_mini_import(Some(pending))
        };
        let update = if tracks.is_empty() {
            self.finish()
        } else {
            self.append_imported(tracks)
        };
        Task::batch([next, update])
    }

    fn append_imported(&mut self, tracks: Vec<Track>) -> Task<Message> {
        let queue = &mut self.player.queue;
        let empty = queue.tracks.is_empty();
        let count = tracks.len();
        queue.tracks.reserve(count);
        for track in tracks {
            queue.push(track);
        }
        if empty {
            self.player.reset_position();
        }
        if self.saving.closing {
            return self.finish();
        }
        let reload = match self.catalog.page {
            Page::Home | Page::Favorites | Page::Smart(..) | Page::Album(_) | Page::Artist(_)
                if self.catalog.pending_page.is_none() =>
            {
                self.load(false)
            }
            _ => Task::none(),
        };
        Task::batch([
            self.save_appended(count),
            self.load_art(),
            self.prefetch(),
            reload,
        ])
    }

    pub(super) fn open_link(&mut self, download: bool) -> Task<Message> {
        let raw = self.link.trim();
        if let Some((provider, id)) = self.providers.playlist_link(raw) {
            self.link.clear();
            return self.navigate(Page::PublicPlaylist(provider, id));
        }
        let track = match self.providers.track_link(raw) {
            Ok(track) => track,
            Err(error) => return self.error(error),
        };
        self.link.clear();
        self.dialog = None;
        let db = self.db.clone();
        let providers = self.providers.clone();
        if download {
            return self.choose_quality(async move {
                Ok(vec![catalog::lookup(&db, &providers, track).await?])
            });
        }
        self.notify(Ok("Получаем сведения о треке…".into()));
        Task::perform(
            async move { catalog::lookup(&db, &providers, track).await },
            |result| match result {
                Ok(track) => Message::Dialog(Some(Dialog::Add(Box::new(track)))),
                Err(error) => Message::Notice(Err(error)),
            },
        )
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

pub(super) async fn pick() -> Vec<PathBuf> {
    picker()
        .pick_files()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|file| file.path().to_owned())
        .collect()
}

async fn import_for_queue(
    storage: Storage,
    db: Database,
    paths: Option<Vec<PathBuf>>,
) -> (Vec<Track>, Option<String>) {
    let paths = match paths {
        Some(paths) => paths,
        None => pick().await,
    };
    let mut tracks = Vec::with_capacity(paths.len());
    let report = import(storage, db, paths, |track| tracks.push(track)).await;
    (tracks, report.err())
}

async fn import(
    storage: Storage,
    db: Database,
    paths: Vec<PathBuf>,
    mut on_track: impl FnMut(Track),
) -> Result<String, String> {
    let total = paths.len();
    let mut count = 0;
    let mut failure = None;
    for path in paths {
        match crate::library::import(&storage, &db, path).await {
            Ok(track) => {
                count += 1;
                on_track(track);
            }
            Err(error) => failure = Some(error),
        }
    }
    let report = format!("Обработано файлов {count} из {total}");
    match failure {
        Some(error) => Err(format!("{report} · {error}")),
        None => Ok(report),
    }
}
