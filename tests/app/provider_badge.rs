use super::super::buttons::{click, model, renderer};
use super::super::{Msg, Player, TRACK_ROW, Track, catalog};
use iced::Background;
use iced::mouse::Button;
use uikit::ThemeType;
use uikit::color::contrast_ratio;
use uikit::widgets::tag;

#[tokio::test]
async fn badge_text_has_contrast_in_every_theme() {
    let (_temp, model) = model();
    let track = Track::default();
    let accents = model
        .providers
        .registered_remote()
        .chain([model.providers.local().unwrap()])
        .map(|p| {
            let badge = p.badge(&track);
            assert_eq!(badge.icon, p.icon(), "{}", p.name());
            assert_eq!(badge.accent, p.service_badge().accent, "{}", p.name());
            badge.accent
        });
    for accent in accents.chain([None]) {
        for theme in ThemeType::ALL {
            let style = tag::appearance(&theme.to_iced_theme(), super::accent(accent));
            let Some(Background::Color(fill)) = style.background else {
                panic!("missing badge fill");
            };
            let ratio = contrast_ratio(style.text_color.unwrap(), fill);
            assert!(ratio >= 4.5, "{accent:?} {theme:?}: {ratio}");
        }
    }
}

#[tokio::test]
async fn badges_preserve_case_row_spacing_and_play_their_track() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let tracks = [
        ("direct", "HTTPS"),
        ("local", "FLAC"),
        #[cfg(feature = "youtube")]
        ("youtube", "YouTube"),
    ];
    let mut previous: Option<f32> = None;
    for (index, (provider, caption)) in tracks.into_iter().enumerate() {
        model.catalog.tracks.push(Track {
            provider: provider.into(),
            format: "flac".into(),
            title: format!("Track {index}"),
            ..Track::default()
        });
        let (point, messages) = click(&renderer, catalog::view(&model), caption, Button::Left);
        assert!(matches!(messages.as_slice(), [Msg::Player(Player::Play(i))] if *i == index));
        if let Some(y) = previous {
            assert!((point.y - y - TRACK_ROW).abs() < 0.01);
        }
        previous = Some(point.y);
    }
}
