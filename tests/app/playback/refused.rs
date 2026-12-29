use super::*;
use crate::app::Dialog;
use crate::app::account::Action;
use crate::plugins::providers::{ProviderAccount, Refusal};
use crate::storage::AccountGrant;

struct Closed(Refusal);

impl ProviderAccount for Closed {
    fn remember(&self, _: AccountGrant) -> Call<'static, ()> {
        Box::pin(async { Ok(()) })
    }

    fn restore(&self, _: AccountGrant) -> Call<'static, ()> {
        Box::pin(async { Ok(()) })
    }

    fn signed_in(&self) -> bool {
        true
    }

    fn open_oauth(&self) -> Call<'static, ()> {
        Box::pin(async { Ok(()) })
    }

    fn sign_in(&self, _: String) -> Call<'static, ()> {
        Box::pin(async { Ok(()) })
    }

    fn sign_out(&self) {}

    fn refusal(&self, track: &Track) -> Option<Refusal> {
        (track.source_id == "1").then_some(self.0)
    }
}

impl MusicProvider for Closed {
    fn account(&self) -> Option<&dyn ProviderAccount> {
        Some(self)
    }

    fn id(&self) -> &'static str {
        "closed"
    }

    fn name(&self) -> &'static str {
        "Closed"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            playback: true,
            ..Default::default()
        }
    }

    fn play(&self, track: Track) -> Call<'_, PlaybackSource> {
        Box::pin(async move { Ok(stream(&track)) })
    }
}

fn refusing(refusal: Refusal, index: usize) -> (tempfile::TempDir, Model) {
    let (temp, mut model, _) = playing();
    model.providers.register(Closed(refusal)).unwrap();
    let tracks = (0..4).map(|i| Track {
        provider: "closed".into(),
        ..track(i)
    });
    model.player.queue = Queue::restore(tracks.collect(), index);
    model.player.streaming = true;
    model.player.auto_skips = 2;
    model.player.position = 17_000;
    model.config.auto_advance = true;
    (temp, model)
}

fn fail(model: &mut Model) {
    let revision = model.native.revision();
    let _task = model.audio(revision, PlaybackEvent::Failed("refused".into()));
}

#[tokio::test]
async fn a_refusal_keeps_the_track_and_position_without_retrying_or_skipping() {
    for refusal in [Refusal::Account, Refusal::Now] {
        let (_temp, mut model) = refusing(refusal, 1);
        fail(&mut model);
        assert!(!model.player.active && !model.player.starting());
        assert!(model.player.retrying().is_none());
        assert_eq!(model.player.position, 17_000);
        assert_eq!(model.player.queue.index, 1);
        assert!(matches!(model.dialog, Some(Dialog::Refused("closed", r)) if r == refusal));
        assert!(matches!(model.notice, Some((true, _))));
        let _task = model.update(Message::Account(Action::Replay));
        assert!(model.dialog.is_none() && model.notice.is_none());
        assert!(model.player.starting());
        assert_eq!(model.player.position, 17_000);
    }
}

#[tokio::test]
async fn a_refusal_never_replaces_an_open_dialog() {
    let (_temp, mut model) = refusing(Refusal::Account, 1);
    model.dialog = Some(Dialog::Playlist);
    fail(&mut model);
    assert!(matches!(model.dialog, Some(Dialog::Playlist)));
    assert!(matches!(model.notice, Some((true, _))));
}

#[tokio::test]
async fn other_failures_and_local_copies_keep_the_usual_retries() {
    let (_temp, mut model) = refusing(Refusal::Account, 2);
    fail(&mut model);
    assert!(model.player.retrying().is_some() && model.dialog.is_none());
    let (_temp, mut model) = refusing(Refusal::Account, 1);
    model.player.streaming = false;
    fail(&mut model);
    assert!(model.player.retrying().is_some() && model.dialog.is_none());
}
