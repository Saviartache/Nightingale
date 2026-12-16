use super::*;

pub(super) struct Pending {
    pub(super) ticket: u64,
    pub(super) large: bool,
    _cancel: uikit::task::Handle,
}

impl Artwork {
    fn task(
        &mut self,
        large: bool,
        work: impl Future<Output = ResultKind> + Send + 'static,
    ) -> (Task<Message>, Pending) {
        self.serial = self.serial.wrapping_add(1);
        let ticket = self.serial;
        let (task, handle) =
            Task::perform(work, move |result| Message::Art(Event { ticket, result })).abortable();
        let pending = Pending {
            ticket,
            large,
            _cancel: handle.abort_on_drop(),
        };
        (task, pending)
    }

    pub(super) fn query(&mut self, db: Database, names: Vec<String>) -> Task<Message> {
        let (task, pending) = self.task(false, async move {
            let items = db
                .artwork_previews(names.clone())
                .await
                .unwrap_or_else(|_| {
                    eprintln!(r#"{{"event":"artwork_lookup_failed"}}"#);
                    names.into_iter().map(|name| (name, None)).collect()
                });
            ResultKind::Previews(items)
        });
        self.lookup = Some(pending);
        task
    }

    pub(super) fn load(
        &mut self,
        model: &Model,
        source: Source,
        name: String,
        large: bool,
    ) -> Task<Message> {
        let storage = model.storage.clone();
        let client = model.client.clone();
        let db = model.db.clone();
        let previous = self.cache.get(&name).and_then(|c| c.preview.clone());
        let key = name.clone();
        let (task, pending) = self.task(large, async move {
            let image = source.read(storage, client, large).await;
            if let Some(data) = &image
                && !matches!(previous, Some(Handle::Rgba { pixels, .. }) if pixels[..] == data.preview)
                && db
                    .store_artwork_preview(name.clone(), data.preview.clone())
                    .await
                    .is_err()
            {
                eprintln!(r#"{{"event":"artwork_store_failed"}}"#);
            }
            ResultKind::Image(name, image.map(Box::new))
        });
        self.pending.insert(key, pending);
        task
    }
}
