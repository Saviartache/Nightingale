use reqwest::{Response, header};
use std::time::Duration;

pub(crate) fn retry_after(response: &Response) -> Option<Duration> {
    let value = response.headers().get(header::RETRY_AFTER)?.to_str().ok()?;
    value.trim().parse().ok().map(Duration::from_secs)
}

#[derive(Default)]
pub(super) struct Forbidden {
    delay: Duration,
}

impl Forbidden {
    pub(super) async fn wait(&mut self, retry_after: Option<Duration>) {
        // Retry quickly while the decoder still has audio. Pace persistent refusals.
        self.delay = (self.delay * 2).clamp(Duration::from_millis(200), Duration::from_secs(5));
        tokio::time::sleep(self.delay.max(retry_after.unwrap_or_default())).await;
    }
}
