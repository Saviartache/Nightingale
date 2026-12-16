use super::*;
use crate::app::mini::Badge;
use iced::{Theme, border};

pub(super) fn view(model: &Model, track: &Track) -> Option<View<'static>> {
    let format = track.format.trim();
    if format.is_empty() || format.len() > 8 || !format.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }

    let wave = &model.mini.waveform;
    let bitrate = track.bitrate_kbps().or(wave.bitrate_kbps);
    let rate = track.sample_rate_hz().or(wave.sample_rate_hz).or_else(|| {
        if model.player.active && !model.player.starting() {
            model.native.sample_rate()
        } else {
            None
        }
    });
    let value = reading(model.config.language, model.mini.badge, bitrate, rate);
    let corners = if value.is_some() {
        border::left(radius::CONTROL)
    } else {
        radius::CONTROL.into()
    };
    let format = cell(format.to_ascii_uppercase(), corners, true);
    let value = value.map(|s| cell(s, border::right(radius::CONTROL), false));
    let content = row![format, value].align_y(Center);
    if bitrate.is_none() || rate.is_none() {
        return Some(content.into());
    }
    Some(
        Button::new(content)
            .padding(0)
            .height(16)
            .on_press(Msg::MiniAction(Action::CycleBadge))
            .build()
            .style(uikit::button::tab(false))
            .into(),
    )
}

fn cell(value: String, corners: border::Radius, primary: bool) -> View<'static> {
    container(text(value).size(size::MICRO))
        .padding([1.0, gap::XS])
        .style(move |theme: &Theme| {
            let palette = theme.palette();
            let depth = if primary { surface::L4 } else { surface::L3 };
            let fill = ink::level(&palette, depth);
            let color = if primary {
                palette.text
            } else {
                ink::level(&palette, ink::SECONDARY)
            };
            container::Style::default()
                .color(color)
                .background(fill)
                .border(border::rounded(corners))
        })
        .into()
}

fn reading(lang: Language, mode: Badge, kbps: Option<u32>, hz: Option<u32>) -> Option<String> {
    let khz = hz.map(|rate| (rate + 500) / 1000);
    match (mode, kbps, khz) {
        (Badge::Both, Some(bits), Some(rate)) => Some(format!("{bits}/{rate}")),
        (Badge::Frequency, _, Some(rate)) | (_, None, Some(rate)) => {
            Some(format!("{rate} {}", lang.kilohertz()))
        }
        (_, Some(bits), _) => Some(bits.to_string()),
        (_, None, None) => None,
    }
}
