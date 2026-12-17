use super::super::{Button as KitButton, ButtonVariant, container};
use super::*;
use uikit::ThemeType;

const SIZE: Size = Size::new(120.0, 42.0);

fn key(variant: ButtonVariant, enabled: bool) -> View<'static> {
    let button = KitButton::primary("OK")
        .variant(variant)
        .width(uikit::Fill)
        .on_press_maybe(enabled.then_some(Msg::Dismiss));
    container(button)
        .width(uikit::Fill)
        .height(uikit::Fill)
        .into()
}

#[tokio::test]
async fn light_keys_have_a_solid_face_and_move_on_press_without_resizing() {
    check_keys(ThemeType::LightBlue).await;
}

#[tokio::test]
async fn dark_keys_have_a_solid_face_and_move_on_press_without_resizing() {
    check_keys(ThemeType::Dark).await;
}

async fn check_keys(mode: ThemeType) {
    let mut renderer = renderer().await;
    let theme = mode.to_iced_theme();
    let over = Cursor::Available(Point::new(100.0, 12.0));
    for variant in [
        ButtonVariant::Primary,
        ButtonVariant::Secondary,
        ButtonVariant::Neutral,
        ButtonVariant::Positive,
        ButtonVariant::Danger,
        ButtonVariant::Caution,
    ] {
        let [(rest, _), (hover, _), (down, _), (up, _)] = render::snapshots_with_mouse(
            &mut renderer,
            key(variant, true),
            SIZE,
            &theme,
            1,
            [
                (0, Cursor::Unavailable, None),
                (1, over, None),
                (2, over, Some(Mouse::ButtonPressed(Button::Left))),
                (3, over, Some(Mouse::ButtonReleased(Button::Left))),
            ],
        );
        assert_eq!(rest[(12, 12)], rest[(104, 12)], "{variant:?}");
        assert_eq!(rest[(12, 12)][3], 255, "{variant:?}");
        assert_eq!(rest[(60, 37)][3], 255, "{variant:?}");
        assert_ne!(rest[(12, 12)], hover[(12, 12)]);
        assert_ne!(hover[(12, 12)], down[(12, 12)]);
        assert_eq!(down[(60, 0)][3], 0);
        assert_eq!(down[(60, 1)][3], 0);
        assert_eq!(down[(60, 2)][3], 255);
        assert!(hover == up, "{variant:?} did not return to hover");
        let disabled = render::snapshot(&mut renderer, key(variant, false), SIZE, &theme, 1);
        assert_eq!(disabled[(60, 37)][3], 0);
    }
}

#[tokio::test]
async fn primary_is_solid_and_centers_its_label_in_every_theme() {
    let mut renderer = renderer().await;
    for mode in ThemeType::ALL {
        let theme = mode.to_iced_theme();
        let frame = render::snapshot(
            &mut renderer,
            key(ButtonVariant::Primary, true),
            SIZE,
            &theme,
            2,
        );
        let filled = |x| frame[(x, 22)];
        assert_eq!(filled(24), filled(210), "{mode:?}");
        assert_eq!(frame[(120, 74)][3], 255, "{mode:?}");
        let mut ink = (80..160).filter(|&x| (18..54).any(|y| frame[(x, y)] != filled(24)));
        let center = (ink.next().unwrap() + ink.next_back().unwrap()).div_ceil(2);
        assert!(center.abs_diff(120) <= 2, "{mode:?} at {center}");
    }
}

#[tokio::test]
async fn toolbar_icons_stay_backgroundless_in_both_modes() {
    let mut renderer = renderer().await;
    for mode in [ThemeType::LightPurple, ThemeType::Dark] {
        let theme = mode.to_iced_theme();
        let panel = container(KitButton::tool(glyph::SEARCH, Msg::Find))
            .width(40)
            .height(40);
        let over = Cursor::Available(Point::new(6.0, 6.0));
        let [(rest, _), (hover, _)] = render::snapshots(
            &mut renderer,
            panel.into(),
            Size::new(40.0, 40.0),
            &theme,
            1,
            [(0, Cursor::Unavailable), (1, over)],
        );
        assert_eq!(rest[(6, 6)][3], 0);
        assert!(hover[(6, 6)][3] > 0);
        assert_eq!(hover[(18, 37)][3], 0);
    }
}

#[tokio::test]
async fn selected_ghost_marks_the_icon_without_adding_a_face() {
    let mut renderer = renderer().await;
    let theme = ThemeType::LightPurple.to_iced_theme();
    let icon = |active, enabled: bool| {
        KitButton::icon(icons::STAR)
            .ghost(active)
            .on_press_maybe(enabled.then_some(Msg::Dismiss))
    };
    let side = uikit::control::CONTROL_HEIGHT;
    let area = Size::new(side, side);
    let mut frame = |active, enabled| {
        render::snapshot(&mut renderer, icon(active, enabled).into(), area, &theme, 1)
    };
    let plain = frame(false, true);
    let selected = frame(true, true);
    let disabled = frame(true, false);
    for image in [&plain, &selected, &disabled] {
        assert_eq!(image[(8, 8)][3], 0);
    }
    assert_ne!(plain[(18, 18)], selected[(18, 18)]);
    assert!(disabled[(18, 18)][3] < selected[(18, 18)][3]);
    let (_, captured, messages) = interact(
        &renderer,
        icon(true, false).into(),
        Target("disabled", Some(Point::new(18.0, 18.0))),
        Button::Left,
        area,
    );
    assert!(!captured && messages.is_empty());
}
