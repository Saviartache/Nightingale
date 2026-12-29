use std::time::Duration;

use reqwest::{Response, StatusCode, header::RETRY_AFTER};

const DELAYS: [u64; 5] = [2, 10, 30, 120, 300];
const MAX_WAIT: u64 = 600;

/// Automatic attempts after the first failure.
pub const RETRIES: usize = DELAYS.len();

#[derive(Debug)]
pub(super) struct Failure {
    pub message: String,
    retry: Retry,
}

#[derive(Debug)]
enum Retry {
    Never,
    Backoff,
    After(Duration),
}

impl Failure {
    pub fn transient(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            retry: Retry::Backoff,
        }
    }

    /// A renewable link is requested again before the next attempt, so any refusal may be stale.
    pub fn status(response: &Response, renewable: bool) -> Self {
        let status = response.status();
        let wait = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|value| value.to_str().ok()?.trim().parse::<u64>().ok())
            .map(|seconds| Duration::from_secs(seconds.min(MAX_WAIT)));
        let temporary = status.is_server_error()
            || matches!(
                status,
                StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_EARLY | StatusCode::TOO_MANY_REQUESTS
            );
        let retry = match wait {
            Some(wait) if temporary => Retry::After(wait),
            _ if temporary || renewable => Retry::Backoff,
            _ => Retry::Never,
        };
        Self {
            message: format!("Не удалось получить аудио · HTTP {status}"),
            retry,
        }
    }

    /// The pause requested by the server for every download from this provider.
    pub fn cooldown(&self) -> Option<Duration> {
        match self.retry {
            Retry::After(wait) => Some(wait),
            _ => None,
        }
    }

    pub fn delay(&self, attempts: usize) -> Option<Duration> {
        let delay = Duration::from_secs(*DELAYS.get(attempts)?);
        match self.retry {
            Retry::Never => None,
            Retry::Backoff => Some(delay),
            Retry::After(wait) => Some(delay.max(wait)),
        }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self {
            message,
            retry: Retry::Never,
        }
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}
