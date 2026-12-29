use super::*;
use crate::app::catalog::{bounded, validate_tracks};

/// Enough for the longest list of pages and releases with retries.
const TIMEOUT: u64 = 300;

#[derive(Clone)]
pub struct Found {
    options: Option<Arc<quality::Selection>>,
    skipped: usize,
}

impl Found {
    pub(super) fn new(options: Option<quality::Selection>, skipped: usize) -> Self {
        Self {
            options: options.map(Arc::new),
            skipped,
        }
    }
}

async fn collect(
    db: Database,
    providers: ProviderRegistry,
    service: &'static str,
    artist: String,
) -> Result<(Vec<Track>, usize), String> {
    let found = providers.get(service)?.artist_tracks(artist).await?;
    validate_tracks(service, &found.tracks)?;
    Ok((db.merge_saved(found.tracks).await?, found.skipped))
}

async fn select(
    providers: ProviderRegistry,
    tracks: Vec<Track>,
    skipped: usize,
) -> Result<Found, String> {
    if tracks.is_empty() {
        return Ok(Found::new(None, skipped));
    }
    let options = quality::Selection::resolve(providers, tracks).await?;
    Ok(Found::new(Some(options), skipped))
}

impl Model {
    /// The service and artist ID of the open page when all music can be downloaded at once.
    pub(in crate::app) fn downloadable_artist(&self) -> Option<(&'static str, &str)> {
        let Page::Browse(service, item) = &self.catalog.page else {
            return None;
        };
        let caps = self.providers.find(service)?.capabilities();
        (item.kind == CatalogKind::Artist && caps.download && caps.artist_downloads)
            .then_some((*service, item.id.as_str()))
    }

    pub(super) fn collect_artist(&mut self) -> Task<Message> {
        let Some((service, artist)) = self.downloadable_artist().filter(|_| !self.collecting)
        else {
            return Task::none();
        };
        let request = collect(
            self.db.clone(),
            self.providers.clone(),
            service,
            artist.to_owned(),
        );
        self.collecting = true;
        self.notify(Ok("Собираем всю музыку исполнителя…".into()));
        Task::perform(bounded(request, TIMEOUT), |result| {
            Message::Transfer(Transfer::Collected(result))
        })
    }

    pub(super) fn artist_collected(
        &mut self,
        result: Result<(Vec<Track>, usize), String>,
    ) -> Task<Message> {
        let (mut tracks, skipped) = match result {
            Ok(found) => found,
            Err(error) => {
                self.collecting = false;
                return self.error(error);
            }
        };
        tracks.retain(|track| self.can_download(track) && !self.downloads.pending(&track.id));
        Task::perform(select(self.providers.clone(), tracks, skipped), |result| {
            Message::Transfer(Transfer::Artist(result))
        })
    }

    pub(super) fn choose_artist(&mut self, result: Result<Found, String>) -> Task<Message> {
        self.collecting = false;
        let found = match result {
            Ok(found) => found,
            Err(error) => return self.error(error),
        };
        let task = match found.options {
            Some(options) => self.show_dialog(Some(Dialog::Quality(options, None))),
            None => {
                self.notify(Ok("Вся музыка исполнителя уже скачана или в очереди".into()));
                Task::none()
            }
        };
        if found.skipped > 0 {
            self.notify(Err(format!("Недоступно альбомов · {}", found.skipped)));
        }
        task
    }
}
