use super::{Center, View, container, font, gap, icons, radius, row, size, text};
use crate::i18n::Language;
use crate::plugins::providers::ProviderBadge;
use iced::{Color, Theme};
use uikit::color::{contrast_ratio, mix, with_alpha};

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/provider_badge.rs"]
mod tests;

const HEIGHT: f32 = 19.0;
const MAX_WIDTH: f32 = 142.0;
const ICON_SIZE: f32 = size::BODY * 2.0;

pub(super) fn compact(lang: Language, badge: ProviderBadge<'_>) -> View<'_> {
    view(badge, lang.provider(badge.label))
}

pub(super) fn full(lang: Language, badge: ProviderBadge<'_>) -> View<'_> {
    view(badge, lang.provider(badge.name))
}

pub(super) fn mark(symbol: char) -> text::Text<'static> {
    icons::fitted_mark(symbol, ICON_SIZE, HEIGHT).width(gap::MD)
}

fn view<'a>(badge: ProviderBadge<'a>, label: &'a str) -> View<'a> {
    let caption = text(label)
        .font(font::MONO)
        .size(size::BODY)
        .wrapping(text::Wrapping::None);
    let content = row![badge.icon.map(mark), caption]
        .align_y(Center)
        .spacing(gap::XS);
    container(content)
        .padding([0, 7])
        .center_y(HEIGHT)
        .max_width(MAX_WIDTH)
        .clip(true)
        .style(move |theme| style(theme, badge.accent))
        .into()
}

fn style(theme: &Theme, accent: Option<[u8; 3]>) -> container::Style {
    let palette = theme.palette();
    let accent = accent.map_or(palette.primary, |[r, g, b]| Color::from_rgb8(r, g, b));
    let dark = theme.extended_palette().is_dark;
    let fill = mix(palette.background, accent, if dark { 0.18 } else { 0.09 });
    let ink = [if dark { 0.42 } else { 0.27 }, 0.60]
        .into_iter()
        .map(|amount| mix(accent, palette.text, amount))
        .find(|&color| contrast_ratio(color, fill) >= 4.5)
        .unwrap_or(palette.text);
    container::Style::default()
        .background(fill)
        .color(ink)
        .border(
            iced::border::rounded(radius::of_height(HEIGHT))
                .width(1)
                .color(with_alpha(accent, 0.22)),
        )
}
