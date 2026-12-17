#[cfg(feature = "desktop")]
pub mod app;
#[cfg(feature = "catalog")]
mod artists;
mod config;
pub mod core;
#[cfg(feature = "catalog")]
pub mod database;
#[cfg(feature = "catalog")]
pub mod downloads;
#[cfg(feature = "catalog")]
pub mod home;
pub mod i18n;
#[cfg(feature = "catalog")]
pub mod library;
#[cfg(feature = "desktop")]
mod lyrics;
pub mod network;
#[cfg(feature = "desktop")]
pub mod platform;
#[cfg(any(feature = "catalog", feature = "adblock"))]
pub mod plugins;
#[cfg(feature = "storage")]
pub mod storage;
#[cfg(feature = "desktop")]
mod updater;
