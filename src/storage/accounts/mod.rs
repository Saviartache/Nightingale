mod keys;

use super::Storage;
use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use rusqlite::{Connection, OpenFlags, params};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zeroize::Zeroizing;

#[cfg(test)]
#[path = "../../../tests/storage/accounts.rs"]
mod tests;

const FILE: &str = "accounts.sqlite3";
const MAX_BYTES: usize = 32 * 1024;
const UNREADABLE: &str = "Сохранённый вход недоступен. Войдите заново";
const FAILED: &str = "Не удалось обновить хранилище аккаунтов";
const CANCELLED: &str = "Сеанс уже изменился";

// Keep grants out of the media database, its backup/restore and the settings file.
fn connect(storage: &Storage, create: bool) -> Result<Option<Connection>, String> {
    let path = storage.resolve(FILE).map_err(|_| FAILED)?;
    if !create && !path.try_exists().map_err(|_| FAILED)? {
        return Ok(None);
    }
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    // macOS places temporary profiles below /var, a link to /private/var.
    let parent = storage.root.canonicalize().map_err(|_| FAILED)?;
    let db = Connection::open_with_flags(parent.join(FILE), flags)
        .map_err(|_| "Не удалось открыть базу аккаунтов")?;
    db.busy_timeout(Duration::from_secs(3))
        .map_err(|_| FAILED)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA secure_delete=ON;")
        .map_err(|_| FAILED)?;
    if create {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS accounts (
                provider TEXT PRIMARY KEY NOT NULL,
                nonce BLOB NOT NULL CHECK(length(nonce) = 12),
                ciphertext BLOB NOT NULL CHECK(length(ciphertext) BETWEEN 17 AND 32784)
             ) STRICT;",
        )
        .map_err(|_| FAILED)?;
    }
    Ok(Some(db))
}

pub(crate) fn available(storage: &Storage) -> Result<Vec<String>, String> {
    let Some(db) = connect(storage, false)? else {
        return Ok(Vec::new());
    };
    db.prepare("SELECT provider FROM accounts WHERE provider IN ('yandex', 'spotify')")
        .and_then(|mut q| q.query_map([], |r| r.get(0))?.collect())
        .map_err(|_| UNREADABLE.into())
}

#[derive(Clone)]
pub struct AccountGrant {
    provider: &'static str,
    storage: Storage,
    epoch: u64,
    current: Arc<AtomicU64>,
    gate: Arc<Mutex<()>>,
    #[cfg(test)]
    test_key: Option<Zeroizing<[u8; 32]>>,
}

impl AccountGrant {
    pub(crate) fn new(storage: &Storage, provider: &'static str) -> Self {
        Self {
            provider,
            storage: storage.clone(),
            epoch: 0,
            current: Arc::default(),
            gate: Arc::default(),
            #[cfg(test)]
            test_key: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn testing(storage: &Storage, id: &'static str) -> Self {
        let mut grant = Self::new(storage, id);
        grant.test_key = Some(keys::random().unwrap());
        grant
    }

    pub(crate) fn renew(&mut self) -> Self {
        self.epoch = self.current.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        self.clone()
    }

    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }

    fn check(&self) -> Result<(), String> {
        (self.epoch == self.current.load(Ordering::Acquire))
            .then_some(())
            .ok_or_else(|| CANCELLED.into())
    }

    async fn run<T: Send + 'static>(
        &self,
        action: impl FnOnce(&Self) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let grant = self.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = grant.gate.lock().map_err(|_| FAILED)?;
            grant.check()?;
            action(&grant)
        })
        .await
        .map_err(|_| FAILED)?
    }

    fn key(&self, create: bool) -> Result<RandomizedNonceKey, String> {
        #[cfg(test)]
        if let Some(key) = &self.test_key {
            return RandomizedNonceKey::new(&AES_256_GCM, key.as_slice())
                .map_err(|_| FAILED.into());
        }
        let key = keys::device(&self.storage, self.provider, create)?;
        RandomizedNonceKey::new(&AES_256_GCM, key.as_slice()).map_err(|_| FAILED.into())
    }

    pub async fn save(&self, mut secret: Zeroizing<Vec<u8>>) -> Result<(), String> {
        if !(1..=MAX_BYTES).contains(&secret.len()) {
            return Err(FAILED.into());
        }
        self.run(move |s| {
            let mut db = connect(&s.storage, true)?.ok_or(FAILED)?;
            let tx = db
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|_| FAILED)?;
            let exists: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM accounts WHERE provider=?)",
                    [s.provider],
                    |r| r.get(0),
                )
                .map_err(|_| FAILED)?;
            let key = s.key(!exists)?;
            let (nonce, tag) = key
                .seal_in_place_separate_tag(Aad::from(s.provider), &mut secret)
                .map_err(|_| FAILED)?;
            secret.extend_from_slice(tag.as_ref());
            s.check()?;
            tx.execute(
                "INSERT OR REPLACE INTO accounts(provider,nonce,ciphertext) VALUES(?,?,?)",
                params![s.provider, nonce.as_ref(), secret.as_slice()],
            )
            .map_err(|_| FAILED)?;
            tx.commit().map_err(|_| FAILED.into())
        })
        .await
    }

    pub async fn load(&self) -> Result<Zeroizing<Vec<u8>>, String> {
        self.run(|s| {
            let db = connect(&s.storage, false)?.ok_or(UNREADABLE)?;
            let (nonce, data): ([u8; NONCE_LEN], Vec<u8>) = db
                .query_row(
                    "SELECT nonce,ciphertext FROM accounts WHERE provider=? AND length(nonce)=12
                     AND length(ciphertext) BETWEEN 17 AND 32784",
                    [s.provider],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(|_| UNREADABLE)?;
            let mut data = Zeroizing::new(data);
            let nonce = Nonce::assume_unique_for_key(nonce);
            let len = s
                .key(false)?
                .open_in_place(nonce, Aad::from(s.provider), &mut data)
                .map_err(|_| UNREADABLE)?
                .len();
            s.check()?;
            data.truncate(len);
            Ok(data)
        })
        .await
    }

    pub(crate) async fn erase(&self) -> Result<(), String> {
        self.run(|s| {
            if let Some(db) = connect(&s.storage, false)? {
                db.execute("DELETE FROM accounts WHERE provider=?", [s.provider])
                    .map_err(|_| FAILED)?;
            }
            Ok(())
        })
        .await
    }
}
