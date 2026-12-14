use super::*;
use std::path::PathBuf;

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
        let job = import(self.storage.clone(), self.db.clone(), paths);
        Task::perform(job, Message::Imported)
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
