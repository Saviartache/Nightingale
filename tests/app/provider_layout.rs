use super::super::{provider_badge, settings};
use super::*;
use iced::widget::Toggler;
use uikit::layout::gap;

#[derive(Default)]
struct Labels(Vec<(String, Rectangle)>);

impl Operation for Labels {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn text(&mut self, _: Option<&Id>, bounds: Rectangle, text: &str) {
        self.0.push((text.to_owned(), bounds));
    }
}

#[tokio::test]
async fn provider_badges_align_captions_and_fit_full_names() {
    let renderer = renderer().await;
    let (_temp, model) = model();
    let track = Track {
        source_id: "playlist:example".into(),
        format: "flac".into(),
        ..Track::default()
    };
    let badges = model
        .providers
        .registered_remote()
        .chain([model.providers.local().unwrap()])
        .map(|p| p.badge(&track));
    for badge in badges.chain([model.providers.badge(&track)]) {
        for (mut panel, expected) in [
            (provider_badge::compact(badge), badge.label),
            (provider_badge::full(badge), badge.name),
        ] {
            let mut tree = Tree::new(panel.as_widget());
            let widget = panel.as_widget_mut();
            let node = widget.layout(&mut tree, &renderer, &Limits::new(Size::ZERO, AREA));
            let mut labels = Labels::default();
            widget.operate(&mut tree, Layout::new(&node), &renderer, &mut labels);
            let (caption, bounds) = labels.0.last().unwrap();
            assert_eq!(caption, expected);
            assert_eq!(node.size().height, 19.0);
            let start = if badge.icon.is_some() { 23.0 } else { 7.0 };
            assert_eq!(bounds.x, start, "{caption}");
            assert_eq!(bounds.center_y(), 9.5, "{caption}");
            assert!(node.size().width >= start + expected.chars().count() as f32 * 5.5 + 7.0);
        }
    }
}

fn settings_labels(renderer: &Renderer, model: &Model, area: Size) -> Labels {
    let mut panel = settings::view(model);
    let mut tree = Tree::new(panel.as_widget());
    let widget = panel.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, area));
    let mut labels = Labels::default();
    widget.operate(&mut tree, Layout::new(&node), renderer, &mut labels);
    labels
}

#[cfg(any(feature = "yandex", feature = "spotify"))]
#[tokio::test]
async fn disabled_services_open_their_own_sign_in_dialog() {
    let renderer = renderer().await;
    let (_temp, model) = model();
    let area = Size::new(892.0, 1600.0);
    let labels = settings_labels(&renderer, &model, area);
    let services = model
        .providers
        .registered_remote()
        .filter(|s| s.account().is_some());
    for service in services {
        let id = service.id();
        assert!(model.providers.is_disabled(id));
        let (_, button) = labels
            .0
            .iter()
            .skip_while(|(name, _)| name != service.name())
            .find(|(name, _)| name == "Войти")
            .expect("missing sign-in button");
        let (_, _, messages) = interact(
            &renderer,
            settings::view(&model),
            Target("Войти", Some(button.center())),
            Button::Left,
            area,
        );
        assert!(matches!(
            messages.as_slice(),
            [Msg::Dialog(Some(Dialog::Account(target, _)))] if *target == id
        ));
    }
}

#[tokio::test]
async fn provider_tiles_separate_rows_and_keep_switches_beside_titles() {
    let renderer = renderer().await;
    let (_temp, model) = model();
    for (width, columns) in [(640.0, 2), (892.0, 3)] {
        let area = Size::new(width, 1600.0);
        let labels = settings_labels(&renderer, &model, area);

        let total = model.providers.registered_remote().count();
        let active = model.providers.remote().count();
        let counter = uikit::badge::label(&format!("Включено · {active} из {total}"));
        assert!(labels.0.iter().any(|(label, _)| label == &counter));
        let mut labels = labels.0.iter();
        let mut row_top = 0.0;
        let mut bottom = 0.0_f32;
        for (index, service) in model.providers.registered_remote().enumerate() {
            let (_, title) = labels
                .find(|(name, _)| name == service.name())
                .expect("provider title");
            let (_, hint) = labels
                .find(|(text, _)| text == service.description())
                .expect("provider description");
            if index % columns == 0 {
                assert!(title.y >= bottom + gap::LG, "{}", service.name());
                row_top = title.y;
            }
            assert_eq!(title.y, row_top, "{}", service.name());
            assert_eq!(title.x, hint.x);
            assert!(hint.y >= title.y + title.height + gap::XS);
            bottom = bottom.max(hint.y + hint.height);

            let x = hint.x + hint.width - Toggler::<Msg>::DEFAULT_SIZE;
            let switch = Point::new(x, title.center_y());
            let (_, _, messages) = interact(
                &renderer,
                settings::view(&model),
                Target("provider switch", Some(switch)),
                Button::Left,
                area,
            );
            if service.unavailable_reason().is_some() {
                assert!(messages.is_empty(), "{}", service.name());
                assert!(model.providers.is_disabled(service.id()));
            } else {
                assert!(
                    matches!(
                        messages.as_slice(),
                        [Msg::Provider(id, enable)]
                            if *id == service.id() && *enable == model.providers.is_disabled(id)
                    ),
                    "{}",
                    service.name()
                );
            }
        }
    }
}

#[cfg(feature = "spotify")]
#[tokio::test]
async fn cancelling_browser_login_invalidates_late_results_and_clears_the_account() {
    use crate::app::account::Action;
    use crate::plugins::providers::SpotifyProvider;

    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let (provider, confirm) = SpotifyProvider::with_test_login();
    model.providers = Default::default();
    model.providers.register(provider).unwrap();
    model
        .providers
        .apply_disabled(&model.config.disabled_providers);
    let mut previous = None;
    for client_id in ["", "0123456789abcdef0123456789abcdef"] {
        let _ = model.update(Msg::Provider("spotify", true));
        let _ = model.update(Msg::Input(crate::app::Field::Token, client_id.into()));
        let task = model.update(Msg::Account(Action::SignIn));
        assert_eq!(task.units(), 1);
        assert!(model.dialog.is_none());
        if !client_id.is_empty() {
            assert!(
                !serde_json::to_string(&model.config)
                    .unwrap()
                    .contains(client_id)
            );
        }
        if let Some(revision) = previous {
            let _ = model.update(Msg::Account(Action::Cancel("spotify", revision)));
            let _ = model.update(Msg::Account(Action::Checked("spotify", revision, Ok(()))));
        }
        assert!(model.login.pending("spotify"));
        let (_, _, messages) = interact(
            &renderer,
            settings::view(&model),
            Target("Отменить", None),
            Button::Left,
            Size::new(892.0, 1600.0),
        );
        let [Msg::Account(Action::Cancel("spotify", revision))] = messages.as_slice() else {
            panic!("expected a cancellable Spotify login");
        };
        previous = Some(*revision);
        confirm();
        let _ = model.update(messages[0].clone());
        assert!(!model.login.pending("spotify"));
        let _ = model.update(Msg::Account(Action::Checked("spotify", *revision, Ok(()))));
        let service = model.providers.registered_service("spotify").unwrap();
        assert!(!service.account().unwrap().signed_in());
        assert!(model.providers.find("spotify").is_none());
    }
}
