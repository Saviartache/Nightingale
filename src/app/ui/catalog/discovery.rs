use super::*;
use crate::app::{Scope, SearchQuery, artists};
use crate::plugins::providers::{CatalogItem, CatalogKind, MusicProvider};
use uikit::widgets::tooltip;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../../tests/app/catalog/discovery_ui.rs"]
mod tests;

pub(in crate::app::ui) fn related(
    lang: Language,
    provider: &dyn MusicProvider,
    track: &Track,
) -> impl Iterator<Item = (&'static str, Page)> {
    let caps = provider.capabilities();
    let name = artists::primary(track).trim();
    let name = name.strip_suffix(" - Topic").unwrap_or(name);
    [
        (lang.find_artist(), CatalogKind::Artist, name),
        (lang.find_album(), CatalogKind::Album, track.album.trim()),
    ]
    .into_iter()
    .filter(move |(_, kind, query)| {
        caps.supports(*kind) && !query.is_empty() && !query.contains("//")
    })
    .map(move |(label, kind, query)| {
        let page = Page::Search(SearchQuery {
            text: query.into(),
            scope: Scope {
                provider: Some(provider.id()),
                kind: Some(kind),
            },
        });
        (label, page)
    })
}

pub(in crate::app::ui) fn search_kind(model: &Model) -> Option<View<'_>> {
    let lang = model.config.language;
    let mut options = vec![(None, lang.tracks())];
    for (name, kind) in [
        (lang.artists(), CatalogKind::Artist),
        (lang.albums(), CatalogKind::Album),
    ] {
        if model
            .providers
            .remote()
            .any(|p| p.capabilities().supports(kind))
        {
            options.push((Some(kind), name));
        }
    }
    if options.len() == 1 {
        return None;
    }
    let control = Select::keyed(options, Some(model.catalog.search_kind), Msg::SearchKind);
    Some(container(control).width(117).into())
}

fn service_badge(model: &Model, id: &str) -> Option<View<'static>> {
    let provider = model.providers.find(id)?;
    Some(provider_badge::compact(
        model.config.language,
        provider.service_badge(),
    ))
}

pub(super) fn items(model: &Model) -> View<'_> {
    let entries = &model.catalog.items;
    let range = model.range_for(entries.len());
    let rows = entries[range.clone()].iter().map(|(id, item)| {
        let symbol = match item.kind {
            CatalogKind::Artist => icons::ACCOUNT_MUSIC,
            CatalogKind::Album => icons::ALBUM,
        };
        media::tracks::collection(
            symbol,
            &item.title,
            &item.subtitle,
            service_badge(model, id),
            glyph::CHEVRON_RIGHT,
            Msg::Navigate(Page::Browse(id, item.clone())),
        )
    });
    let list = viewport::rows(model, &range, entries.len(), TRACK_ROW, rows);
    tracks::finish(model, list)
}

pub(super) fn summary(model: &Model, id: &str, item: &CatalogItem) -> View<'static> {
    let catalog = &model.catalog;
    let lang = model.config.language;
    let mut result = action_row![service_badge(model, id)];
    if item.kind == CatalogKind::Artist && !catalog.items.is_empty() && !catalog.tracks.is_empty() {
        let labels = [
            (lang.albums(), Some(catalog.items.len())),
            (lang.tracks(), Some(catalog.tracks.len())),
        ];
        let tabs = uikit::widgets::Tabs::counted(labels, usize::from(catalog.show_tracks))
            .on_select(|index| Msg::ShowTracks(index == 1));
        result = result.push(tabs);
    } else {
        result = result.push(Badge::accent(
            (catalog.items.len() + catalog.tracks.len()).to_string(),
        ));
    }
    result.into()
}

pub(super) fn album_actions(lang: Language) -> View<'static> {
    let action = |symbol, title: &'static str, message| {
        Button::icon(symbol)
            .on_press(message)
            .hint(title, tooltip::Position::Bottom)
    };
    row![
        action(
            glyph::SAVE,
            lang.save_album(),
            Msg::Dialog(Some(Dialog::CopyPlaylist))
        ),
        action(
            icons::PLAYLIST_PLUS,
            lang.add_album(),
            Msg::Dialog(Some(Dialog::AddAlbum))
        ),
        action(
            glyph::PLUS,
            lang.queue_album(),
            Msg::Player(Player::AppendAlbum)
        ),
    ]
    .spacing(gap::SM)
    .into()
}
