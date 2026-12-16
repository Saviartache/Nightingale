use super::*;
use crate::i18n::Language;
use crate::storage::LineEffects;

#[tokio::test]
async fn live_mixer_combines_effects_and_resets_only_the_lines() {
    let renderer = renderer().await;
    for lang in Language::ALL {
        let (_temp, mut model) = expanded();
        model.config.language = lang;
        model.config.pixel_grid.glow = 1.7;
        let original = model.config.pixel_grid;
        let tap = |model: &mut Model, label: &str| {
            let panel = fullscreen::view(model, 0.0);
            let (_, messages) = click(&renderer, panel, label, Button::Left);
            let [msg]: [_; 1] = messages.try_into().expect("single mixer action");
            let _ = model.update(msg);
        };
        tap(&mut model, lang.effects());
        assert!(model.fullscreen.effects_open);
        tap(&mut model, lang.blur());
        tap(&mut model, lang.trails());
        let fx = model.config.pixel_grid.effects;
        assert!(fx.blur > 0.0 && fx.trails > 0.0);
        tap(&mut model, lang.blur());
        assert_eq!(
            model.config.pixel_grid.effects,
            LineEffects { blur: 0.0, ..fx }
        );
        tap(&mut model, &glyph::UNDO.to_string());
        assert_eq!(model.config.pixel_grid, original);
        tap(&mut model, &glyph::CLOSE.to_string());
        assert!(!model.fullscreen.effects_open && model.fullscreen.open());
    }
}

#[tokio::test]
async fn small_window_can_scroll_the_mixer_and_dismiss_it_outside() {
    let renderer = renderer().await;
    let (_temp, mut model) = expanded();
    let press = |model: &mut Model, target: Target<'_>| {
        let panel = fullscreen::view(model, 0.0);
        let (_, captured, messages) = interact(&renderer, panel, target, Button::Left, COMPACT);
        assert!(captured);
        let [msg]: [_; 1] = messages.try_into().expect("single mixer action");
        let _ = model.update(msg);
    };
    press(&mut model, Target("FX", None));
    let panel = fullscreen::view(&model, 0.0);
    let (window, body) = measure(&renderer, panel, COMPACT).queue.unwrap();
    assert!(window.height > 0.0 && window.height < body.height);
    assert!(window.y + window.height <= COMPACT.height);
    press(&mut model, Target("outside", Some(Point::new(60.0, 40.0))));
    assert!(!model.fullscreen.effects_open && model.fullscreen.open());
}

#[tokio::test]
async fn every_line_control_changes_only_its_own_setting() {
    let renderer = renderer().await;
    let (_temp, mut model) = expanded();
    let _ = model.update(Msg::Screen(Action::ToggleEffects));
    let lang = model.config.language;
    let labels = render::labels(&renderer, fullscreen::view(&model, 0.0), AREA);
    for (label, key) in [
        (lang.thickness(), "thickness"),
        (lang.line_spacing(), "spacing"),
        (lang.detail(), "detail"),
        (lang.delay(), "delay_ms"),
        (lang.trails(), "trails"),
        (lang.echo(), "echo"),
        (lang.blur(), "blur"),
        (lang.bloom(), "bloom"),
        (lang.prism(), "prism"),
        (lang.spectrum(), "spectrum"),
        (lang.outline(), "outline"),
        (lang.sparkle(), "sparkle"),
        (lang.mirror(), "mirror"),
        (lang.twist(), "twist"),
        (lang.pulse(), "pulse"),
        (lang.glitch(), "glitch"),
    ] {
        let (_, rect) = labels.0.iter().find(|(name, _)| name == label).unwrap();
        let target = Target(
            label,
            Some(Point::new(rect.x + 98.0, rect.center_y() + 21.0)),
        );
        let panel = fullscreen::view(&model, 0.0);
        let (_, captured, messages) = interact(&renderer, panel, target, Button::Left, AREA);
        assert!(captured, "{label}");
        let [msg]: [_; 1] = messages.try_into().expect("single slider action");
        let mut before = serde_json::to_value(model.config.pixel_grid.effects).unwrap();
        let _ = model.update(msg);
        let after = serde_json::to_value(model.config.pixel_grid.effects).unwrap();
        assert_ne!(before[key], after[key], "{label}");
        before[key] = after[key].clone();
        assert_eq!(before, after);
    }
}

#[tokio::test]
async fn choosing_a_preset_and_returning_to_default_preserves_grid_settings() {
    let renderer = renderer().await;
    let (_temp, mut model) = expanded();
    let _ = model.update(Msg::Screen(Action::ToggleEffects));
    model.config.pixel_grid.density = 1.4;
    let original = model.config.pixel_grid;
    for (offset, active) in [(48.0, true), (12.0, false)] {
        let change = choose_preset(&renderer, fullscreen::view(&model, 0.0), offset);
        let _ = model.update(change);
        let fx = model.config.pixel_grid.effects;
        assert_eq!(fx.trails > 0.0 && fx.spectrum > 0.0, active);
        assert!(model.fullscreen.effects_open);
    }
    assert_eq!(model.config.pixel_grid, original);
}

fn choose_preset(renderer: &Renderer, mut view: View<'_>, offset: f32) -> Msg {
    let mut tree = Tree::new(view.as_widget());
    let widget = view.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, AREA));
    let layout = Layout::new(&node);
    let position = Point::new(AREA.width - 128.0, 90.0);
    let mut messages = Vec::new();
    widget.update(
        &mut tree,
        &Event::Mouse(Mouse::ButtonPressed(Button::Left)),
        layout,
        Cursor::Available(position),
        renderer,
        &mut clipboard::Null,
        &mut Shell::new(&mut messages),
        &node.bounds(),
    );
    let mut overlay = widget
        .overlay(
            &mut tree,
            layout,
            renderer,
            &node.bounds(),
            iced::Vector::ZERO,
        )
        .expect("preset menu");
    let menu = overlay.as_overlay_mut();
    let menu_node = menu.layout(renderer, AREA);
    let mut list = &menu_node;
    while list.size() == AREA {
        list = list.children().first().expect("menu inside overlay group");
    }
    let bounds = list.bounds();
    let position = Point::new(bounds.center_x(), bounds.y + offset);
    for event in [
        Mouse::CursorMoved { position },
        Mouse::ButtonPressed(Button::Left),
    ] {
        menu.update(
            &Event::Mouse(event),
            Layout::new(&menu_node),
            Cursor::Available(position),
            renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
        );
    }
    let [msg]: [_; 1] = messages.try_into().expect("single preset selection");
    msg
}
