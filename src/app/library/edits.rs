use super::*;

enum Playlist {
    Empty,
    Copy(Vec<Track>),
    Smart(Option<i64>, catalog::Rule),
}

impl Playlist {
    async fn save(self, db: Database, name: String) -> Result<Page, String> {
        let id = match self {
            Self::Empty => db.create_playlist(name.clone()).await?,
            Self::Copy(tracks) => db.import_playlist(name.clone(), tracks).await?,
            Self::Smart(source, rule) => {
                let json = serde_json::to_string(&rule).map_err(|e| e.to_string())?;
                let id = db.create_smart(name.clone(), source, json).await?;
                return Ok(Page::Smart(id, name));
            }
        };
        Ok(Page::Playlist(id, name))
    }
}

impl Model {
    pub(super) fn toggle_favorite(&self, index: usize) -> Task<Message> {
        let Some(mut track) = self.rows().get(index).cloned() else {
            return Task::none();
        };
        let db = self.db.clone();
        let providers = self.providers.clone();
        Task::perform(
            async move {
                save_if_missing(&db, &providers, &track).await?;
                track.favorite = !track.favorite;
                providers
                    .local()?
                    .favorite(track.id.clone(), track.favorite)
                    .await?;
                Ok(Box::new(track))
            },
            Message::Changed,
        )
    }

    pub(super) fn edit_track(&mut self) -> Task<Message> {
        let Some(Dialog::Details(track)) = self.dialog.take() else {
            return Task::none();
        };
        let db = self.db.clone();
        let providers = self.providers.clone();
        Task::perform(
            async move {
                save_if_missing(&db, &providers, &track).await?;
                db.edit((*track).clone()).await?;
                Ok(track)
            },
            Message::Changed,
        )
    }

    pub(super) fn create_playlist(&mut self, action: Library) -> Task<Message> {
        let name = self.playlist_name.trim();
        if name.is_empty() || name.chars().count() > 256 || name.chars().any(char::is_control) {
            return self.error("Введите название длиной от 1 до 256 символов".into());
        }
        if self.catalog.playlists.iter().any(|(_, n)| n == name) {
            return self.error("Плейлист с таким названием уже есть".into());
        }
        let playlist = match (&self.dialog, action) {
            (Some(Dialog::Playlist), Library::Create) => Playlist::Empty,
            (Some(Dialog::CopyPlaylist), Library::CopyPlaylist) => {
                Playlist::Copy(self.playlist_tracks())
            }
            (Some(Dialog::SmartPlaylist), Library::CreateSmart) => {
                let source = match self.catalog.page {
                    Page::Playlist(id, _) => Some(id),
                    Page::Favorites => None,
                    _ => return Task::none(),
                };
                Playlist::Smart(source, self.catalog.filters.rule.clone())
            }
            _ => return Task::none(),
        };
        self.dialog = None;
        Task::perform(
            playlist.save(self.db.clone(), name.to_owned()),
            |r| match r {
                Ok(page) => Message::Navigate(page),
                Err(error) => Message::Notice(Err(error)),
            },
        )
    }

    pub(super) fn delete_playlist(&mut self, id: i64) -> Task<Message> {
        self.dialog = None;
        let db = self.db.clone();
        Task::perform(async move { db.delete_playlist(id).await }, |r| match r {
            Ok(()) => Message::Navigate(Page::Library),
            Err(error) => Message::Notice(Err(error)),
        })
    }

    pub(super) fn clear_history(&mut self) -> Task<Message> {
        if !matches!(self.dialog, Some(Dialog::ClearHistory)) {
            return Task::none();
        }
        self.dialog = None;
        let db = self.db.clone();
        Task::perform(
            async move { db.clear_history().await },
            Message::HistoryChanged,
        )
    }

    fn playlist_tracks(&self) -> Vec<Track> {
        self.ordered_rows()
            .map(|track| self.providers.bookmark(track))
            .collect()
    }

    pub(super) fn add_to_playlist(&mut self, id: i64) -> Task<Message> {
        let tracks = match &self.dialog {
            Some(Dialog::Add(track)) => vec![self.providers.bookmark(track)],
            Some(Dialog::AddAlbum) if self.catalog.page.is_album() => self.playlist_tracks(),
            _ => return Task::none(),
        };
        self.dialog = None;
        let db = self.db.clone();
        Task::perform(
            async move {
                let total = tracks.len();
                let added = db.add_tracks(id, tracks).await?;
                Ok(match (total, added) {
                    (1, 0) => "Трек уже есть в этом плейлисте".into(),
                    (1, _) => "Добавлено в плейлист".into(),
                    (_, 0) => "Все треки уже есть в этом плейлисте".into(),
                    _ => format!("Добавлено в плейлист {added} из {total}"),
                })
            },
            move |result| Message::PlaylistAdded(id, result),
        )
    }

    pub(super) fn unlink_track(&mut self, playlist: i64, id: String) -> Task<Message> {
        self.dialog = None;
        let db = self.db.clone();
        Task::perform(
            async move {
                db.remove_from_playlist(playlist, id)
                    .await
                    .map(|_| "Удалено из плейлиста".into())
            },
            Message::Updated,
        )
    }
}
