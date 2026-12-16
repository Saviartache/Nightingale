use super::*;
use crate::app::fullscreen::{QUEUE_ID, QUEUE_ROW};
use uikit::widgets::media::queue::{Style, overlay};

pub(super) fn view(model: &Model) -> View<'_> {
    let queue = &model.player.queue;
    let len = queue.tracks.len();
    let range = model.fullscreen.range(len);
    let rows = range.clone().filter_map(|rank| {
        let slot = queue.slot(rank)?;
        let style = Style::Overlay {
            count: len,
            artwork: model.artwork.thumbnail(&queue.tracks[slot]),
        };
        Some(player::queued(model, rank, slot, style))
    });
    overlay(
        model.config.language.queue(),
        queue.rank(),
        len,
        Msg::Player(Player::Clear),
        QUEUE_ID,
        viewport::rows(model, &range, len, QUEUE_ROW, rows),
    )
}
