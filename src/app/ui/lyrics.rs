use super::*;
use crate::app::lyrics::Status;
use uikit::widgets::media::lyrics::Panel;

pub(super) fn view(model: &Model, scale: Scale) -> View<'_> {
    let lang = model.config.language;
    let title = lang.lyrics();
    if model.player.queue.current().is_none() {
        return Panel::status(title, EmptyState::message(lang.no_track())).view(scale);
    }
    let panel = match &model.lyrics.status {
        Status::Ready(song) => Panel::new(title, &song.lyrics).track(&song.title, &song.artist),
        Status::Idle | Status::Loading(_) => {
            let loading = EmptyState::message(lang.finding_lyrics()).icon(glyph::SPINNER);
            return Panel::status(title, loading).view(scale);
        }
        Status::InvalidMetadata => {
            return Panel::status(title, EmptyState::message(lang.lyrics_metadata())).view(scale);
        }
        Status::Missing | Status::Failed => {
            let message = match model.lyrics.status {
                Status::Missing => lang.lyrics_missing(),
                _ => lang.lyrics_failed(),
            };
            let retry = Button::secondary(lang.retry_lyrics())
                .hug()
                .on_press(Msg::RetryLyrics);
            Panel::status(title, EmptyState::message(message).actions(retry))
        }
    };
    panel.source("Genius", Msg::OpenLyrics).view(scale)
}
