use super::super::sidebar::view as sidebar;
use super::*;
use crate::app::service_order::tests::Service;
use uikit::Vector;

#[tokio::test]
async fn expanded_services_scroll_to_the_last_provider_and_collapse_to_the_active_one() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.providers = Default::default();
    for id in ["Alpha", "Beta", "Delta", "Echo", "Foxtrot", "Golf", "Zulu"] {
        model.providers.register(Service(id, id)).unwrap();
    }
    let last = *model.sidebar_services().last().unwrap();
    let (label, id) = (last.name(), last.id());
    for action in ["Все сервисы", label, "Свернуть"] {
        let (_, actions) = click(&renderer, sidebar(&model).unwrap(), action, Button::Left);
        let [message] = actions.try_into().expect("single navigation action");
        let _ = model.update(message);
        if action == label {
            assert_eq!(model.catalog.target().service_id(), Some(id));
            let _ = model.update(Msg::ShowLoading(model.catalog.generation));
        }
    }
    let selected = row(&renderer, &model, label);
    let (history, _) = click(&renderer, sidebar(&model).unwrap(), "История", Button::Left);
    assert!(selected.y < history.y && history.y < AREA.height);
}

fn services() -> (tempfile::TempDir, Model, uikit::Task<Msg>) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, startup) = Arc::new(boot).start().unwrap();
    model.providers = Default::default();
    for service in [Service("first", "Spotify"), Service("second", "Hitmo")] {
        model.providers.register(service).unwrap();
    }
    (temp, model, startup)
}

fn row(renderer: &Renderer, model: &Model, label: &str) -> Point {
    let (point, messages) = click(renderer, sidebar(model).unwrap(), label, Button::Left);
    assert!(matches!(
        messages.as_slice(),
        [Msg::Navigate(Page::Service(_))]
    ));
    point
}

#[cfg(feature = "hitmo")]
#[tokio::test]
async fn clicking_a_service_and_home_reuses_the_search_field_and_kind() {
    use crate::app::Field;
    use crate::plugins::providers::CatalogKind;

    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let kind = Some(CatalogKind::Album);
    let _ = model.update(Msg::SearchKind(kind));
    let _ = model.update(Msg::Input(Field::Search, "Луна".into()));
    let name = model.providers.find("hitmo").unwrap().name();
    for (label, provider) in [(name, Some("hitmo")), ("Главная", None)] {
        let (_, actions) = click(&renderer, sidebar(&model).unwrap(), label, Button::Left);
        let [action]: [_; 1] = actions.try_into().expect("single tab click");
        let _ = model.update(action);
        let _ = model.update(Msg::ShowLoading(model.catalog.generation));
        let Page::Search(query) = &model.catalog.page else {
            panic!("expected a search");
        };
        assert_eq!(query.text, "Луна");
        assert_eq!(query.scope.provider, provider);
        assert_eq!(query.scope.kind, kind);
    }
}

fn gesture(
    renderer: &Renderer,
    model: &Model,
    events: impl IntoIterator<Item = (Mouse, Point)>,
    menu_choice: Option<f32>,
) -> Vec<Msg> {
    let mut view = sidebar(model).unwrap();
    let mut tree = Tree::new(view.as_widget());
    let widget = view.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, AREA));
    let layout = Layout::new(&node);
    let mut messages = Vec::new();
    for (event, position) in events {
        widget.update(
            &mut tree,
            &Event::Mouse(event),
            layout,
            Cursor::Available(position),
            renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
            &layout.bounds(),
        );
    }
    if let Some(fraction) = menu_choice {
        assert!(messages.is_empty(), "right click must only open the menu");
        let mut overlay = widget
            .overlay(&mut tree, layout, renderer, &layout.bounds(), Vector::ZERO)
            .expect("missing service menu");
        let menu = overlay.as_overlay_mut();
        let node = menu.layout(renderer, AREA);
        let mut panel = &node;
        while panel.size() == AREA {
            panel = &panel.children()[0];
        }
        let bounds = panel.bounds();
        let position = Point::new(bounds.center_x(), bounds.y + bounds.height * fraction);
        for event in [
            Mouse::CursorMoved { position },
            Mouse::ButtonPressed(Button::Left),
        ] {
            menu.update(
                &Event::Mouse(event),
                Layout::new(&node),
                Cursor::Available(position),
                renderer,
                &mut clipboard::Null,
                &mut Shell::new(&mut messages),
            );
        }
    }
    messages
}

#[tokio::test]
async fn dragging_reorders_services_without_navigation_and_can_be_cancelled() {
    let renderer = renderer().await;
    let (_temp, mut model, _startup) = services();
    let top = row(&renderer, &model, "Hitmo");
    let bottom = row(&renderer, &model, "Spotify");
    assert!(top.y < bottom.y);
    let drag = |end| {
        [
            (Mouse::ButtonPressed(Button::Left), top),
            (Mouse::CursorMoved { position: bottom }, bottom),
            (Mouse::CursorMoved { position: end }, end),
            (Mouse::ButtonReleased(Button::Left), end),
        ]
    };
    assert!(gesture(&renderer, &model, drag(top), None).is_empty());
    let outside = Rectangle::with_size(AREA).center();
    assert!(gesture(&renderer, &model, drag(outside), None).is_empty());
    let moved = gesture(&renderer, &model, drag(bottom), None);
    assert!(matches!(
        moved.as_slice(),
        [Msg::MoveService("second", "first")]
    ));
    let _ = model.update(moved.into_iter().next().unwrap());
    assert_eq!(row(&renderer, &model, "Spotify").y, top.y);
    assert_eq!(row(&renderer, &model, "Hitmo").y, bottom.y);
}

#[tokio::test]
async fn service_menu_resets_order_and_disables_only_the_clicked_plugin() {
    let renderer = renderer().await;
    let (_temp, mut model, _startup) = services();
    let _ = model.update(Msg::MoveService("second", "first"));
    let select = |model: &Model, fraction| {
        let point = row(&renderer, model, "Spotify");
        let events = [
            (Mouse::ButtonPressed(Button::Right), point),
            (Mouse::ButtonReleased(Button::Right), point),
        ];
        gesture(&renderer, model, events, Some(fraction))
    };
    let reset = select(&model, 0.5);
    assert!(matches!(reset.as_slice(), [Msg::ResetServiceOrder]));
    let _ = model.update(reset.into_iter().next().unwrap());
    let disable = select(&model, 0.75);
    assert!(matches!(
        disable.as_slice(),
        [Msg::Provider("first", false)]
    ));
    let _ = model.update(disable.into_iter().next().unwrap());
    assert!(model.providers.find("first").is_none());
    assert!(model.providers.find("second").is_some());
}
