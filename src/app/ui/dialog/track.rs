use super::*;
use crate::plugins::providers::LOCAL_LIBRARY;
use uikit::widget::column;

pub(super) fn details<'a>(model: &'a Model, track: &'a Track) -> Modal<'a, Msg> {
    let panel = column![header(model, track), editor(track)].spacing(gap::SM);
    let mut modal = form(model, ScrollList::panel(panel).limited(360.0))
        .title(model.config.language.track_info())
        .max_width(690.0)
        .on_enter(Msg::Library(Library::Edit));
    if !track.artist.is_empty() {
        let page = Page::Artist(track.artist.clone());
        modal = modal.frame_icon(icons::ACCOUNT_MUSIC, Msg::Navigate(page));
    }
    if !track.album.is_empty() {
        let page = Page::Album(track.album.clone(), track.artist.clone());
        modal = modal.frame_icon(icons::ALBUM, Msg::Navigate(page));
    }
    let add = Dialog::Add(Box::new(track.clone()));
    modal = modal.frame_icon(icons::PLAYLIST_PLUS, Msg::Dialog(Some(add)));
    let provider = model.providers.find(&track.provider);
    if provider.is_some_and(|p| p.capabilities().external_link) {
        modal = modal.frame_icon(glyph::EXTERNAL_LINK, Msg::Library(Library::Original));
    }
    modal = file_actions(modal, &model.catalog.page, track);
    if let Some(provider) = provider {
        for (label, page) in catalog::related(model.config.language, provider, track) {
            modal = modal.frame_action(label, Msg::Navigate(page));
        }
    }
    modal
}

fn file_actions<'a>(mut modal: Modal<'a, Msg>, page: &Page, track: &Track) -> Modal<'a, Msg> {
    if track.provider != LOCAL_LIBRARY && track.local_path.is_none() {
        modal = modal.frame_icon(glyph::PAPERCLIP, Msg::Library(Library::Attach));
    }
    if let Page::Playlist(id, _) = page {
        let unlink = Library::Unlink(*id, track.id.clone());
        modal = modal.frame_icon(icons::PLAYLIST_MINUS, Msg::Library(unlink));
    }
    if track.local_path.is_some() {
        let remove = Dialog::Remove(Box::new(track.clone()));
        modal = modal.frame_icon(glyph::TRASH, Msg::Dialog(Some(remove)));
    }
    modal
}

fn header<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
    let lang = model.config.language;
    let info = format!(
        "{}   {}   {}",
        track.format,
        lang.quality(&track.quality),
        time(track.duration_ms)
    );
    row![
        cover(model, Some(track), 64.0),
        column![
            provider_badge::full(lang, model.providers.badge(track)),
            label(&track.title, size::TITLE, LabelTone::Normal),
            text(info).size(size::LEAD).wrapping(text::Wrapping::None),
        ]
        .spacing(gap::XS),
    ]
    .spacing(gap::SM)
    .align_y(Center)
    .into()
}

fn editor(track: &Track) -> View<'_> {
    column![
        TextInput::new("", &track.title)
            .on_input(|s| Msg::Input(Field::Title, s))
            .on_submit(Msg::Library(Library::Edit)),
        TextInput::new("", &track.artist)
            .on_input(|s| Msg::Input(Field::Artist, s))
            .on_submit(Msg::Library(Library::Edit)),
        TextInput::new("", &track.album)
            .on_input(|s| Msg::Input(Field::Album, s))
            .on_submit(Msg::Library(Library::Edit)),
    ]
    .spacing(gap::SM)
    .into()
}
