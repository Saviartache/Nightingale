use super::*;
use crate::app::{Bootstrap, Field, Page};
use crate::plugins::providers::{DirectProvider, YandexMusicProvider};
use crate::storage::Storage;
use std::sync::Arc;

fn isolated() -> (tempfile::TempDir, Model, Task<Message>) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (model, startup) = Arc::new(boot).start().unwrap();
    (temp, model, startup)
}

async fn finish_store(model: &mut Model, task: Task<Message>) {
    use futures::StreamExt;
    use iced_runtime::{Action::Output, task::into_stream};

    let mut actions = into_stream(task).unwrap();
    while let Some(action) = actions.next().await {
        if let Output(Message::Account(action @ Action::Stored(..))) = action {
            assert!(matches!(action, Action::Stored(_, _, Ok(()))));
            let _ = model.account(action);
            return;
        }
    }
    panic!("missing session operation");
}

#[tokio::test]
async fn startup_revalidates_saved_accounts_and_cancel_removes_the_encrypted_record() {
    let (_temp, mut model, _startup) = isolated();
    let (provider, confirm) = YandexMusicProvider::with_test_login();
    model.providers = Default::default();
    model.providers.register(provider).unwrap();
    model
        .providers
        .apply_disabled(&model.config.disabled_providers);
    model.catalog.page = Page::Settings;
    let storage = model.storage.clone();
    let grant = AccountGrant::testing(&storage, "yandex");
    model.login.grants.insert("yandex", grant);
    let _ = model.set_provider("yandex", true);
    let _ = model.update(Message::Input(Field::Token, "test-input".into()));
    let _request = model.account(Action::SignIn);
    confirm();
    let task = model.account(Action::Checked("yandex", model.login.revision, Ok(())));
    finish_store(&mut model, task).await;
    assert_eq!(
        crate::storage::accounts::available(&storage).unwrap(),
        ["yandex"]
    );
    assert!(model.providers.find("yandex").is_some());
    storage.save_config(&model.config).unwrap();

    let boot = Bootstrap::isolated(storage.clone()).unwrap();
    let (mut restart, _pending) = Arc::new(boot).start().unwrap();
    assert!(restart.login.restoring("yandex"));
    assert!(restart.providers.find("yandex").is_none());
    let revision = restart.login.revision;
    let task = restart.account(Action::Cancel("yandex", revision));
    finish_store(&mut restart, task).await;
    let _ = restart.account(Action::Checked("yandex", revision, Ok(())));
    assert!(restart.providers.find("yandex").is_none());
    assert!(restart.config.disabled_providers.contains("yandex"));
    assert!(
        crate::storage::accounts::available(&storage)
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn yandex_stays_disabled_on_startup_cancel_and_failed_login() {
    let (_temp, mut model, _startup) = isolated();
    let disabled = |model: &Model| {
        assert!(model.config.disabled_providers.contains("yandex"));
        assert!(model.providers.find("yandex").is_none());
        assert!(!model.providers.remote().any(|p| p.id() == "yandex"));
    };
    disabled(&model);
    let enable = Message::Provider("yandex", true);
    let _ = model.update(enable.clone());
    assert!(matches!(model.dialog, Some(Dialog::Account("yandex", _))));
    let _ = model.update(Message::Escape);
    disabled(&model);

    let _ = model.update(enable.clone());
    let _ = model.update(Message::Input(Field::Token, "fake-for-test".into()));
    let _task = model.update(Message::Account(Action::SignIn));
    let _ = model.update(enable);
    assert!(model.dialog.is_none());
    disabled(&model);
    let failed = Action::Checked("yandex", model.login.revision, Err("отказ".into()));
    let _ = model.update(Message::Account(failed));
    assert_eq!(model.notice, Some((true, "отказ".into())));
    disabled(&model);
}

#[tokio::test]
async fn login_input_is_scoped_to_the_dialog_and_discarded_on_submit_or_escape() {
    let (_temp, mut model, _startup) = isolated();
    let token = "fake-access-for-test";
    let input = Message::Input(Field::Token, token.into());
    assert!(!format!("{input:?}").contains(token));
    let _ = model.update(input.clone());
    assert!(model.dialog.is_none());
    for submit in [false, true] {
        let dialog = Dialog::Account("yandex", String::new());
        let _ = model.update(Message::Dialog(Some(dialog)));
        let _ = model.update(input.clone());
        assert!(matches!(&model.dialog, Some(Dialog::Account(_, t)) if t == token));
        if submit {
            let task = model.update(Message::Account(Action::SignIn));
            assert_eq!(task.units(), 1);
            assert_eq!(model.update(Message::Account(Action::SignIn)).units(), 0);
        } else {
            let _ = model.update(Message::Escape);
        }
        assert!(model.dialog.is_none());
        assert!(model.catalog.query.is_empty() && model.link.is_empty());
        assert!(
            !serde_json::to_string(&model.config)
                .unwrap()
                .contains(token)
        );
        assert!(!format!("{:?}", model.notice).contains(token));
    }
}

#[tokio::test]
async fn disabling_the_provider_invalidates_pending_sign_in_across_registry_clones() {
    let (_temp, mut model, _startup) = isolated();
    let worker = model.providers.clone();
    let account = worker
        .registered_service("yandex")
        .unwrap()
        .account()
        .unwrap();
    let login = account.sign_in("fake-for-test".into());
    let _ = model.set_provider("yandex", false);
    let _ = model.set_provider("yandex", true);
    assert_eq!(login.await.unwrap_err(), "Вход отменён");
    assert!(!account.signed_in());
    let _ = model.update(Message::Account(Action::Checked("yandex", 0, Ok(()))));
    assert!(
        !model
            .notice
            .is_some_and(|(_, text)| text.contains("вход выполнен"))
    );
}

#[tokio::test]
async fn stale_login_errors_cannot_overwrite_the_next_attempt() {
    let (_temp, mut model, _startup) = isolated();
    let submit = |model: &mut Model| {
        model.dialog = Some(Dialog::Account("yandex", "fake-for-test".into()));
        model.update(Message::Account(Action::SignIn))
    };
    let _first = submit(&mut model);
    let first = model.login.revision;
    assert!(model.login.pending("yandex"));
    let _ = model.set_provider("yandex", false);
    assert!(!model.login.pending("yandex"));
    let _ = model.set_provider("yandex", true);
    let _second = submit(&mut model);
    let notice = model.notice.clone();
    let failure = |id| Message::Account(Action::Checked("yandex", id, Err("отменено".into())));
    let _ = model.update(failure(first));
    assert_eq!(model.notice, notice);
    assert!(model.login.pending("yandex"));
    let _ = model.update(failure(model.login.revision));
    assert!(!model.login.pending("yandex"));
    assert_eq!(model.notice, Some((true, "отменено".into())));
}

fn sign_in(model: &mut Model, confirm: &impl Fn()) {
    let _ = model.update(Message::Provider("yandex", true));
    let _ = model.update(Message::Input(Field::Token, "fake-for-test".into()));
    let _task = model.update(Message::Account(Action::SignIn));
    confirm();
    assert!(model.providers.find("yandex").is_none());
    let toggle = Message::Provider("direct", model.providers.is_disabled("direct"));
    let _ = model.update(toggle);
    let checked = Action::Checked("yandex", model.login.revision, Ok(()));
    let _ = model.update(Message::Account(checked));
    assert!(!model.config.disabled_providers.contains("yandex"));
    assert!(model.providers.find("yandex").is_some());
}

#[tokio::test]
async fn sign_out_stops_the_stream_but_preserves_the_queue_and_local_playback() {
    let (_temp, mut model, _startup) = isolated();
    let (provider, confirm) = YandexMusicProvider::with_test_login();
    model.providers = Default::default();
    model.providers.register(provider).unwrap();
    model.providers.register(DirectProvider).unwrap();
    model
        .providers
        .apply_disabled(&model.config.disabled_providers);
    sign_in(&mut model, &confirm);
    let provider = model.providers.get("yandex").unwrap();
    let url = reqwest::Url::parse("https://music.yandex.ru/track/10994777").unwrap();
    let track = provider.track_link(&url).unwrap().unwrap();
    model.player.queue.tracks.push(track.clone());
    model.player.position = 10_000;
    model.player.active = true;
    model.player.streaming = true;
    model.catalog.page = Page::Settings;
    model.catalog.pending_page = Some(Page::Service("yandex"));
    let logout = Message::Account(Action::SignOut("yandex"));
    let _ = model.update(logout.clone());
    assert!(model.config.disabled_providers.contains("yandex"));
    assert!(model.providers.find("yandex").is_none());
    assert!(model.catalog.pending_page.is_none());
    assert!(!model.providers.can_stream(&track));
    assert!(!model.player.active);
    assert_eq!(model.player.queue.current(), Some(&track));
    assert_eq!(model.player.position, 10_000);

    sign_in(&mut model, &confirm);
    model.player.queue.tracks[0].local_path = Some("music/track.mp3".into());
    model.player.active = true;
    model.player.playing = true;
    let _ = model.update(logout);
    assert!(model.config.disabled_providers.contains("yandex"));
    let _ = model.update(Message::Provider("yandex", true));
    assert!(matches!(model.dialog, Some(Dialog::Account("yandex", _))));
    assert!(model.player.active && model.player.playing);
}
