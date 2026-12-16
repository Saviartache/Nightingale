use super::*;
use crate::app::updates::{Action, State};
use uikit::widget::column;

pub(super) fn view(model: &Model) -> View<'static> {
    let lang = model.config.language;
    let version = section(concat!("Nightingale v", env!("CARGO_PKG_VERSION")));
    let toggle = Toggle::new(model.config.check_updates)
        .label(lang.check_updates())
        .on_toggle(|on| Msg::Updates(Action::Automatic(on)));
    let status = match &model.updates {
        State::Idle => muted(lang.update_source()),
        State::Checking(_) => muted(lang.checking()),
        State::Current => muted(lang.update_current()),
        State::Available(release) => {
            muted(format!("{} v{}", lang.update_available(), release.version))
        }
        State::Downloading(_) => muted(lang.update_downloading()),
        State::Restarting => muted(lang.update_restarting()),
        State::Failed(error) => muted(error.message(lang)),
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
