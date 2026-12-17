use super::{MenuItem, Model, Msg, Page, ROW_HEIGHT, View, icons, navigation};
use crate::plugins::providers::MusicProvider;
use uikit::widgets::ReorderList;

pub(super) fn view<'a>(model: &Model, services: Vec<&'a dyn MusicProvider>) -> View<'a> {
    let lang = model.config.language;
    let custom = !model.config.service_order.is_empty();
    let rows = services.into_iter().map(|service| {
        let id = service.id();
        let row = navigation(
            model,
            service.icon().unwrap_or(icons::MUSIC_NOTE),
            Page::Service(id),
            lang.provider(service.name()),
        );
        (id, row)
    });
    ReorderList::new(
        ROW_HEIGHT,
        rows,
        |id| Msg::Navigate(Page::Service(id)),
        Msg::MoveService,
    )
    .context_menu(200.0, move |keys, index, actions| {
        let id = keys[index];
        if index > 0 {
            actions.push(MenuItem(
                lang.move_up(),
                Msg::MoveService(id, keys[index - 1]),
            ));
        }
        if let Some(&next) = keys.get(index + 1) {
            actions.push(MenuItem(lang.move_down(), Msg::MoveService(id, next)));
        }
        if custom {
            actions.push(MenuItem(lang.alphabetical(), Msg::ResetServiceOrder));
        }
        actions.push(MenuItem(lang.disable_plugin(), Msg::Provider(id, false)));
    })
    .into()
}
