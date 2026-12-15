use super::*;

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

    pub(super) fn create_playlist(&mut self, copy: bool) -> Task<Message> {
        let name = self.playlist_name.trim();
        if name.is_empty() || name.chars().count() > 256 || name.chars().any(char::is_control) {
            return self.error("Введите название длиной от 1 до 256 символов".into());
        }
        if self.catalog.playlists.iter().any(|(_, n)| n == name) {
            return self.error("Плейлист с таким названием уже есть".into());
        }
        let name = name.to_owned();
        let db = self.db.clone();
        let tracks = match self.dialog.take() {
            Some(Dialog::Add(track)) => Some(vec![self.providers.bookmark(&track)]),
            Some(Dialog::CopyPlaylist) if copy => Some(
                (0..self.rows().len())
                    .map(|rank| self.providers.bookmark(&self.rows()[self.row_slot(rank)]))
                    .collect(),
            ),
            Some(Dialog::Playlist) => None,
            _ => return Task::none(),
        };
        Task::perform(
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

    pub(super) fn add_to_playlist(&mut self, id: i64) -> Task<Message> {
        let Some(Dialog::Add(track)) = self.dialog.take() else {
            return Task::none();
        };
        let db = self.db.clone();
        let track = self.providers.bookmark(&track);
        Task::perform(
            async move {
                if db.add_track(id, track).await? {
                    Ok("Добавлено в плейлист".into())
                } else {
                    Ok("Трек уже есть в этом плейлисте".into())
                }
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
