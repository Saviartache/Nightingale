use super::*;
use crate::app::obs::URL;
use uikit::widgets::column;

pub(super) fn view(model: &Model) -> View<'static> {
    let lang = model.config.language;
    let toggle = Toggle::new(model.config.obs_enabled)
        .label(lang.obs_server())
        .on_toggle(|on| Msg::Preference(Action::Obs(on)));
    let header = row![Label::title(lang.obs_widget()).width(Fill), toggle].align_y(Center);
    let content = column![header].spacing(gap::SM);
    if model.obs.running() {
        return content
            .push(Label::muted(lang.obs_source()))
            .push(links(lang))
            .into();
    }
    if model.obs.failed() {
        let retry = Button::secondary(lang.obs_retry())
            .hug()
            .on_press(Msg::Preference(Action::Obs(true)));
        return content
            .push(row![Label::muted(lang.obs_failed()).width(Fill), retry].align_y(Center))
            .into();
    }
    let hint = if model.config.obs_enabled {
        lang.obs_starting()
    } else {
        lang.obs_hint()
    };
    content.push(Label::muted(hint)).into()
}

fn links(lang: Language) -> View<'static> {
    row![
        Label::lead(URL).mono().width(Fill),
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
