use crate::app::{Bootstrap, Message, Model, Storage};
use futures::{StreamExt, stream};
use iced::advanced::subscription::into_recipes;
use std::sync::Arc;
use tokio::time::{Duration, Instant, advance};

fn model() -> (tempfile::TempDir, Model) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (model, _) = Arc::new(boot).start().unwrap();
    (temp, model)
}

fn timer(model: &Model) -> stream::BoxStream<'static, Message> {
    let mut recipes = into_recipes(model.error_timer());
    assert_eq!(recipes.len(), 1);
    recipes.pop().unwrap().stream(stream::empty().boxed())
}

#[tokio::test(start_paused = true)]
async fn error_disappears_after_seven_seconds_without_input() {
    let (_temp, mut model) = model();
    let started = Instant::now();
    let _ = model.update(Message::Notice(Err("offline".into())));
    assert_eq!(model.notice, Some((true, "offline".into())));
    let expiry = timer(&model).next().await.unwrap();
    assert_eq!(started.elapsed(), Duration::from_secs(7));
    let _ = model.update(expiry);
    assert!(model.notice.is_none());
    assert_eq!(model.error_timer().units(), 0);
}

#[tokio::test(start_paused = true)]
async fn repeated_error_gets_a_fresh_timeout() {
    let (_temp, mut model) = model();
    let _ = model.error("offline".into());
    let mut first = timer(&model);
    advance(Duration::from_secs(6)).await;
    let repeated = Instant::now();
    let _ = model.error("offline".into());
    let _ = model.update(first.next().await.unwrap());
    assert_eq!(model.notice, Some((true, "offline".into())));
    let expiry = timer(&model).next().await.unwrap();
    assert_eq!(repeated.elapsed(), Duration::from_secs(7));
    let _ = model.update(expiry);
    assert!(model.notice.is_none());
}

#[tokio::test(start_paused = true)]
async fn dismissal_cancels_the_timer_and_success_survives_a_late_expiry() {
    let (_temp, mut model) = model();
    let _ = model.error("offline".into());
    let mut expiry = timer(&model);
    let _ = model.update(Message::Dismiss);
    assert!(model.notice.is_none());
    assert_eq!(model.error_timer().units(), 0);
    model.notify(Ok("saved".into()));
    assert_eq!(model.error_timer().units(), 0);
    let _ = model.update(expiry.next().await.unwrap());
    assert_eq!(model.notice, Some((false, "saved".into())));
}
