use super::{Message, Model, Subscription, Task};
use tokio::time::{Duration, Instant, sleep_until};

#[cfg(test)]
#[path = "../../tests/app/notice.rs"]
mod tests;

const ERROR_DURATION: Duration = Duration::from_secs(7);

impl Model {
    pub(super) fn notify(&mut self, result: Result<String, String>) {
        match result {
            Ok(text) if text.is_empty() => {}
            Ok(text) => self.notice = Some((false, text)),
            Err(error) => {
                eprintln!(r#"{{"event":"operation_failed"}}"#);
                self.last_error_at = Some(Instant::now());
                self.notice = Some((true, error));
            }
        }
    }

    pub(super) fn error(&mut self, error: String) -> Task<Message> {
        self.notify(Err(error));
        Task::none()
    }

    fn active_error_at(&self) -> Option<Instant> {
        self.last_error_at
            .filter(|_| matches!(self.notice, Some((true, _))))
    }

    pub(super) fn error_timer(&self) -> Subscription<Message> {
        let Some(started) = self.active_error_at() else {
            return Subscription::none();
        };
        Subscription::run_with(started, |&started| {
            futures::stream::once(async move {
                sleep_until(started + ERROR_DURATION).await;
                Message::ExpireError(started)
            })
        })
    }

    pub(super) fn expire_error(&mut self, started: Instant) {
        if self.active_error_at() == Some(started) {
            self.notice = None;
        }
    }
}
