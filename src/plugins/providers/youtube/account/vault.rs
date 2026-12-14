use keyring::{Entry, Error};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio::io::AsyncReadExt;

const KEYRING: &str = "Не удалось открыть системное хранилище паролей для YouTube";
const FILE: &str = "Выберите JSON-файл клиента OAuth «Desktop app» из Google Cloud";
const INVALID: &str = "Повреждена запись YouTube в хранилище паролей. Повторите вход";
const MAX_FILE: u64 = 64 * 1024;

#[derive(Deserialize, Serialize)]
pub(super) struct Desktop {
    pub client_id: String,
    #[serde(default)]
    pub client_secret: Option<String>,
}

impl Desktop {
    fn valid(&self) -> bool {
        self.client_id
            .strip_suffix(".apps.googleusercontent.com")
            .is_some_and(|id| (1..=256).contains(&id.len()) && super::super::identifier(id))
            && self
                .client_secret
                .as_deref()
                .is_none_or(|value| super::valid_token(value) && value.len() <= 256)
    }

    pub(super) fn parse(bytes: &[u8]) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Document {
            installed: Desktop,
        }
        let value: Document = serde_json::from_slice(bytes).map_err(|_| FILE)?;
        value
            .installed
            .valid()
            .then_some(value.installed)
            .ok_or_else(|| FILE.into())
    }

    pub(super) async fn read(path: Option<PathBuf>) -> Result<Self, String> {
        let path =
            path.or_else(|| std::env::var_os("NIGHTINGALE_GOOGLE_CLIENT_FILE").map(Into::into));
        let Some(path) = path else {
            return load()
                .await?
                .map(|grant| grant.desktop)
                .ok_or_else(|| FILE.into());
        };
        let metadata = tokio::fs::symlink_metadata(&path).await.map_err(|_| FILE)?;
        if !metadata.is_file() || metadata.len() > MAX_FILE {
            return Err(FILE.into());
        }
        let file = tokio::fs::File::open(path).await.map_err(|_| FILE)?;
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        file.take(MAX_FILE + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| FILE)?;
        if bytes.len() as u64 > MAX_FILE {
            return Err(FILE.into());
        }
        Self::parse(&bytes)
    }
}

#[derive(Deserialize, Serialize)]
pub(super) struct Grant {
    pub desktop: Desktop,
    pub refresh_token: String,
}

async fn keyring<T: Send + 'static>(
    work: impl FnOnce(Entry) -> keyring::Result<T> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(move || {
        work(Entry::new(
            "io.github.Saviartache.Nightingale",
            "youtube-v1",
        )?)
    })
    .await
    .map_err(|_| KEYRING)?
    .map_err(|_| KEYRING.into())
}

pub(super) async fn load() -> Result<Option<Grant>, String> {
    let bytes = keyring(|entry| match entry.get_secret() {
        Ok(bytes) => Ok(Some(bytes)),
        Err(Error::NoEntry) => Ok(None),
        Err(error) => Err(error),
    })
    .await?;
    let Some(bytes) = bytes else { return Ok(None) };
    let grant: Grant = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    if !grant.desktop.valid() || !super::valid_token(&grant.refresh_token) {
        return Err(INVALID.into());
    }
    Ok(Some(grant))
}

pub(super) async fn save(grant: &Grant) -> Result<(), String> {
    let bytes = serde_json::to_vec(grant).map_err(|_| INVALID)?;
    keyring(move |entry| entry.set_secret(&bytes)).await
}

pub(super) async fn remove() -> Result<(), String> {
    keyring(|entry| match entry.delete_credential() {
        Err(Error::NoEntry) => Ok(()),
        result => result,
    })
    .await
}
