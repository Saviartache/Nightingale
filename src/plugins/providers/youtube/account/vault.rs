use super::client::Desktop;
use keyring::{Entry, Error};
use serde::{Deserialize, Serialize};

const KEYRING: &str = "Не удалось открыть системное хранилище паролей для YouTube";
const INVALID: &str = "Повреждена запись YouTube в хранилище паролей. Повторите вход";

#[derive(Deserialize, Serialize)]
pub(super) struct Grant {
    pub desktop: Desktop,
    pub refresh_token: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Stored {
    Connected(Grant),
    ClientId(String),
}

impl Stored {
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let value: Self = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        let valid = match &value {
            Self::Connected(grant) => {
                grant.desktop.valid() && super::valid_token(&grant.refresh_token)
            }
            Self::ClientId(id) => Desktop::valid_id(id),
        };
        valid.then_some(value).ok_or_else(|| INVALID.into())
    }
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

pub(super) async fn load() -> Result<Option<Stored>, String> {
    let bytes = keyring(|entry| match entry.get_secret() {
        Ok(bytes) => Ok(Some(bytes)),
        Err(Error::NoEntry) => Ok(None),
        Err(error) => Err(error),
    })
    .await?;
    bytes.as_deref().map(Stored::decode).transpose()
}

pub(super) async fn save(value: &impl Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|_| INVALID)?;
    keyring(move |entry| entry.set_secret(&bytes)).await
}

pub(super) async fn remove() -> Result<(), String> {
    keyring(|entry| match entry.delete_credential() {
        Err(Error::NoEntry) => Ok(()),
        result => result,
    })
    .await
}
