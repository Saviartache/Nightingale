use super::*;
use crate::app::fullscreen::QUEUE_ROW;
use crate::platform::MediaKey;
use uikit::Sizable;
use uikit::widget::{column, rich_text, span};
use uikit::widgets::{PhantomCard, divider};

pub(super) fn view(model: &Model) -> View<'_> {
    let queue = &model.player.queue;
    let len = queue.tracks.len();
    let range = model.fullscreen.range(len);
    let digits = len.max(1).ilog10() + 1;
    let index_width = (digits as f32 * 7.0).max(22.0);
    let rows = range.clone().filter_map(|rank| {
        queue
            .slot(rank)
            .map(|slot| entry(model, rank, slot, index_width))
    });
    let list = viewport::rows(model, &range, len, QUEUE_ROW, rows);
    let scroll = ScrollList::new(list)
        .id("fullscreen-queue")
        .compact()
        .outside(gap::SM);
    let header = row![
        rich_text([
            span::<(), _>(model.config.language.queue()),
            span(format!("  {} / {len}", queue.rank() + 1))
                .size(size::LEAD)
                .color(with_alpha(Color::WHITE, ink::SECONDARY)),
        ])
        .size(16)
        .wrapping(text::Wrapping::None),
        Space::new().width(Fill),
        tool(icons::PLAYLIST_REMOVE, Msg::Player(Player::Clear)),
    ]
    .align_y(Center)
    .padding([0.0, gap::SM])
    .spacing(gap::MD);
    let content = column![header, divider(), scroll].spacing(gap::XS);
    PhantomCard::new(content)
        .fill()
        .padding(gap::SM)
        .tint(with_alpha(NIGHT, 0.54))
        .into()
}

fn entry(model: &Model, rank: usize, slot: usize, index_width: f32) -> View<'_> {
    let queue = &model.player.queue;
    let track = &queue.tracks[slot];
    let current = slot == queue.index;
    let (tone, action, index) = if current {
        (
            LabelTone::Accent,
            Player::Key(MediaKey::Toggle),
            player::play_icon(model).view(icons::COMPACT, index_width),
        )
    } else {
        (
            LabelTone::Normal,
            Player::SelectQueued(slot),
            text((rank + 1).to_string())
                .size(size::BODY)
                .color(with_alpha(Color::WHITE, ink::TERTIARY))
                .width(index_width)
                .align_x(Center)
                .into(),
        )
    };
    let labels = column![
        label(&track.title, size::TITLE, tone),
        artist(model, track, size::BODY),
    ]
    .width(Fill);
    let duration = text(if track.duration_ms == 0 {
        "—".into()
    } else {
        time(track.duration_ms)
    })
    .font(font::MONO)
    .size(size::LEAD)
    .color(with_alpha(Color::WHITE, ink::SECONDARY));
    let content = row![index, cover(model, Some(track), 30.0), labels, duration]
        .spacing(gap::SM)
        .align_y(Center);
    let button = Button::new(content)
        .padding([0.0, gap::SM])
        .height(QUEUE_ROW - gap::XS)
        .width(Fill)
        .on_press(Msg::Player(action))
        .tab(current);
    container(button).height(QUEUE_ROW).into()
}
