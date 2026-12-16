use super::*;
use crate::app::mini::Badge;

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
    let mut content = SplitBadge::new(format.to_ascii_uppercase()).compact();
    if let Some(value) = value {
        content = content.detail(value);
    }
    if bitrate.is_none() || rate.is_none() {
        return Some(content.into());
    }
    Some(
        Button::new(content)
            .ghost(false)
            .padding(0)
            .height(16)
            .on_press(Msg::MiniAction(Action::CycleBadge))
            .into(),
    )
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
