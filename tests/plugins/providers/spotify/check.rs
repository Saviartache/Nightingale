use super::*;

#[test]
fn a_closed_account_is_announced_once_and_a_key_forgets_that() {
    let fresh = Marks::default();
    let (access, told) = verdict(false, true, false, fresh);
    assert_eq!(access, PlaybackAccess::Closed);
    assert!(told.told && !told.given);
    assert_eq!(
        verdict(false, true, false, told),
        (PlaybackAccess::Unknown, told)
    );
    assert_eq!(
        verdict(false, true, true, told),
        (PlaybackAccess::Closed, told)
    );
    let (access, open) = verdict(true, false, false, told);
    assert_eq!(access, PlaybackAccess::Open);
    assert!(open.given && !open.told);
    assert_eq!(
        verdict(false, false, true, open),
        (PlaybackAccess::Unknown, open)
    );
}

#[tokio::test]
async fn an_account_that_has_played_before_is_not_checked_again() {
    let (_spotify, api) = super::super::SpotifyProvider::connected_api();
    let user = api.user().unwrap();
    let marks = Marks {
        given: true,
        told: false,
    };
    user.catalog.lock().await.mark(marks).await.unwrap();
    let access = playback(api, false).await.unwrap();
    assert_eq!(access, PlaybackAccess::Unknown);
    assert!(!user.access.given());
}
