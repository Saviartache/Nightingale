use super::{Matches, Message, Page, Service, Track, opened_catalog};
use crate::app::RemotePage;

#[tokio::test]
async fn partial_search_failure_is_retryable_without_interrupting_working_services() {
    let (_temp, mut model) = opened_catalog().await;
    model.providers = Default::default();
    model.providers.register(Service("test")).unwrap();
    model.providers.register(Service("slow")).unwrap();
    model.catalog.page = Page::Search("song".into());
    let ticket = model.catalog.generation;
    let _ = model.start_search();
    let _ = model.update(Message::Remote(ticket, 0, "slow", Err("offline".into())));
    assert!(model.notice.is_none());
    let results = Matches::Tracks(vec![Service("test").track("song")]);
    let _ = model.update(Message::Remote(ticket, 0, "test", Ok(results)));
    assert!(model.notice.is_none());
    assert_eq!(model.rows().len(), 1);
    assert_eq!(model.catalog.remote_page, Some(RemotePage::Retry(0)));
    let _ = model.update(Message::MoreRemote(ticket, RemotePage::Retry(0)));
    let _ = model.update(Message::Remote(ticket, 0, "slow", Err("offline".into())));
    assert_eq!(model.notice, Some((true, "offline".into())));
}

fn batch(offset: usize) -> Vec<Track> {
    (offset..offset + 10)
        .map(|index| Service("test").track(&index.to_string()))
        .collect()
}

fn remote_batch(ticket: u64, offset: usize) -> Message {
    Message::Remote(ticket, offset, "test", Ok(Matches::Tracks(batch(offset))))
}

#[tokio::test]
async fn duplicate_pages_advance_once_without_moving_the_list() {
    let (_temp, mut model) = opened_catalog().await;
    model.catalog.page = Page::Search("song".into());
    model.catalog.tracks = batch(0);
    model.catalog.first = 3;
    let ticket = model.catalog.generation;
    let _ = model.update(remote_batch(ticket, 0));
    assert_eq!(model.rows().len(), 10);
    assert_eq!(model.catalog.remote_page, Some(RemotePage::Next(10)));

    let next = Message::MoreRemote(ticket, RemotePage::Next(10));
    let request = model.update(next.clone());
    assert!(model.catalog.show_loading);
    assert!(model.catalog.request.is_some());
    assert_eq!(model.update(next.clone()).units(), 0);
    assert!(request.units() > 0);
    let _ = model.update(remote_batch(ticket, 10));
    assert_eq!(model.rows().len(), 20);
    assert_eq!(model.catalog.first, 3);
    assert_eq!(model.catalog.remote_page, Some(RemotePage::Next(20)));
    assert_eq!(model.update(next).units(), 0);
    assert!(!model.catalog.show_loading);
}

#[tokio::test]
async fn failed_page_waits_for_retry_and_a_short_page_ends_the_search() {
    let (_temp, mut model) = opened_catalog().await;
    model.catalog.page = Page::Search("song".into());
    let ticket = model.catalog.generation;
    let _ = model.update(remote_batch(ticket, 0));
    let next = Message::MoreRemote(ticket, RemotePage::Next(10));
    let _ = model.update(next.clone());
    let _ = model.update(Message::Remote(ticket, 10, "test", Err("offline".into())));
    assert_eq!(model.catalog.remote_page, Some(RemotePage::Retry(10)));
    assert_eq!(model.notice, Some((true, "offline".into())));
    assert!(!model.catalog.show_loading);
    assert_eq!(model.update(next).units(), 0);
    assert_eq!(model.rows().len(), 10);

    let _ = model.update(Message::MoreRemote(ticket, RemotePage::Retry(10)));
    assert!(model.catalog.show_loading);
    assert!(model.notice.is_none());
    let last = vec![Service("test").track("last")];
    let _ = model.update(Message::Remote(
        ticket,
        10,
        "test",
        Ok(Matches::Tracks(last)),
    ));
    assert_eq!(model.rows().len(), 11);
    assert_eq!(model.catalog.remote_page, None);
    assert!(!model.catalog.show_loading);
}

#[tokio::test]
async fn stale_scrolls_and_the_remote_limit_cannot_start_another_request() {
    let (_temp, mut model) = opened_catalog().await;
    model.catalog.page = Page::Search("song".into());
    let ticket = model.catalog.generation;
    let _ = model.update(remote_batch(ticket, 0));
    let stale = Message::MoreRemote(ticket.wrapping_sub(1), RemotePage::Next(10));
    let _ = model.update(stale);
    assert!(model.catalog.request.is_none());
    for offset in (10..200).step_by(10) {
        let next = Message::MoreRemote(ticket, RemotePage::Next(offset));
        let _ = model.update(next);
        assert!(model.catalog.show_loading);
        let _ = model.update(remote_batch(ticket, offset));
    }
    assert_eq!(model.rows().len(), 200);
    assert_eq!(model.catalog.remote_page, None);
    let _ = model.update(Message::MoreRemote(ticket, RemotePage::Next(200)));
    assert!(model.catalog.request.is_none());
}
