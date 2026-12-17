use super::super::{container, player};
use super::*;
use uikit::Theme;
use uikit::control::CONTROL_HEIGHT;
use uikit::layout::{Sizable, gap};
use uikit::tokens::type_scale;
use uikit::widgets::{Button as KitButton, Icon, Row};

const ACTIONS: &[char] = &[
    icons::SKIP_PREVIOUS,
    icons::PLAY,
    icons::PAUSE,
    icons::SKIP_NEXT,
    icons::SHUFFLE,
    icons::REPEAT,
    icons::REPEAT_ONCE,
    icons::VOLUME_HIGH,
    icons::VOLUME_OFF,
    icons::QUEUE,
    icons::LYRICS,
    icons::ARROW_COLLAPSE,
    icons::ARROW_EXPAND,
    glyph::FILE,
    glyph::BOLT,
    glyph::TRASH,
    glyph::COPY,
    glyph::PAPERCLIP,
    glyph::INFO_CIRCLE,
];

fn ink(frame: &image::RgbaImage, slot: u32) -> (u32, f32) {
    let side = frame.height();
    let (mut left, mut right, mut top, mut bottom) = (side, 0, side, 0);
    let (mut weight, mut moment) = (0, 0);
    for y in 0..side {
        for x in 0..side {
            let alpha = u32::from(frame[(slot * side + x, y)][3]);
            if alpha > 16 {
                left = left.min(x);
                right = right.max(x);
                top = top.min(y);
                bottom = bottom.max(y);
                weight += alpha;
                moment += alpha * y;
            }
        }
    }
    assert!(weight > 0, "missing icon in slot {slot}");
    let extent = (right - left).max(bottom - top) + 1;
    let center = moment as f32 / weight as f32 + 0.5;
    (extent, center - side as f32 / 2.0)
}

#[tokio::test]
async fn icon_buttons_match_their_neighbors_in_visible_size_and_alignment() {
    let mut renderer = renderer().await;
    let size = Size::new(CONTROL_HEIGHT * ACTIONS.len() as f32, CONTROL_HEIGHT);
    for scale in [1, 2] {
        let panel = Row::with_children(
            ACTIONS
                .iter()
                .map(|&s| KitButton::tool(s, Msg::Dismiss).into()),
        );
        let frame = render::snapshot(&mut renderer, panel.into(), size, &Theme::Light, scale);
        for (index, &symbol) in ACTIONS.iter().enumerate() {
            let (extent, offset) = ink(&frame, index as u32);
            assert!(
                extent.abs_diff(15 * scale) <= 1,
                "{symbol:?}: {extent}px at {scale}x"
            );
            if matches!(
                symbol,
                icons::QUEUE | icons::ARROW_COLLAPSE | icons::VOLUME_HIGH
            ) {
                assert!(offset.abs() < 1.0, "{symbol:?}: {offset}px at {scale}x");
            }
        }
    }
}

#[tokio::test]
async fn provider_icons_fit_their_slots_in_badges_and_navigation() {
    let mut renderer = renderer().await;
    let (_temp, model) = model();
    let symbols: Vec<_> = model
        .providers
        .registered_remote()
        .chain([model.providers.local().unwrap()])
        .map(|p| p.icon().expect("built-in provider icon"))
        .collect();
    let navigation = |symbol| Icon::new(symbol).w(gap::XL);
    let badge = |symbol| Icon::new(symbol).size(type_scale::BODY).w(gap::MD);
    let mut misaligned = Vec::new();
    for (side, target, mark) in [
        (19.0, 11, badge as fn(char) -> Icon),
        (uikit::font::ICON_SIZE, 15, navigation),
    ] {
        let size = Size::new(side * symbols.len() as f32, side);
        for scale in [1, 2] {
            let cells = symbols
                .iter()
                .map(|&s| container(mark(s)).center(side).into());
            let panel = Row::with_children(cells).into();
            let frame = render::snapshot(&mut renderer, panel, size, &Theme::Light, scale);
            for (index, &symbol) in symbols.iter().enumerate() {
                let (extent, offset) = ink(&frame, index as u32);
                if extent.abs_diff(target * scale) > 2 || offset.abs() > 1.5 * scale as f32 {
                    misaligned.push((symbol, target * scale, extent, offset));
                }
            }
        }
    }
    assert!(misaligned.is_empty(), "{misaligned:?}");
}

#[tokio::test]
async fn player_queue_and_mini_buttons_share_the_volume_center_and_dispatch_separately() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.push(remote_track());
    let press = |symbol: char| {
        click(
            &renderer,
            player::bar(&model),
            &symbol.to_string(),
            Button::Left,
        )
    };
    let (volume, _) = press(icons::VOLUME_HIGH);
    let (queue, messages) = press(icons::QUEUE);
    assert!(matches!(messages.as_slice(), [Msg::Navigate(Page::Queue)]));
    let (lyrics, messages) = press(icons::LYRICS);
    assert!(matches!(messages.as_slice(), [Msg::ToggleLyrics]));
    let (mini, messages) = press(icons::ARROW_COLLAPSE);
    assert!(matches!(messages.as_slice(), [Msg::Mini]));
    assert_eq!(queue.y, volume.y);
    assert_eq!(mini.y, queue.y);
    assert_eq!(lyrics.y, queue.y);
    assert_eq!(lyrics.x - queue.x, CONTROL_HEIGHT + gap::SM);
    assert_eq!(mini.x - lyrics.x, CONTROL_HEIGHT + gap::SM);
}
