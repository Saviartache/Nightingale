use super::{FAILED, Storage};
use crate::storage::hex;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

const SERVICE: &str = "io.github.saviartache.nightingale.accounts";
const LOCKED: &str = "Разблокируйте системное хранилище ключей и повторите вход";
type Key = Zeroizing<[u8; 32]>;

pub(super) fn random() -> Result<Key, String> {
    let mut key = Zeroizing::new([0; 32]);
    aws_lc_rs::rand::fill(key.as_mut()).map_err(|_| FAILED)?;
    Ok(key)
}

pub(super) fn device(storage: &Storage, provider: &str, create: bool) -> Result<Key, String> {
    let profile = Sha256::digest(storage.root.as_os_str().as_encoded_bytes());
    let name = format!("v1.{provider}.{}", hex(&profile));
    if create {
        let key = random()?;
        let text = Zeroizing::new(hex(key.as_slice()));
        system::store(&name, &text)?;
        return Ok(key);
    }
    let text = system::read(&name)?;
    let text = text.trim_end();
    if text.len() != 64 || !text.is_ascii() {
        return Err(LOCKED.into());
    }
    let mut key = Zeroizing::new([0; 32]);
    for (i, dst) in key.iter_mut().enumerate() {
        *dst = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).map_err(|_| LOCKED)?;
    }
    Ok(key)
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use security_framework::passwords::{get_generic_password, set_generic_password};

    pub(super) fn store(name: &str, key: &str) -> Result<(), String> {
        set_generic_password(SERVICE, name, key.as_bytes()).map_err(|_| LOCKED.into())
    }

    pub(super) fn read(name: &str) -> Result<Zeroizing<String>, String> {
        let bytes = get_generic_password(SERVICE, name).map_err(|_| LOCKED)?;
        String::from_utf8(bytes)
            .map(Zeroizing::new)
            .map_err(|_| LOCKED.into())
    }
}

#[cfg(windows)]
mod system {
    use super::*;
    use windows::Security::Credentials::{PasswordCredential, PasswordVault};

    pub(super) fn store(name: &str, key: &str) -> Result<(), String> {
        let item = PasswordCredential::CreatePasswordCredential(
            &SERVICE.into(),
            &name.into(),
            &key.into(),
        )
        .map_err(|_| LOCKED)?;
        PasswordVault::new()
            .and_then(|vault| vault.Add(&item))
            .map_err(|_| LOCKED.into())
    }

    pub(super) fn read(name: &str) -> Result<Zeroizing<String>, String> {
        let item = PasswordVault::new()
            .and_then(|vault| vault.Retrieve(&SERVICE.into(), &name.into()))
            .map_err(|_| LOCKED)?;
        item.RetrievePassword().map_err(|_| LOCKED)?;
        Ok(Zeroizing::new(
            item.Password().map_err(|_| LOCKED)?.to_string(),
        ))
    }
}

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod system {
    use super::*;
    pub(super) fn store(_: &str, _: &str) -> Result<(), String> {
        Err(LOCKED.into())
    }
    pub(super) fn read(_: &str) -> Result<Zeroizing<String>, String> {
        Err(LOCKED.into())
    }
}
