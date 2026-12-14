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
        let name = std::mem::take(&mut self.playlist_name);
        if name.trim().is_empty() {
            return self.error("Введите название".into());
        }
        self.dialog = None;
        let db = self.db.clone();
        let tracks = copy.then(|| {
            self.rows()
                .iter()
                .map(|t| self.providers.bookmark(t))
                .collect()
        });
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

    pub(super) fn add_to_playlist(&mut self, id: i64) -> Task<Message> {
        let Some(Dialog::Details(track)) = self.dialog.take() else {
            return Task::none();
        };
        let db = self.db.clone();
        let providers = self.providers.clone();
        Task::perform(
            async move {
                save_if_missing(&db, &providers, &track).await?;
                db.add_to_playlist(id, track.id)
                    .await
                    .map(|_| "Добавлено в плейлист".into())
            },
            Message::Notice,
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
