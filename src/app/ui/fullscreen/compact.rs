use super::*;
use iced::widget::column;

const CONTROLS_WIDTH: f32 = 336.0;

pub(super) fn view<'a>(model: &'a Model, track: &'a Track, area: iced::Size) -> View<'a> {
    let portrait = area.width <= area.height && area.height >= 400.0;
    let side = (area.width - 2.0 * gap::MD).min(area.height - 180.0);
    let split = portrait && side < CONTROLS_WIDTH;
    let labels = column![
        label(&track.title, size::TITLE, LabelTone::Normal),
        label(artist(model, track), size::LEAD, LabelTone::Muted),
    ]
    .width(Fill);
    let header = row![
        tool(glyph::CHEVRON_DOWN, Msg::Fullscreen),
        labels,
        split.then(|| player::volume(model, false)),
    ]
    .spacing(gap::SM)
    .align_y(Center);
    let content = match &model.notice {
        Some((failed, message)) => notice(*failed, message),
        None => {
            let controls = if split {
                container(player::controls(model, false))
                    .center_x(Fill)
                    .into()
            } else {
                player::compact_controls(model)
            };
            column![controls, player::timeline(model)]
                .spacing(gap::MD)
                .into()
        }
    };
    if portrait {
        let album = artwork(model, track, side, true);
        let body = column![
            container(header).center_y(Fill),
            album,
            container(content).center_y(Fill),
        ]
        .width(side)
        .height(Fill);
        return container(body).center_x(Fill).into();
    }
    let width = (area.width - CONTROLS_WIDTH - 3.0 * gap::MD).min(320.0);
    let cover = (model.notice.is_none() && width >= 44.0)
        .then(|| artwork(model, track, width.min(area.height - 2.0 * gap::SM), true));
    let body = column![header, container(content).center_y(Fill)]
        .spacing(gap::SM)
        .width(Fill);
    row![cover, body]
        .align_y(Center)
        .padding([gap::SM, gap::MD])
        .spacing(gap::MD)
        .height(Fill)
        .width(Fill)
        .into()
}
