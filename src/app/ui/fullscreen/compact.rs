use super::*;
use uikit::widget::column;

const CONTROLS_WIDTH: f32 = 336.0;

pub(super) fn view<'a>(
    model: &'a Model,
    track: &'a Track,
    area: uikit::Size,
    slot: &Slot,
) -> View<'a> {
    let portrait = area.width <= area.height && area.height >= 400.0;
    let side = (area.width - 2.0 * gap::MD).min(area.height - 180.0);
    let split = portrait && side < CONTROLS_WIDTH;
    let labels = column![
        label(&track.title, size::TITLE, LabelTone::Normal),
        artist(model, track, size::LEAD),
    ]
    .width(Fill);
    let header = row![
        tool(glyph::CHEVRON_DOWN, Msg::Fullscreen),
        labels,
        split.then(|| player::volume(model, Scale::Regular)),
        effects_button(model, true),
    ]
    .spacing(gap::SM)
    .align_y(Center);
    let content = match notice(model) {
        Some(panel) => panel,
        None => {
            let controls = if split {
                container(player::controls(model, Scale::Regular))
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
        let album = model
            .artwork
            .get(track)
            .map(|handle| slot.view(handle, side));
        let body = column![
            container(header)
                .align_top(Fill)
                .padding(uikit::padding::top(gap::MD)),
            album,
            container(content)
                .align_bottom(Fill)
                .padding(uikit::padding::bottom(gap::MD)),
        ]
        .width(side)
        .height(Fill);
        return container(body).center_x(Fill).into();
    }
    let width = (area.width - CONTROLS_WIDTH - 3.0 * gap::MD).min(320.0);
    let cover = model
        .artwork
        .get(track)
        .filter(|_| model.notice.is_none() && width >= 44.0)
        .map(|handle| slot.view(handle, width.min(area.height - 2.0 * gap::SM)));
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
