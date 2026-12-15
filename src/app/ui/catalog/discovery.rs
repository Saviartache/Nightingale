use super::*;
use crate::app::{Scope, SearchQuery, artists};
use crate::plugins::providers::{CatalogItem, CatalogKind};
use iced::widget::{column, tooltip};

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../../tests/app/catalog/discovery_ui.rs"]
mod tests;

#[derive(Clone, Copy, PartialEq)]
struct Choice<T>(&'static str, T);

impl<T> std::fmt::Display for Choice<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

pub(in crate::app::ui) fn related(model: &Model, track: &Track) -> Option<View<'static>> {
    let provider = model.providers.find(&track.provider)?;
    let caps = provider.capabilities();
    let name = artists::primary(track).trim();
    let name = name.strip_suffix(" - Topic").unwrap_or(name);
    let mut links = Row::new().spacing(gap::SM);
    let mut available = false;
    for (label, kind, query) in [
        ("Найти артиста", CatalogKind::Artist, name),
        ("Найти альбом", CatalogKind::Album, track.album.trim()),
    ] {
        if caps.supports(kind) && !query.is_empty() && !query.contains("//") {
            let page = Page::Search(SearchQuery {
                text: query.into(),
                scope: Scope {
                    provider: Some(provider.id()),
                    kind: Some(kind),
                },
            });
            links = links.push(Button::secondary(label).hug().on_press(Msg::Navigate(page)));
            available = true;
        }
    }
    available.then(|| links.into())
}

pub(in crate::app::ui) fn scope(model: &Model) -> Option<View<'_>> {
    let scope = model.catalog.scope;
    let mut options = vec![Choice("Треки", None)];
    for (name, kind) in [
        ("Артисты", CatalogKind::Artist),
        ("Альбомы", CatalogKind::Album),
    ] {
        if model
            .providers
            .remote()
            .any(|p| p.capabilities().supports(kind))
        {
            options.push(Choice(name, Some(kind)));
        }
    }
    if options.len() == 1 {
        return None;
    }
    let active = options.iter().find(|c| c.1 == scope.kind).copied();
    let control = select(options, active, CONTROL_HEIGHT, move |Choice(_, kind)| {
        let provider = scope.provider.filter(|id| {
            model.providers.find(id).is_some_and(|p| {
                let caps = p.capabilities();
                kind.map_or(caps.search, |k| caps.supports(k))
            })
        });
        Msg::SearchScope(Scope { kind, provider })
    });
    Some(container(control).width(117).into())
}

pub(in crate::app::ui) fn source(model: &Model) -> Option<View<'_>> {
    let scope = model.catalog.scope;
    let mut options = vec![Choice("Все источники", None)];
    for service in model.providers.remote() {
        let caps = service.capabilities();
        if scope.kind.map_or(caps.search, |kind| caps.supports(kind)) {
            options.push(Choice(service.name(), Some(service.id())));
        }
    }
    if options.len() == 1 {
        return None;
    }
    let active = options.iter().find(|c| c.1 == scope.provider).copied();
    let control = select(
        options,
        active,
        CONTROL_HEIGHT,
        move |Choice(_, provider)| Msg::SearchScope(Scope { provider, ..scope }),
    );
    Some(container(control).width(164).into())
}

pub(super) fn items(model: &Model) -> View<'_> {
    let entries = &model.catalog.items;
    let range = model.range_for(entries.len());
    let mut list = viewport::rows(model, &range, TRACK_ROW);
    for (id, item) in &entries[range.clone()] {
        let symbol = match item.kind {
            CatalogKind::Artist => icons::ACCOUNT_MUSIC,
            CatalogKind::Album => icons::ALBUM,
        };
        let subtitle = (!item.subtitle.is_empty())
            .then(|| label(&item.subtitle, size::LEAD, LabelTone::Muted));
        let entry = row![
            icons::mark(symbol, font::ICON_SIZE),
            column![label(&item.title, size::TITLE, LabelTone::Normal), subtitle]
                .spacing(gap::XS)
                .width(Fill),
            model.providers.find(id).map(|p| Badge::accent(p.name())),
            icons::mark(glyph::CHEVRON_RIGHT, font::ICON_SIZE),
        ]
        .spacing(gap::MD)
        .align_y(Center);
        let open = Button::new(entry)
            .variant(ButtonVariant::Neutral)
            .width(Fill)
            .height(TRACK_ROW - gap::SM)
            .padding([0.0, gap::MD])
            .on_press(Msg::Navigate(Page::Browse(id, item.clone())));
        list = list.push(container(open).height(TRACK_ROW));
    }
    list = list.push(Space::new().height((entries.len() - range.end) as f32 * TRACK_ROW));
    tracks::finish(model, list)
}

pub(super) fn summary(model: &Model, id: &str, item: &CatalogItem) -> View<'static> {
    let catalog = &model.catalog;
    let mut result = Row::new().spacing(gap::SM).align_y(Center);
    if let Some(provider) = model.providers.find(id) {
        result = result.push(Badge::accent(provider.name()));
    }
    if item.kind == CatalogKind::Artist && !catalog.items.is_empty() && !catalog.tracks.is_empty() {
        for (tracks, name, count) in [
            (false, "Альбомы", catalog.items.len()),
            (true, "Треки", catalog.tracks.len()),
        ] {
            let switch = Button::new(text(format!("{name} · {count}")).size(size::LEAD))
                .variant(selected(tracks == catalog.show_tracks))
                .hug()
                .on_press(Msg::ShowTracks(tracks));
            result = result.push(switch);
        }
    } else {
        result = result.push(Badge::accent(
            (catalog.items.len() + catalog.tracks.len()).to_string(),
        ));
    }
    result.into()
}

pub(super) fn album_actions() -> View<'static> {
    let action = |symbol, title: &'static str, message| {
        tooltip(
            icons::button(symbol).on_press(message),
            title,
            tooltip::Position::Bottom,
        )
        .style(uikit::container::card)
        .padding(gap::SM)
    };
    row![
        action(
            glyph::SAVE,
            "Сохранить альбом как плейлист",
            Msg::Dialog(Some(Dialog::CopyPlaylist))
        ),
        action(
            icons::PLAYLIST_PLUS,
            "Добавить альбом в плейлист",
            Msg::Dialog(Some(Dialog::AddAlbum))
        ),
        action(
            glyph::PLUS,
            "Добавить альбом в очередь",
            Msg::Player(Player::AppendAlbum)
        ),
    ]
    .spacing(gap::SM)
    .into()
}
