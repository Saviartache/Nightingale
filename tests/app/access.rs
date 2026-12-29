use super::*;
use crate::app::Bootstrap;
use crate::plugins::providers::SpotifyProvider;
use crate::storage::Storage;
use std::sync::Arc;

fn signed_in() -> (tempfile::TempDir, Model) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _startup) = Arc::new(boot).start().unwrap();
    let (provider, confirm) = SpotifyProvider::with_test_login();
    model.providers = Default::default();
    model.providers.register(provider).unwrap();
    confirm();
    (temp, model)
}

#[tokio::test]
async fn an_early_check_speaks_only_about_a_closed_account() {
    let (_temp, mut model) = signed_in();
    for result in [
        Ok(PlaybackAccess::Unknown),
        Ok(PlaybackAccess::Open),
        Err("offline".into()),
    ] {
        let _ = model.playback_checked("spotify", false, result);
        assert!(model.dialog.is_none() && model.notice.is_none());
    }
    let _ = model.playback_checked("spotify", false, Ok(PlaybackAccess::Closed));
    let expected = Dialog::Refused("spotify", Refusal::Account);
    assert!(matches!(
        (&model.dialog, expected),
        (Some(Dialog::Refused(a, b)), Dialog::Refused(c, d)) if *a == c && *b == d
    ));
    let account = model.providers.find("spotify").unwrap().account().unwrap();
    assert!(account.signed_in());
}

#[tokio::test]
async fn a_requested_check_runs_once_at_a_time_and_always_answers() {
    let (_temp, mut model) = signed_in();
    let _check = model.check_playback("spotify", true);
    assert!(model.login.checking("spotify"));
    assert_eq!(model.check_playback("spotify", true).units(), 0);
    for (result, failed) in [
        (Ok(PlaybackAccess::Open), false),
        (Ok(PlaybackAccess::Unknown), true),
        (Err("offline".into()), true),
    ] {
        model.notice = None;
        let _ = model.playback_checked("spotify", true, result);
        assert!(!model.login.checking("spotify"));
        assert_eq!(model.notice.as_ref().map(|n| n.0), Some(failed));
    }
}
