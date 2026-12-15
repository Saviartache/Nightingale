use super::{Center, View, container, font, gap, icon, radius, row, size, text};
use crate::plugins::providers::ProviderBadge;
use iced::{Color, Pixels, Theme};
use uikit::color::{contrast_ratio, mix, with_alpha};

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/provider_badge.rs"]
mod tests;

const HEIGHT: f32 = 19.0;
const MAX_WIDTH: f32 = 142.0;

pub(super) fn compact(badge: ProviderBadge<'_>) -> View<'_> {
    view(badge, badge.label)
}

pub(super) fn full(badge: ProviderBadge<'_>) -> View<'_> {
    view(badge, badge.name)
}

fn view<'a>(badge: ProviderBadge<'a>, label: &'a str) -> View<'a> {
    let mark = badge.icon.map(|glyph| {
        icon(glyph)
            .size(22)
            .line_height(Pixels(HEIGHT))
            .wrapping(text::Wrapping::None)
    });
    let caption = text(label)
        .font(font::MONO)
        .size(size::BODY)
        .wrapping(text::Wrapping::None);
    container(row![mark, caption].align_y(Center).spacing(gap::XS))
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
    let ink = mix(accent, palette.text, if dark { 0.54 } else { 0.29 });
    let ink = if contrast_ratio(ink, fill) >= 4.5 {
        ink
    } else {
        palette.text
    };
    container::Style::default()
        .background(fill)
        .color(ink)
        .border(
            iced::border::rounded(radius::of_height(HEIGHT))
                .width(1)
                .color(with_alpha(accent, 0.22)),
        )
}
