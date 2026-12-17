use super::*;
use crate::app::updates::{Action, State};
use uikit::widgets::column;

pub(super) fn view(model: &Model) -> View<'static> {
    let lang = model.config.language;
    let version = Label::title(concat!("Nightingale v", env!("CARGO_PKG_VERSION"))).width(Fill);
    let toggle = Toggle::new(model.config.check_updates)
        .label(lang.check_updates())
        .on_toggle(|on| Msg::Updates(Action::Automatic(on)));
    let status = match &model.updates {
        State::Idle => Label::muted(lang.update_source()),
        State::Checking(_) => Label::muted(lang.checking()),
        State::Current => Label::muted(lang.update_current()),
        State::Available(release) => {
            Label::muted(format!("{} v{}", lang.update_available(), release.version))
        }
        State::Downloading(_) => Label::muted(lang.update_downloading()),
        State::Restarting => Label::muted(lang.update_restarting()),
        State::Failed(error) => Label::muted(error.message(lang)),
    };
    let button = match &model.updates {
        State::Available(release) => Button::primary(lang.update_install())
            .on_press(Msg::Dialog(Some(Dialog::Update(release.version.clone())))),
        State::Idle | State::Current | State::Failed(_) => {
            Button::secondary(lang.update_check()).on_press(Msg::Updates(Action::Check))
        }
        State::Checking(_) => Button::secondary(lang.update_check()),
        State::Downloading(_) | State::Restarting => Button::secondary(lang.update_install()),
    };
    column![
        row![version, toggle].align_y(Center),
        row![status.width(Fill), button.hug()]
            .spacing(gap::SM)
            .align_y(Center),
    ]
    .spacing(gap::SM)
    .into()
}
