use super::*;
use crate::app::lyrics::Status;
use uikit::widgets::media::lyrics::Panel;

pub(super) fn tooltip(model: &Model) -> &'static str {
    let lang = model.config.language;
    match model.lyrics.status {
        _ if model.player.queue.current().is_none() => lang.no_track(),
        Status::Loading(_) => lang.finding_lyrics(),
        Status::Missing => lang.lyrics_missing(),
        Status::InvalidMetadata => lang.lyrics_metadata(),
        Status::Failed => lang.lyrics_failed(),
        _ => lang.lyrics(),
    }
}

pub(super) fn view(model: &Model, scale: Scale) -> View<'_> {
    let lang = model.config.language;
    let title = lang.lyrics();
    if model.player.queue.current().is_none() {
        return Panel::status(title, EmptyState::message(lang.no_track())).view(scale);
    }
    let panel = match &model.lyrics.status {
        Status::Ready(_) if model.lyrics.synchronizing() => Panel::status(
            title,
            EmptyState::message(lang.syncing_lyrics()).icon(glyph::SPINNER),
        ),
        Status::Ready(song) => {
            let cue = model.lyrics_cue(song);
            Panel::synced(title, &song.lyrics.lines, cue.current, cue.progress)
                .track(&song.title, &song.artist)
        }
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
