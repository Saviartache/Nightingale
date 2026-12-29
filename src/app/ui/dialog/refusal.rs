use super::*;
use crate::app::account::Action;
use crate::plugins::providers::Refusal;

pub(super) fn view<'a>(model: &'a Model, id: &'static str, refusal: Refusal) -> Modal<'a, Msg> {
    let lang = model.config.language;
    let service = model.providers.registered_service(id);
    let name = service.map_or(lang.service(), |p| lang.provider(p.name()));
    let help = Msg::Account(Action::RefusalHelp(id));
    match refusal {
        Refusal::Account => Modal::message(lang.refused_account_hint())
            .title(format!("{name} · {}", lang.refused_account()))
            .tone(Tone::Caution)
            .frame_action(
                lang.other_account(),
                Msg::Dialog(Some(Dialog::Account(id, String::new()))),
            )
            .frame_action(lang.learn_more(), help),
        Refusal::Now => Modal::message(lang.refused_now_hint())
            .title(format!("{name} · {}", lang.refused_now()))
            .tone(Tone::Caution)
            .frame_action(lang.try_again(), Msg::Account(Action::Replay))
            .frame_action(lang.learn_more(), help),
    }
}
