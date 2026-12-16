use super::View;
use crate::i18n::Language;
use crate::plugins::providers::ProviderBadge;
use iced::Color;
use uikit::widgets::Tag;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/provider_badge.rs"]
mod tests;

const MAX_WIDTH: f32 = 142.0;

pub(super) fn compact(lang: Language, badge: ProviderBadge<'_>) -> View<'_> {
    view(badge, lang.provider(badge.label))
}

pub(super) fn full(lang: Language, badge: ProviderBadge<'_>) -> View<'_> {
    view(badge, lang.provider(badge.name))
}

fn accent(value: Option<[u8; 3]>) -> Option<Color> {
    value.map(|[r, g, b]| Color::from_rgb8(r, g, b))
}

fn view<'a>(badge: ProviderBadge<'a>, label: &'a str) -> View<'a> {
    Tag::new(label)
        .icon(badge.icon)
        .accent(accent(badge.accent))
        .max_width(MAX_WIDTH)
        .into()
}
