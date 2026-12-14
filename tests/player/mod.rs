use crate::core::Track;
use crate::player::{Queue, Repeat};
use std::collections::BTreeSet;

fn queue(size: usize, index: usize) -> Queue {
    Queue::restore(
        (0..size)
            .map(|i| Track {
                id: i.to_string(),
                ..Track::default()
            })
            .collect(),
        index,
    )
}

#[test]
fn empty_queue_handles_navigation_and_oversized_saved_index() {
    let mut list = queue(0, usize::MAX);
    list.toggle_shuffle();
    list.cycle_repeat();
    assert!(!list.advance(true));
    assert!(!list.previous());
    assert!(!list.select(0));
    list.push(Track::default());
    assert!(list.advance(true));
    list.remove(0);
    assert!(list.current().is_none());
    assert_eq!(list.index, 0);
}

#[test]
fn repeat_one_affects_natural_end_only() {
    let mut list = queue(3, usize::MAX);
    assert_eq!(list.index, 2);
    assert!(!list.advance(true));
    list.cycle_repeat();
    assert!(list.advance(true));
    assert_eq!(list.index, 0);
    assert!(list.previous());
    assert_eq!(list.index, 2);
    list.cycle_repeat();
    assert!(list.previous());
    assert!(list.advance(true));
    assert_eq!(list.index, 1);
    assert!(list.advance(false));
    assert_eq!(list.index, 2);
    list.cycle_repeat();
    assert_eq!(list.repeat, Repeat::Off);
}

#[test]
fn shuffle_visits_every_track_once_and_reverses() {
    let mut list = queue(32, 13);
    list.toggle_shuffle();
    assert_eq!(list.index, 13);
    let mut visited = vec![list.index];
    while list.advance(true) {
        visited.push(list.index);
        assert!(visited.len() <= 32);
    }
    assert_eq!(visited.iter().collect::<BTreeSet<_>>().len(), 32);
    for &index in visited[..31].iter().rev() {
        assert!(list.previous());
        assert_eq!(list.index, index);
    }
    assert!(!list.previous());
}

#[test]
fn removing_previous_tracks_keeps_active_track() {
    let mut list = queue(6, 2);
    list.remove(1);
    assert_eq!(list.current().unwrap().id, "2");
    list.toggle_shuffle();
    let removed = list.index;
    assert!(list.advance(true));
    let playing = list.current().unwrap().id.clone();
    list.remove(removed);
    assert_eq!(list.current().unwrap().id, playing);
    assert!(!list.previous());
}
