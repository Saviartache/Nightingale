use super::*;
use crate::app::Bootstrap;
use crate::storage::Storage;
use futures::StreamExt;
use iced_runtime::{Action::Output, task::into_stream};

fn player() -> (tempfile::TempDir, Model) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (model, _) = Arc::new(boot).start().unwrap();
    (temp, model)
}

#[tokio::test]
async fn disabling_automatic_checks_persists_but_manual_checks_still_work() {
    let (_temp, mut model) = player();
    let save = model.update(Message::Updates(Action::Automatic(false)));
    let Some(Output(Message::ConfigSaved(result))) = into_stream(save).unwrap().next().await else {
        panic!("missing config save");
    };
    result.unwrap();
    assert!(!model.storage.config().unwrap().check_updates);
    assert_eq!(model.startup_check().units(), 0);
    assert_eq!(model.update_release(Action::Check).units(), 1);
    assert_eq!(model.update_release(Action::Check).units(), 0);
    let _ = model.update_release(Action::Checked(Ok(None)));
    assert!(matches!(model.updates, State::Current));
    assert!(model.dialog.is_none());
}

#[tokio::test]
async fn startup_offers_once_and_install_needs_an_explicit_confirmation() {
    let (_temp, mut model) = player();
    assert_eq!(model.startup_check().units(), 1);
    assert_eq!(model.startup_check().units(), 0);
    let _ = model.update_release(Action::Checked(Ok(Some(Release::fixture()))));
    assert!(matches!(model.dialog, Some(Dialog::Update(_))));
    let _ = model.update(Message::Escape);
    assert!(matches!(model.updates, State::Available(_)));
    assert_eq!(model.update_release(Action::Install).units(), 0);
    let _ = model.update(Message::Dialog(Some(Dialog::Update("0.10.0".into()))));
    assert_eq!(model.update_release(Action::Install).units(), 1);
    assert_eq!(model.update_release(Action::Install).units(), 0);
    assert_eq!(model.update_release(Action::Check).units(), 0);
    let _ = model.update_release(Action::Downloaded(Err(Error::Integrity)));
    assert!(matches!(model.updates, State::Failed(Error::Integrity)));
    assert!(matches!(model.notice, Some((true, _))));
    assert!(!model.saving.closing);
    assert_eq!(model.update_release(Action::Check).units(), 1);
}

#[tokio::test]
async fn startup_does_not_replace_an_open_dialog_or_interrupt_on_network_failure() {
    let (_temp, mut model) = player();
    model.dialog = Some(Dialog::Link);
    let _ = model.startup_check();
    let _ = model.update_release(Action::Checked(Err(Error::Network)));
    assert!(matches!(model.updates, State::Failed(Error::Network)));
    assert!(model.notice.is_none());
    let _ = model.update_release(Action::Check);
    let _ = model.update_release(Action::Checked(Ok(Some(Release::fixture()))));
    assert!(matches!(model.dialog, Some(Dialog::Link)));
    assert!(matches!(model.updates, State::Available(_)));
}

#[tokio::test]
async fn restart_waits_for_shutdown_and_discards_the_update_on_save_error() {
    let (temp, mut model) = player();
    let target = temp.path().join("player");
    let update = Prepared::fixture(target.clone()).await;
    let _ = model.startup_check();
    let _ = model.update_release(Action::Checked(Ok(Some(Release::fixture()))));
    let _ = model.update_release(Action::Install);
    model.saving.stopped = true;
    let save = model.save_config();
    let action = Action::Downloaded(Ok(Arc::new(update)));
    assert_eq!(model.update(Message::Updates(action)).units(), 0);
    assert!(model.saving.closing);
    assert!(matches!(model.updates, State::Restarting));
    assert!(model.saving.install.is_some());
    let Some(Output(saved)) = into_stream(save).unwrap().next().await else {
        panic!("missing pending save");
    };
    let finish = model.update(saved);
    assert_eq!(finish.units(), 1);
    drop(finish);
    let _ = model.update(Message::Exit(Err("save failed".into())));
    assert_eq!(std::fs::read(target).unwrap(), b"old");
    assert!(!model.saving.closing && !model.saving.stopped);
    assert!(model.saving.install.is_none());
    assert_eq!(model.notice, Some((true, "save failed".into())));
    assert_eq!(model.restart().units(), 0);
}

#[tokio::test]
async fn normal_shutdown_cancels_the_check_even_if_the_final_save_fails() {
    let (_temp, mut model) = player();
    model.saving.stopped = true;
    let _ = model.startup_check();
    let _ = model.close(false);
    let _ = model.update(Message::Exit(Err("save failed".into())));
    assert_eq!(model.update_release(Action::Check).units(), 1);
}
