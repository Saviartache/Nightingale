use super::*;
use crate::downloads::DownloadEvent;
use futures::StreamExt;
use iced_runtime::{Action::Output, task::into_stream};

fn settings(storage: Storage) -> (Model, Task<Message>) {
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, startup) = Arc::new(boot).start().unwrap();
    model.catalog.page = Page::Settings;
    model.catalog.pending_page = None;
    (model, startup)
}

async fn apply(model: &mut Model, messages: impl IntoIterator<Item = Message>) {
    let mut tasks: Vec<_> = messages.into_iter().map(|msg| model.update(msg)).collect();
    while let Some(task) = tasks.pop() {
        if let Some(mut actions) = into_stream(task) {
            while let Some(action) = actions.next().await {
                if let Output(message) = action {
                    tasks.push(model.update(message));
                }
            }
        }
    }
}

#[tokio::test]
async fn language_switch_is_immediate_and_persists_alongside_plugin_changes() {
    use crate::i18n::Language::{En, Ru};

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let (mut model, _startup) = settings(storage.clone());
    model.catalog.query = "Музыка".into();
    let switch = |lang| Message::Preference(Action::Language(lang));
    assert_eq!(model.update(switch(Ru)).units(), 0);
    apply(
        &mut model,
        [switch(En), Message::Block(false), switch(Ru), switch(En)],
    )
    .await;
    assert_eq!(model.config.language, En);
    assert_eq!(model.catalog.query, "Музыка");
    assert!(matches!(model.catalog.page, Page::Settings));
    let (mut restored, _startup) = settings(storage.clone());
    assert_eq!(restored.config.language, En);
    assert!(!restored.config.block_ads);
    apply(&mut restored, [switch(Ru)]).await;
    assert_eq!(storage.config().unwrap().language, Ru);
}

#[tokio::test]
async fn provider_toggles_survive_restart_without_a_close_event() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    for enabled in [false, true] {
        let (mut model, _startup) = settings(storage.clone());
        assert_ne!(model.providers.find("direct").is_some(), enabled);
        model.config.restore_queue = false;
        apply(&mut model, [Message::Provider("direct", enabled)]).await;
        assert_eq!(model.providers.find("direct").is_some(), enabled);
    }
    let (restored, _startup) = settings(storage);
    assert!(restored.providers.find("direct").is_some());
}

#[cfg(feature = "hitmo")]
#[tokio::test]
async fn rapid_toggles_keep_the_last_choice_for_each_plugin() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    {
        let (mut model, _startup) = settings(storage.clone());
        apply(
            &mut model,
            [
                Message::Provider("direct", false),
                Message::Provider("hitmo", false),
                Message::Block(false),
                Message::Provider("direct", true),
            ],
        )
        .await;
    }
    let (restored, _startup) = settings(storage);
    assert!(restored.providers.find("direct").is_some());
    assert!(restored.providers.find("hitmo").is_none());
    assert!(!restored.config.block_ads);
}

#[tokio::test]
async fn closing_during_a_write_flushes_the_latest_plugin_state() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let (mut model, _startup) = settings(storage.clone());
    apply(
        &mut model,
        [
            Message::Block(false),
            Message::Provider("direct", false),
            Message::Close,
            Message::Download(Box::new(DownloadEvent::Stopped)),
        ],
    )
    .await;
    let saved = storage.config().unwrap();
    assert!(!saved.block_ads);
    assert!(saved.disabled_providers.contains("direct"));
    assert!(model.notice.is_none());
}

#[tokio::test]
async fn failed_plugin_write_is_reported_and_the_next_toggle_retries() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let (mut model, _startup) = settings(storage.clone());
    model.storage.root.push("missing");
    apply(&mut model, [Message::Provider("direct", false)]).await;
    assert!(matches!(model.notice, Some((true, _))));
    let unchanged = storage.config().unwrap();
    assert!(!unchanged.disabled_providers.contains("direct"));

    model.storage = storage;
    apply(&mut model, [Message::Block(false)]).await;
    let saved = model.storage.config().unwrap();
    assert!(!saved.block_ads);
    assert!(saved.disabled_providers.contains("direct"));
}
