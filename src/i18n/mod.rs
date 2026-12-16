use serde::{Deserialize, Serialize};
use std::fmt;

#[cfg(feature = "desktop")]
mod desktop;
#[cfg(feature = "catalog")]
mod messages;
#[cfg(feature = "catalog")]
mod music;
#[cfg(all(test, feature = "catalog"))]
#[path = "../../tests/i18n/mod.rs"]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    #[default]
    #[serde(other)]
    Ru,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::En, Self::Ru];

    pub(crate) const fn pick(self, ru: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Ru => ru,
            Self::En => en,
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.pick("Русский", "English"))
    }
}
