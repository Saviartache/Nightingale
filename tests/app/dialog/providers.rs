use super::*;
use crate::app::{account, preferences};

#[tokio::test]
async fn login_masks_input_and_keeps_sign_in_and_help_on_the_frame() {
    let renderer = renderer().await;
    let (_temp, model) = model();
    let token = "test-value";
    let dialog = Dialog::Account("yandex", token.into());
    let login = content(&renderer, &model, &dialog);
    assert!(login.labels.is_empty());
    assert_eq!(login.fields.len(), 1);
    assert_eq!(login.fields[0].0.chars().count(), token.len());
    assert_ne!(login.fields[0].0, token);
    assert!(matches!(
        press_enter(&renderer, &model, &dialog).as_slice(),
        [Msg::Account(account::Action::SignIn)]
    ));
    assert!(matches!(
        frame_actions(&renderer, show(&model, &dialog, 0.0)).as_slice(),
        [
            Msg::Account(account::Action::SignIn),
            Msg::Account(account::Action::OAuth),
            Msg::Dialog(None)
        ]
    ));
}

#[cfg(feature = "yandex")]
#[tokio::test]
async fn stream_only_links_have_no_download_action() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.link = "https://music.yandex.ru/track/10994777".into();
    let form = content(&renderer, &model, &Dialog::Link);
    assert!(form.labels.is_empty());
    assert_eq!(form.fields[0].0, model.link);
    assert!(matches!(
        press_enter(&renderer, &model, &Dialog::Link).as_slice(),
        [Msg::Library(Library::Link(false))]
    ));
    assert!(matches!(
        frame_actions(&renderer, show(&model, &Dialog::Link, 0.0)).as_slice(),
        [Msg::Library(Library::Link(false)), Msg::Dialog(None)]
    ));
}

#[cfg(feature = "spotify")]
#[tokio::test]
async fn spotify_dialog_shows_only_the_optional_client_id_and_frame_actions() {
    let renderer = renderer().await;
    let (_temp, model) = model();
    for client_id in ["", "0123456789abcdef0123456789abcdef"] {
        let dialog = Dialog::Account("spotify", client_id.into());
        let login = content(&renderer, &model, &dialog);
        assert_eq!(login.fields.len(), 1);
        assert_eq!(login.fields[0].0, client_id);
        assert!(login.labels.is_empty(), "{:?}", login.labels);
        let field = login.fields[0].1;
        assert_eq!(field.center(), Rectangle::with_size(AREA).center());
        assert_eq!(field.width, 484.0);
        assert!(matches!(
            press_enter(&renderer, &model, &dialog).as_slice(),
            [Msg::Account(account::Action::SignIn)]
        ));
        assert!(matches!(
            frame_actions(&renderer, show(&model, &dialog, 0.0)).as_slice(),
            [
                Msg::Account(account::Action::SignIn),
                Msg::Account(account::Action::OAuth),
                Msg::Dialog(None)
            ]
        ));
    }
}

#[cfg(feature = "spotify")]
#[tokio::test]
async fn refusal_dialog_offers_only_what_can_help() {
    use crate::plugins::providers::Refusal;

    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.notice = Some((true, "Ошибка".into()));
    for language in crate::i18n::Language::ALL {
        model.config.language = language;
        let dialog = Dialog::Refused("spotify", Refusal::Account);
        assert!(matches!(
            frame_actions(&renderer, show(&model, &dialog, 0.0)).as_slice(),
            [
                Msg::Dialog(Some(Dialog::Account("spotify", _))),
                Msg::Account(account::Action::RefusalHelp("spotify")),
                Msg::Dialog(None)
            ]
        ));
        let dialog = Dialog::Refused("spotify", Refusal::Now);
        assert!(matches!(
            frame_actions(&renderer, show(&model, &dialog, 0.0)).as_slice(),
            [
                Msg::Account(account::Action::Replay),
                Msg::Account(account::Action::RefusalHelp("spotify")),
                Msg::Dialog(None)
            ]
        ));
    }
}

#[tokio::test]
async fn address_dialog_keeps_the_current_value_and_resets_only_from_the_frame() {
    use preferences::Action::ApplyBaseUrl;
    let renderer = renderer().await;
    let (_temp, model) = model();
    for service in model.providers.registered_remote() {
        let Some(default) = service.default_base_url() else {
            continue;
        };
        let current = "https://example.org";
        let dialog = Dialog::BaseUrl(service.id(), current.into());
        let body = content(&renderer, &model, &dialog);
        assert!(body.labels.is_empty());
        assert_eq!(body.fields[0].0, current);
        assert!(matches!(
            press_enter(&renderer, &model, &dialog).as_slice(),
            [Msg::Preference(ApplyBaseUrl)]
        ));
        let actions = frame_actions(&renderer, show(&model, &dialog, 0.0));
        assert!(matches!(
            actions.as_slice(),
            [Msg::Preference(ApplyBaseUrl), Msg::Input(Field::BaseUrl, address), Msg::Dialog(None)]
                if address == default
        ));
    }
}

#[tokio::test]
async fn dismissing_an_error_from_the_frame_keeps_the_input() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let dialog = Dialog::BaseUrl("hitmo", "invalid".into());
    let _ = model.show_dialog(Some(dialog.clone()));
    model.notice = Some((true, "Ошибка ввода".into()));
    let body = content(&renderer, &model, &dialog);
    assert!(body.labels.iter().any(|label| label == "Ошибка ввода"));
    assert!(!body.labels.contains(&glyph::CLOSE.to_string()));
    let actions = frame_actions(&renderer, show(&model, &dialog, 0.0));
    let dismiss = actions.into_iter().find(|msg| matches!(msg, Msg::Dismiss));
    let _ = model.update(dismiss.expect("missing frame dismiss action"));
    assert!(model.notice.is_none());
    assert!(matches!(model.dialog, Some(Dialog::BaseUrl(_, url)) if url == "invalid"));
}
