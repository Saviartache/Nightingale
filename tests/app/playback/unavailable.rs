use super::*;
use crate::core::queue::Repeat;

#[tokio::test]
async fn autoplay_passes_unavailable_tracks_without_looping_or_recording_them() {
    let (_temp, mut model, _) = playing();
    model.player.queue.repeat = Repeat::All;
    model.config.auto_advance = true;
    let _next = model.audio(model.native.revision(), PlaybackEvent::Ended);
    for index in 1..=2 {
        assert_eq!(model.player.queue.current(), Some(&track(index)));
        let revision = model.player.revision;
        let _skip = model.resolved(revision, Err("not available".into()));
        assert!(model.player.starting());
        assert!(!model.player.recorded);
        assert_ne!(model.player.revision, revision);
        let _late = model.resolved(revision, Err("stale".into()));
        assert_eq!(model.player.queue.current(), Some(&track(index + 1)));
    }
    let _failed = model.resolved(model.player.revision, Err("offline".into()));
    assert!(!model.player.starting());
    assert_eq!(model.player.queue.current(), Some(&track(3)));
    assert_eq!(model.notice, Some((true, "offline".into())));
    assert!(model.db.history(0, 10).await.unwrap().is_empty());
}

#[tokio::test]
async fn manual_selection_and_repeat_one_do_not_skip_on_failure() {
    for manual in [true, false] {
        let (_temp, mut model, _) = playing();
        model.config.auto_advance = true;
        if !manual {
            model.player.queue.repeat = Repeat::One;
        }
        let _next = model.audio(model.native.revision(), PlaybackEvent::Ended);
        if manual {
            let _task = model.player_action(Player::SelectQueued(2));
        }
        let _failed = model.resolved(model.player.revision, Err("denied".into()));
        let selected = if manual { 2 } else { 0 };
        assert_eq!(model.player.queue.current(), Some(&track(selected)));
        assert!(!model.player.starting());
        assert_eq!(model.notice, Some((true, "denied".into())));
    }
}
