use super::*;
use iced::widget::column;

const CONTROLS_WIDTH: f32 = 336.0;

pub(super) fn view<'a>(model: &'a Model, track: &'a Track, area: iced::Size) -> View<'a> {
    let panel = model.fullscreen.panel;
    let show_media = panel == Panel::Artwork;
    #[cfg(feature = "youtube")]
    let show_media = show_media || model.fullscreen.video.enabled();
    let media = (show_media && model.notice.is_none()).then(|| {
        let width = (area.width - CONTROLS_WIDTH - 3.0 * gap::MD).clamp(0.0, 320.0);
        container(super::media(model, track))
            .width(width)
            .height(Fill)
    });
    let labels = column![
        label(&track.title, size::TITLE, LabelTone::Normal),
        label(artist(model, track), size::LEAD, LabelTone::Muted),
    ]
    .width(Fill);
    let header = row![
        tool(glyph::CHEVRON_DOWN, Msg::Fullscreen),
        labels,
        tabs(model, true),
    ]
    .spacing(gap::SM)
    .align_y(Center);
    let content = match &model.notice {
        Some((failed, message)) => notice(*failed, message),
        None => match panel {
            Panel::Queue => panels::queue(model, true),
            Panel::Lyrics => panels::lyrics(model, true),
            Panel::Artwork => column![player::compact_controls(model), player::timeline(model)]
                .spacing(gap::MD)
                .into(),
        },
    };
    let body = column![header, container(content).center_y(Fill)]
        .spacing(gap::SM)
        .width(Fill);
    row![media, body]
        .padding([gap::SM, gap::MD])
        .spacing(gap::MD)
        .height(Fill)
        .width(Fill)
        .into()
}
