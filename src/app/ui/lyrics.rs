use super::*;
use crate::app::lyrics::{Status, credits};
use uikit::widgets::media::lyrics::{Frame, Panel};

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
    let Some(track) = model.player.queue.current() else {
        return Panel::status(title, EmptyState::message(lang.no_track())).view(scale);
    };
    let (name, artist) = credits(track);
    let panel = match &model.lyrics.status {
        Status::Ready(song) => {
            let lyrics = &model.lyrics;
            let lines = &song.lyrics.lines;
            let panel = if lyrics.has_timing() {
                Panel::timed(title, lines, move |now| {
                    let cue = lyrics.cue_at(song, now);
                    Frame {
                        current: cue.current,
                        progress: cue.progress,
                        animate: cue.animate,
                    }
                })
            } else {
                Panel::synced(title, lines, 0, 0.)
            };
            let follow = lyrics.has_timing().then(|| lang.follow_lyrics());
            panel.scrollable(&lyrics.reader, Msg::ReadLyrics, follow)
        }
        Status::Idle | Status::Loading(_) => {
            let loading = EmptyState::message(lang.finding_lyrics()).icon(glyph::SPINNER);
            return Panel::status(title, loading)
                .track(name, artist)
                .view(scale);
        }
        Status::InvalidMetadata => {
            return Panel::status(title, EmptyState::message(lang.lyrics_metadata()))
                .track(name, artist)
                .view(scale);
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
    panel
        .track(name, artist)
        .source("Genius", Msg::OpenLyrics)
        .view(scale)
}
