use crate::core::Track;
use crate::core::queue::{Queue, Repeat};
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
fn navigation_skips_unavailable_slots_in_play_order_without_spinning_on_repeat() {
    let mut list = queue(5, 2);
    assert!(list.restore_order(vec![4, 2, 1, 0, 3]));
    let available = |t: &Track| t.id == "0" || t.id == "4";
    assert_eq!(list.upcoming_where(true, available).unwrap().id, "0");
    assert!(list.step_where(true, true, available));
    assert_eq!((list.index, list.rank()), (0, 3));
    assert!(!list.step_where(true, false, available));
    list.repeat = Repeat::All;
    assert!(list.step_where(true, false, available));
    assert_eq!((list.index, list.rank()), (4, 0));
    assert!(list.step_where(false, false, available));
    assert!(!list.step_where(true, true, |_| false));
    assert_eq!((list.index, list.rank()), (0, 3));
    list.repeat = Repeat::One;
    assert_eq!(list.upcoming_where(true, available), list.current());
    assert!(list.upcoming_where(true, |_| false).is_none());
}

#[test]
fn inserting_a_mixed_source_next_and_clearing_respects_shuffle_and_repeat() {
    for shuffled in [false, true] {
        let mut list = queue(5, 2);
        if shuffled {
            assert!(list.restore_order(vec![4, 2, 1, 0, 3]));
        }
        list.repeat = Repeat::All;
        let old_next = list.upcoming(true).unwrap().clone();
        let next = Track {
            id: "direct:next".into(),
            provider: "direct".into(),
            ..Track::default()
        };
        list.insert_next(next.clone());
        assert_eq!(list.slot(list.rank()), Some(list.index));
        assert_eq!(list.current().unwrap().id, "2");
        assert_eq!(list.upcoming(true), Some(&next));
        assert!(list.advance(true));
        assert_eq!(list.current(), Some(&next));
        assert_eq!(list.upcoming(true), Some(&old_next));
        assert_eq!(list.slot(list.tracks.len()), None);
        list.clear();
        assert!(list.current().is_none());
        assert!(list.slot(0).is_none());
        assert!(!list.advance(true));
        assert_eq!(list.shuffle, shuffled);
        assert_eq!(list.repeat, Repeat::All);
        list.insert_next(next.clone());
        assert_eq!(list.current(), Some(&next));
        assert_eq!(list.rank(), 0);
    }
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

#[test]
fn preview_matches_the_next_transition_without_consuming_it() {
    assert!(queue(0, 0).upcoming(true).is_none());
    for shuffle in [false, true] {
        for repeat in [Repeat::Off, Repeat::One, Repeat::All] {
            let mut list = queue(7, 0);
            if shuffle {
                list.toggle_shuffle();
            }
            list.repeat = repeat;
            for ended in [true, false].into_iter().cycle().take(20) {
                let current = list.index;
                let next = list.upcoming(ended).map(|track| track.id.clone());
                assert_eq!(list.index, current);
                assert_eq!(list.advance(ended), next.is_some());
                if let Some(id) = next {
                    assert_eq!(list.current().unwrap().id, id);
                }
            }
        }
    }
}

#[test]
fn restoring_a_shuffle_keeps_both_directions_even_after_selection() {
    let mut list = queue(6, 3);
    assert!(list.restore_order(vec![1, 3, 5, 2, 0, 4]));
    assert_eq!(list.upcoming(true).unwrap().id, "5");
    assert!(list.select(0));
    assert!(list.previous());
    assert_eq!(list.index, 3);
    assert!(list.previous());
    assert_eq!(list.index, 1);
    assert!(!list.previous());
    assert!(list.advance(true));
    assert!(list.advance(true));
    assert_eq!(list.index, 0);
    assert!(list.select(1));
    assert!(list.previous());
    assert_eq!(list.index, 0);
    let order = list.shuffle_order().unwrap().to_vec();
    assert!(!list.restore_order(vec![0, 1, 2, 3, 4, 4]));
    assert!(!list.restore_order(vec![0, 1, 2, 3, 4, 6]));
    assert!(!list.restore_order(vec![1]));
    assert_eq!(list.shuffle_order().unwrap(), order);
}

#[test]
fn skipping_unplayed_shuffled_rows_does_not_grow_the_visible_queue() {
    let mut visible = Queue::default();
    visible.toggle_shuffle();
    visible.play_from(queue(12, 4), None, false);
    let mut visited = vec![visible.current().unwrap().id.clone()];
    while let Some(next) = visible.upcoming(false).cloned() {
        assert!(visible.advance(false));
        assert_eq!(visible.current(), Some(&next));
        visited.push(next.id);
        assert!(visited.len() <= 12);
    }
    assert_eq!(visited.iter().collect::<BTreeSet<_>>().len(), 12);
    assert_eq!(visible.tracks.len(), 1);
    visible.repeat = Repeat::All;
    assert!(visible.advance(true));
    assert_eq!(visible.current().unwrap().id, "4");
    assert!(visible.previous());
    assert_eq!(visible.current().unwrap().id, visited[11]);
    visible.toggle_shuffle();
    assert!(!visible.context.unwrap().list.shuffle);
}

#[test]
fn shuffled_playback_remembers_each_played_row_and_reverses_without_duplicates() {
    let mut visible = Queue::default();
    visible.toggle_shuffle();
    visible.play_from(queue(12, 4), None, false);
    let mut visited = vec![visible.current().unwrap().id.clone()];
    while let Some(next) = visible.upcoming(true).cloned() {
        assert!(visible.advance(true));
        assert_eq!(visible.current(), Some(&next));
        visited.push(next.id);
        assert_eq!(visible.tracks.len(), visited.len());
        assert!(visited.len() <= 12);
    }
    assert_eq!(visited.iter().collect::<BTreeSet<_>>().len(), 12);
    visible.repeat = Repeat::All;
    assert!(visible.advance(true));
    assert_eq!(visible.current().unwrap().id, "4");
    for id in visited.iter().rev() {
        assert!(visible.previous());
        assert_eq!(&visible.current().unwrap().id, id);
    }
    assert_eq!(visible.tracks.len(), 12);
}

#[test]
fn repeating_a_list_uses_the_whole_cycle_even_with_duplicate_recordings() {
    let mut visible = Queue::default();
    let mut source = queue(4, 0);
    source.tracks[2] = source.tracks[0].clone();
    visible.play_from(source, None, false);
    visible.repeat = Repeat::All;
    for id in ["0", "1", "0", "3"].into_iter().cycle().take(12) {
        assert_eq!(visible.current().unwrap().id, id);
        let ids = visible
            .tracks
            .iter()
            .map(|t| &t.id)
            .collect::<BTreeSet<_>>();
        assert_eq!(ids.len(), visible.tracks.len());
        assert!(visible.advance(true));
    }
    assert_eq!(visible.tracks.len(), 3);
    assert_eq!(visible.context.unwrap().list.tracks.len(), 4);
}

#[test]
fn repeated_requests_move_to_the_tail_or_next_slot_without_changing_the_playing_track() {
    for shuffled in [false, true] {
        let mut list = queue(5, 2);
        if shuffled {
            assert!(list.restore_order(vec![4, 2, 1, 0, 3]));
        }
        let current = list.current().unwrap().clone();
        let mut previous = list.tracks[list.slot(0).unwrap()].clone();
        previous.title = "Updated".into();
        list.push(previous.clone());
        assert_eq!(list.tracks.len(), 5);
        assert_eq!(list.current(), Some(&current));
        assert_eq!(&list.tracks[list.slot(4).unwrap()], &previous);
        list.insert_next(previous.clone());
        assert_eq!(list.tracks.len(), 5);
        assert_eq!(list.current(), Some(&current));
        assert_eq!(list.upcoming(false), Some(&previous));
        assert_eq!(list.slot(list.rank()), Some(list.index));
    }
}

#[test]
fn queue_replay_loops_in_shuffle_order_until_a_new_list_or_repeat_mode_is_selected() {
    let mut list = queue(4, 1);
    list.play_from(queue(6, 1), None, false);
    assert!(list.restore_order(vec![3, 0, 2, 1]));
    assert!(!list.play_queued(8));
    assert!(list.context.is_some());
    assert!(list.play_queued(0));
    assert_eq!(list.shuffle_order().unwrap(), [2, 1, 0, 3]);
    assert_eq!(list.repeat, Repeat::Off);
    assert_eq!(list.repeat_mode(), Repeat::All);
    assert!(list.context.is_none());
    assert!(list.advance(true));
    assert_eq!(list.rank(), 0);

    list.play_from(queue(6, 1), None, false);
    assert_eq!(list.repeat_mode(), Repeat::Off);
    assert!(list.play_queued(list.index));
    list.cycle_repeat();
    assert_eq!(list.repeat_mode(), Repeat::One);
    list.cycle_repeat();
    assert_eq!(list.repeat_mode(), Repeat::Off);
    assert!(list.play_queued(list.index));
    list.clear();
    assert_eq!(list.repeat_mode(), Repeat::Off);
}

#[test]
fn selecting_a_deferred_request_releases_the_search_before_removing_history() {
    let mut list = Queue::default();
    list.play_search(queue(2, 0), None, false);
    list.push(Track {
        id: "request".into(),
        ..Track::default()
    });
    assert!(!list.select(2));
    assert_eq!(list.upcoming(false).unwrap().id, "1");
    assert!(list.select(1));
    list.remove(0);
    assert_eq!(list.current().unwrap().id, "request");
    assert!(list.context.is_none());
    assert!(list.upcoming(false).is_none());
}

#[test]
fn search_keeps_multiple_play_next_requests_across_shuffle_and_removals() {
    let mut list = Queue::default();
    list.play_search(queue(3, 0), None, false);
    let song = |id: &str| Track {
        id: id.into(),
        ..Track::default()
    };
    list.push(song("later"));
    list.insert_next(song("a"));
    list.toggle_shuffle();
    list.insert_next(song("b"));
    list.insert_next(song("c"));
    list.remove(list.slot(2).unwrap());
    assert_eq!(list.upcoming(false), Some(&song("c")));
    list.toggle_shuffle();
    for id in ["c", "a", "1", "2"] {
        assert_eq!(list.upcoming(true), Some(&song(id)));
        assert!(list.advance(true));
        assert_eq!(list.current(), Some(&song(id)));
    }
    assert_eq!(list.upcoming(true), Some(&song("later")));
    assert!(list.advance(true));
    assert_eq!(list.current(), Some(&song("later")));
    assert!(list.context.is_none());
    assert!(list.upcoming(true).is_none());
}

#[test]
fn changing_shuffle_keeps_played_rows_in_the_past() {
    let mut visible = Queue::default();
    visible.play_from(queue(5, 0), None, false);
    assert!(visible.advance(true));
    assert!(visible.advance(true));
    visible.toggle_shuffle();
    assert_eq!(visible.rank(), 2);
    assert_eq!(visible.slot(0), Some(0));
    assert_eq!(visible.slot(1), Some(1));
    visible.push(Track {
        id: "last".into(),
        ..Track::default()
    });
    visible.insert_next(Track {
        id: "next".into(),
        ..Track::default()
    });
    assert!(visible.advance(true));
    visible.toggle_shuffle();
    assert_eq!(visible.rank(), 3);
    assert_eq!(visible.current().unwrap().id, "next");
    assert_eq!(visible.upcoming(true).unwrap().id, "last");
    assert!(visible.previous());
    assert_eq!(visible.current().unwrap().id, "2");
}

#[test]
fn shuffled_bulk_rows_join_only_the_unplayed_order_at_random_ranks() {
    let mut list = queue(8, 0);
    list.toggle_shuffle();
    assert!(list.advance(true));
    assert!(list.advance(true));
    let played: Vec<_> = (0..=list.rank()).map(|rank| list.slot(rank)).collect();
    for id in 8..72 {
        list.push_row(Track {
            id: id.to_string(),
            ..Track::default()
        });
    }
    let order = list.shuffle_order().unwrap().to_vec();
    assert_eq!(order.iter().collect::<BTreeSet<_>>().len(), 72);
    assert_eq!(order.len(), list.tracks.len());
    let kept: Vec<_> = (0..=list.rank()).map(|rank| list.slot(rank)).collect();
    assert_eq!(kept, played);
    let added: Vec<_> = order.iter().filter(|&&slot| slot >= 8).copied().collect();
    assert_ne!(added, (8..72).collect::<Vec<_>>());
    assert_ne!(&order[order.len() - 64..], added.as_slice());

    let mut visited = BTreeSet::from([list.index]);
    while list.advance(true) {
        assert!(visited.insert(list.index));
    }
    assert_eq!(visited.len() + 2, 72);
}

#[test]
fn shuffled_bulk_rows_keep_play_next_requests_of_a_search_pinned() {
    let mut list = Queue::default();
    list.play_search(queue(3, 0), None, false);
    list.toggle_shuffle();
    let song = |id: &str| Track {
        id: id.into(),
        ..Track::default()
    };
    list.insert_next(song("a"));
    list.insert_next(song("b"));
    for id in 0..16 {
        list.push_row(song(&format!("bulk{id}")));
    }
    assert_eq!(list.upcoming(true), Some(&song("b")));
    assert!(list.advance(true));
    assert_eq!(list.upcoming(true), Some(&song("a")));
}

#[test]
fn unshuffled_bulk_rows_and_explicit_requests_keep_the_tail() {
    let mut list = queue(3, 1);
    list.push_row(Track {
        id: "bulk".into(),
        ..Track::default()
    });
    assert_eq!(list.tracks[list.slot(3).unwrap()].id, "bulk");
    list.toggle_shuffle();
    list.push(Track {
        id: "last".into(),
        ..Track::default()
    });
    assert_eq!(list.tracks[list.slot(4).unwrap()].id, "last");
}
