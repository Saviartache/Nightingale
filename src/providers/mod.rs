mod direct;
mod local;
pub mod youtube;

#[cfg(test)]
#[path = "../../tests/providers/mod.rs"]
mod tests;

pub use direct::DirectProvider;
pub use local::LocalLibraryProvider;
pub use youtube::YouTubeMusicProvider;
