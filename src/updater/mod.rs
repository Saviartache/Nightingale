#[cfg(unix)]
mod archive;
#[cfg(target_os = "macos")]
mod bundle;
mod download;
mod release;
mod replace;
mod restart;

pub(crate) use download::{check, download};
pub(crate) use release::Release;
pub(crate) use restart::{Prepared, wait_for_parent};

#[cfg(windows)]
pub(crate) fn cleanup() {
    if let Ok(target) = std::env::current_exe() {
        replace::cleanup(&target);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Unsupported,
    Network,
    Metadata,
    Integrity,
    Write,
    Busy,
    Restart,
    Rollback,
}

impl From<reqwest::Error> for Error {
    fn from(_: reqwest::Error) -> Self {
        Self::Network
    }
}

impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self::Write
    }
}
