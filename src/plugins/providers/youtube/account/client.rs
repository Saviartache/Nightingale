use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio::io::AsyncReadExt;

const INVALID: &str = "Проверьте настройки клиента Google в сборке Nightingale";
const MAX_FILE: u64 = 64 * 1024;
type Credentials<'a> = (Option<&'a str>, Option<&'a str>);

pub(super) enum Configuration {
    Desktop(Desktop),
    File(PathBuf),
    Missing,
}

impl Default for Configuration {
    fn default() -> Self {
        let id = std::env::var("NIGHTINGALE_GOOGLE_CLIENT_ID").ok();
        let secret = std::env::var("NIGHTINGALE_GOOGLE_CLIENT_SECRET").ok();
        Self::resolve(
            (id.as_deref(), secret.as_deref()),
            std::env::var_os("NIGHTINGALE_GOOGLE_CLIENT_FILE").map(PathBuf::from),
            (
                option_env!("NIGHTINGALE_GOOGLE_CLIENT_ID"),
                option_env!("NIGHTINGALE_GOOGLE_CLIENT_SECRET"),
            ),
        )
    }
}

impl Configuration {
    pub fn resolve(
        runtime: Credentials<'_>,
        file: Option<PathBuf>,
        bundled: Credentials<'_>,
    ) -> Self {
        // The optional secret must always belong to the same client as the ID.
        let (id, secret) = if runtime.0.is_some_and(|id| !id.is_empty()) {
            runtime
        } else if let Some(path) = file.filter(|p| !p.as_os_str().is_empty()) {
            return Self::File(path);
        } else {
            bundled
        };
        let Some(id) = id else {
            return Self::Missing;
        };
        let desktop = Desktop {
            client_id: id.into(),
            client_secret: secret.filter(|s| !s.is_empty()).map(str::to_owned),
        };
        if desktop.valid() {
            Self::Desktop(desktop)
        } else {
            Self::Missing
        }
    }

    pub fn available(&self) -> bool {
        !matches!(self, Self::Missing)
    }

    pub async fn read(&self, id: &str, secret: &str) -> Result<Desktop, String> {
        match self {
            Self::Desktop(desktop) => Ok(desktop.clone()),
            Self::File(path) => Desktop::from_file(path).await,
            Self::Missing => Desktop::manual(id, secret),
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Desktop {
    pub client_id: String,
    pub client_secret: Option<String>,
}

impl Desktop {
    pub fn manual(id: &str, secret: &str) -> Result<Self, String> {
        let id = id.trim();
        let secret = secret.trim();
        if !Self::valid_id(id) {
            return Err("Укажите Client ID приложения Desktop из Google Cloud".into());
        }
        let desktop = Self {
            client_id: id.into(),
            client_secret: (!secret.is_empty()).then(|| secret.into()),
        };
        if !desktop.valid() {
            return Err("Проверьте Client secret в Google Cloud".into());
        }
        Ok(desktop)
    }

    pub fn valid_id(id: &str) -> bool {
        id.strip_suffix(".apps.googleusercontent.com")
            .is_some_and(|id| (1..=256).contains(&id.len()) && super::super::identifier(id))
    }

    pub fn valid(&self) -> bool {
        Self::valid_id(&self.client_id)
            && self
                .client_secret
                .as_deref()
                .is_none_or(|value| super::valid_token(value) && value.len() <= 256)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Document {
            installed: Desktop,
        }
        let value: Document = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        value
            .installed
            .valid()
            .then_some(value.installed)
            .ok_or_else(|| INVALID.into())
    }

    async fn from_file(path: &Path) -> Result<Self, String> {
        let metadata = tokio::fs::symlink_metadata(path)
            .await
            .map_err(|_| INVALID)?;
        if !metadata.is_file() || metadata.len() > MAX_FILE {
            return Err(INVALID.into());
        }
        let file = tokio::fs::File::open(path).await.map_err(|_| INVALID)?;
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        file.take(MAX_FILE + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| INVALID)?;
        if bytes.len() as u64 > MAX_FILE {
            return Err(INVALID.into());
        }
        Self::parse(&bytes)
    }
}
