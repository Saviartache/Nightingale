use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::time::Instant;

use crate::core::{Track, supports_format};
use crate::network::public_url;
use crate::plugins::providers::DirectProvider;
use crate::storage::{Storage, hex};

use super::{Context, Failure};

#[derive(Clone, Debug)]
pub enum DownloadEvent {
    Progress(Progress),
    Completed(Track),
    Removed(String),
    Error(String),
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Queued,
    Running,
    Paused,
    /// Waiting for an automatic attempt, counted from one.
    Retrying(usize, String),
    Failed(String),
    Complete,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub id: String,
    pub provider: String,
    pub title: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub bytes_per_second: u64,
    pub eta_seconds: Option<u64>,
    pub status: Status,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Download {
    pub track: Track,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) url: Option<String>,
    pub(super) sha256: Option<String>,
}

impl Download {
    pub fn direct(url: &str) -> Result<Self, String> {
        Self::new(DirectProvider::track(url)?, url)
    }

    pub fn new(mut track: Track, url: &str) -> Result<Self, String> {
        track.format.make_ascii_lowercase();
        track.local_path = None;
        let download = Self {
            track,
            url: Some(public_url(url)?.into()),
            sha256: None,
        };
        download.validate()?;
        Ok(download)
    }

    /// With an empty format the worker selects and pins the first permitted variant.
    pub fn temporary(mut track: Track) -> Result<Self, String> {
        track.format.make_ascii_lowercase();
        track.local_path = None;
        let download = Self {
            track,
            url: None,
            sha256: None,
        };
        download.validate()?;
        Ok(download)
    }

    pub fn with_sha256(mut self, digest: &str) -> Result<Self, String> {
        if digest.len() != 64 || !digest.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("Некорректная контрольная сумма SHA-256".into());
        }
        self.sha256 = Some(digest.to_ascii_lowercase());
        Ok(self)
    }

    pub(super) fn validate(&self) -> Result<(), String> {
        let track = &self.track;
        if let Some(url) = &self.url {
            public_url(url)?;
        } else if track.source_id.contains(['?', '#', '/'])
            || track.id.contains(['?', '#', '/'])
            || track.quality.contains("://")
            || track
                .artwork
                .as_ref()
                .is_some_and(|s| !s.starts_with("artwork/"))
        {
            return Err("Для загрузки нужны стабильные идентификаторы трека".into());
        }
        let auto = self.url.is_none() && track.format.is_empty() && track.quality.is_empty();
        if !auto && !supports_format(&track.format) {
            return Err("Доступны MP3, FLAC, WAV, M4A, OGG Vorbis и AIFF".into());
        }
        if track.id.is_empty()
            || track.provider.is_empty()
            || track.source_id.is_empty()
            || track.title.trim().is_empty()
            || track.local_path.is_some()
            || (track.provider == crate::config::DIRECT_LINK
                && self.url.as_ref() != Some(&track.source_id))
        {
            return Err("Некорректный источник загрузки".into());
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Job {
    pub spec: Download,
    pub paused: bool,
    pub etag: Option<String>,
    pub ready: Option<String>,
    /// The last failure. Paused jobs with an error wait for a manual retry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip)]
    attempts: usize,
    #[serde(skip)]
    pub retry_at: Option<Instant>,
}

impl Job {
    pub fn new(spec: Download) -> Self {
        Self {
            spec,
            paused: false,
            etag: None,
            ready: None,
            error: None,
            attempts: 0,
            retry_at: None,
        }
    }

    /// Validates a job before it enters the queue. Returns whether it had to be paused.
    pub fn admit(&mut self, ctx: &Context) -> Result<bool, String> {
        self.spec.validate()?;
        let provider = &self.spec.track.provider;
        if self.spec.url.is_some()
            && ctx
                .providers
                .registered_remote()
                .any(|p| p.id() == provider && p.capabilities().temporary_urls)
        {
            return Err("Временная ссылка не может храниться в очереди".into());
        }
        let suspend = !self.paused && ctx.providers.is_disabled(provider);
        if suspend {
            self.hold();
        }
        Ok(suspend)
    }

    pub fn queue(&mut self) {
        self.reset(false);
    }

    pub fn hold(&mut self) {
        self.reset(true);
    }

    fn reset(&mut self, paused: bool) {
        self.paused = paused;
        self.error = None;
        self.attempts = 0;
        self.retry_at = None;
    }

    pub fn fail(&mut self, failure: Failure, now: Instant) {
        self.retry_at = failure.delay(self.attempts).map(|delay| now + delay);
        self.paused = self.retry_at.is_none();
        self.attempts += 1;
        self.error = Some(failure.message);
    }

    pub fn failed(&self) -> bool {
        self.paused && self.error.is_some()
    }

    pub fn status(&self) -> Status {
        match &self.error {
            Some(error) if self.paused => Status::Failed(error.clone()),
            Some(error) if self.retry_at.is_some() => {
                Status::Retrying(self.attempts, error.clone())
            }
            _ if self.paused => Status::Paused,
            _ => Status::Queued,
        }
    }

    pub fn id(&self) -> &str {
        &self.spec.track.id
    }

    pub fn part(&self, storage: &Storage) -> Result<PathBuf, String> {
        let digest = hex(&Sha256::digest(self.id()));
        storage.resolve(&format!("downloads/{digest}.part"))
    }

    pub fn progress(&self, status: Status, downloaded: u64) -> Progress {
        Progress {
            id: self.id().into(),
            provider: self.spec.track.provider.clone(),
            title: self.spec.track.title.clone(),
            status,
            downloaded,
            total: None,
            bytes_per_second: 0,
            eta_seconds: None,
        }
    }
}
