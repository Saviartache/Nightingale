use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::content_blocker::public_url;
use crate::core::Track;
use crate::storage::{Storage, hex};

use super::Context;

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
    Failed(String),
    Complete,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub id: String,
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
        let url = public_url(url)?;
        let name = url.path().rsplit('/').next().unwrap_or_default();
        let (title, format) = name.rsplit_once('.').ok_or("Укажите ссылку на аудиофайл")?;
        let track = Track {
            id: format!("direct:{}", hex(&Sha256::digest(url.as_str()))),
            provider: "direct".into(),
            source_id: url.to_string(),
            title: title.into(),
            format: format.to_ascii_lowercase(),
            ..Track::default()
        };
        Self::new(track, url.as_str())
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
        if !auto && !Self::supports(&track.format) {
            return Err("Доступны MP3, FLAC, WAV, M4A, OGG Vorbis и AIFF".into());
        }
        if track.id.is_empty()
            || track.provider.is_empty()
            || track.source_id.is_empty()
            || track.title.trim().is_empty()
            || track.local_path.is_some()
            || (track.provider == "direct" && self.url.as_ref() != Some(&track.source_id))
        {
            return Err("Некорректный источник загрузки".into());
        }
        Ok(())
    }

    pub(super) fn supports(format: &str) -> bool {
        matches!(format, "mp3" | "flac" | "wav" | "m4a" | "ogg" | "aiff")
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Job {
    pub spec: Download,
    pub paused: bool,
    pub etag: Option<String>,
    pub ready: Option<String>,
}

impl Job {
    pub fn new(spec: Download) -> Self {
        Self {
            spec,
            paused: false,
            etag: None,
            ready: None,
        }
    }

    pub fn id(&self) -> &str {
        &self.spec.track.id
    }

    pub fn part(&self, storage: &Storage) -> Result<PathBuf, String> {
        let digest = hex(&Sha256::digest(self.id()));
        storage.resolve(&format!("downloads/{digest}.part"))
    }

    pub async fn save(&self, context: &Context) -> Result<(), String> {
        let data = serde_json::to_string(self).map_err(|e| e.to_string())?;
        context.db.put_download(self.id().to_owned(), data).await
    }

    pub fn progress(&self, status: Status, downloaded: u64) -> Progress {
        Progress {
            id: self.id().into(),
            title: self.spec.track.title.clone(),
            status,
            downloaded,
            total: None,
            bytes_per_second: 0,
            eta_seconds: None,
        }
    }
}
