use super::View;
use crate::i18n::Language;
use crate::plugins::providers::ProviderBadge;
use uikit::widgets::Tag;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/provider_badge.rs"]
mod tests;

pub(super) fn compact(lang: Language, badge: ProviderBadge<'_>) -> View<'_> {
    Tag::brand(lang.provider(badge.label), badge.icon, badge.accent).into()
}

pub(super) fn full(lang: Language, badge: ProviderBadge<'_>) -> View<'_> {
    Tag::brand(lang.provider(badge.name), badge.icon, badge.accent).into()
}
