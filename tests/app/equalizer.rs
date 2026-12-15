use super::*;
use crate::app::{Bootstrap, Player};
use crate::core::equalizer::Curve;
use crate::plugins::providers::DirectProvider;
use crate::storage::Storage;
use std::sync::Arc;

#[tokio::test]
async fn editing_preserves_mute_position_and_fullscreen_until_the_second_escape() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _startup) = Arc::new(boot).start().unwrap();
    let track = DirectProvider::track("https://example.org/song.wav").unwrap();
    model.player.queue.push(track);
    model.player.active = true;
    model.player.playing = true;
    model.player.position = 12_345;
    let volume = model.config.volume;
    let revision = model.native.revision();
    let _ = model.update(Message::Fullscreen);
    let _ = model.update(Message::Player(Player::Mute));
    let edit = Message::Equalizer;
    let _ = model.update(edit(Action::Toggle));
    assert!(!model.config.equalizer.enabled);
    let _ = model.update(edit(Action::Select(Preset::Jazz)));
    let _ = model.update(edit(Action::Bypass));
    assert_eq!(model.config.equalizer.output(), Curve::default());
    let _ = model.update(edit(Action::Bypass));
    assert_ne!(model.config.equalizer.output(), Curve::default());
    let _ = model.update(Message::Escape);
    assert!(model.equalizer_focus.is_none());
    assert!(model.fullscreen.open());
    assert_eq!(model.config.volume, 0.0);
    let _ = model.update(Message::Player(Player::Mute));
    assert_eq!(model.config.volume, volume);
    let _ = model.update(Message::Escape);
    assert!(!model.fullscreen.open());
    assert_eq!(model.native.revision(), revision);
    assert_eq!(model.player.position, 12_345);
    assert!(model.player.playing && !model.player.starting());
}

#[test]
fn keyboard_adjustments_follow_selection_and_can_restore_automatic_gain() {
    let mut eq = Equalizer::default();
    let mut focus = 0;
    apply(&mut eq, &mut focus, Action::Cycle(false), None);
    assert_eq!(eq.preset, Preset::Speech);
    apply(&mut eq, &mut focus, Action::Cycle(true), None);
    assert_eq!(eq.preset, Preset::Flat);
    apply(&mut eq, &mut focus, Action::Gain(1, 5), None);
    apply(&mut eq, &mut focus, Action::Adjust(1), None);
    apply(&mut eq, &mut focus, Action::Focus(20), None);
    assert_eq!(focus, PREAMP);
    apply(&mut eq, &mut focus, Action::Adjust(-1), None);
    assert_eq!(eq.output().gains[1], 6);
    assert_eq!(eq.output().preamp, Some(-7));
    apply(&mut eq, &mut focus, Action::Auto(true), None);
    assert_eq!(eq.output().level(None), -6);
}
