use super::*;
use crate::app::obs::URL;
use uikit::widget::column;

pub(super) fn view(model: &Model) -> View<'static> {
    let lang = model.config.language;
    let toggle = Toggle::new(model.config.obs_enabled)
        .label(lang.obs_server())
        .on_toggle(|on| Msg::Preference(Action::Obs(on)));
    let header = row![section(lang.obs_widget()), toggle].align_y(Center);
    let content = column![header].spacing(gap::SM);
    if model.obs.running() {
        return content
            .push(muted(lang.obs_source()))
            .push(links(lang))
            .into();
    }
    if model.obs.failed() {
        let retry = Button::secondary(lang.obs_retry())
            .hug()
            .on_press(Msg::Preference(Action::Obs(true)));
        return content
            .push(row![muted(lang.obs_failed()).width(Fill), retry].align_y(Center))
            .into();
    }
    let hint = if model.config.obs_enabled {
        lang.obs_starting()
    } else {
        lang.obs_hint()
    };
    content.push(muted(hint)).into()
}

fn links(lang: Language) -> View<'static> {
    row![
        text(URL).font(font::MONO).size(size::LEAD).width(Fill),
        Button::secondary(lang.obs_copy())
            .hug()
            .on_press(Msg::Preference(Action::CopyObsUrl)),
        Button::primary(lang.obs_editor())
            .hug()
            .on_press(Msg::Preference(Action::OpenObsEditor)),
    ]
    .align_y(Center)
    .spacing(gap::SM)
    .into()
}
