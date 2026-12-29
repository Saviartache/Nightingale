mod refusal;
mod track;

use super::super::quality::Selection;
use super::*;
use crate::app::catalog::Filter;
use crate::downloads::Bulk;
use std::sync::Arc;
use uikit::keyboard::{Modifiers, key::Named};
use uikit::widgets::{Choice, Modal, column};

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/dialog.rs"]
mod tests;

pub(super) fn show<'a>(model: &'a Model, dialog: &'a Dialog, radius: f32) -> View<'a> {
    let action = Msg::Library;
    let lang = model.config.language;
    let mut modal = match dialog {
        Dialog::Update(version) => {
            let versions = format!("Nightingale v{} → v{version}", env!("CARGO_PKG_VERSION"));
            form(model, Label::title(versions))
                .title(lang.update_confirm())
                .on_enter(Msg::Updates(crate::app::updates::Action::Install))
                .on_backdrop(Msg::Dialog(None))
        }
        Dialog::Account(id, token) => account(model, id, token),
        Dialog::Refused(id, refusal) => refusal::view(model, id, *refusal),
        Dialog::Playlist => playlist(model, lang.new_playlist(), Library::Create),
        Dialog::SmartPlaylist => playlist(model, lang.new_smart_playlist(), Library::CreateSmart),
        Dialog::Artists => form(model, catalog::artists(model))
            .title(lang.artist())
            .shortcut(Modifiers::ALT, Named::F2, Msg::Filter(Filter::Reset)),
        Dialog::CopyPlaylist => playlist(model, lang.save_playlist(), Library::CopyPlaylist),
        Dialog::Add(_) | Dialog::AddAlbum => {
            form(model, playlists(model)).title(lang.add_to_playlist())
        }
        Dialog::BaseUrl(id, value) => base_url(model, id, value),
        Dialog::Link => link(model),
        Dialog::Quality(options, choice) => quality(model, options, *choice),
        Dialog::Details(track) => track::details(model, track),
        Dialog::DeletePlaylist(id) => {
            let playlist = match &model.catalog.page {
                Page::Playlist(open, name) | Page::Smart(open, name) if open == id => {
                    Some(Ellipsis::new(name, size::TITLE, LabelTone::Normal))
                }
                _ => None,
            };
            form(model, playlist)
                .title(lang.delete_playlist())
                .tone(Tone::Danger)
                .on_enter(action(Library::Delete(*id)))
        }
        Dialog::ClearHistory => form(model, Space::new())
            .title(lang.clear_history())
            .tone(Tone::Danger)
            .on_enter(action(Library::ClearHistory)),
        Dialog::CancelDownloads => form(model, Space::new())
            .title(format!("{}?", lang.cancel_downloads()))
            .tone(Tone::Danger)
            .on_enter(Msg::Transfer(Transfer::All(Bulk::Cancel))),
        Dialog::Remove(track) => form(
            model,
            Ellipsis::new(&track.title, size::TITLE, LabelTone::Normal),
        )
        .title(lang.remove_copy())
        .tone(Tone::Danger)
        .on_enter(action(Library::Remove(track.id.clone()))),
        Dialog::Restore => form(
            model,
            Ellipsis::new(lang.restore_warning(), size::LEAD, LabelTone::Normal),
        )
        .title(lang.restore_library())
        .tone(Tone::Caution)
        .on_enter(action(Library::Restore)),
    };
    // The refusal dialog already explains the notice behind it.
    if matches!(model.notice, Some((true, _))) && !matches!(dialog, Dialog::Refused(..)) {
        modal = modal.frame_action(lang.dismiss_error(), Msg::Dismiss);
    }
    // The character frame sits farther inside the panel vertically than horizontally.
    modal
        .padding([gap::XL, 18.0])
        .rounded(radius)
        .on_close(Msg::Dialog(None))
        .into()
}

fn playlist<'a>(model: &'a Model, title: &str, action: Library) -> Modal<'a, Msg> {
    let submit = Msg::Library(action);
    let field = TextInput::new("", &model.playlist_name)
        .id("playlist-name")
        .on_input(|s| Msg::Input(Field::Playlist, s))
        .on_submit(submit.clone());
    form(model, field).title(title).on_enter(submit)
}

fn playlists(model: &Model) -> View<'_> {
    if model.catalog.playlists.len() == model.catalog.smart.len() {
        return Label::muted(model.config.language.create_playlist_first()).into();
    }
    let entries = model.catalog.playlists.iter().filter_map(|(id, name)| {
        if model.catalog.smart.contains_key(id) {
            return None;
        }
        Some(
            Choice::option(name, false)
                .on_press(Msg::Library(Library::Add(*id)))
                .into(),
        )
    });
    ScrollList::panel(Column::with_children(entries).spacing(gap::SM))
        .limited(260.0)
        .into()
}

fn form<'a>(model: &'a Model, content: impl Into<View<'a>>) -> Modal<'a, Msg> {
    let mut body = Column::new().push(content).spacing(gap::SM);
    if let Some((true, reason)) = &model.notice {
        body = body.push(notice_panel(model.config.language, true, reason, None));
    }
    Modal::new(body)
}

fn base_url<'a>(model: &'a Model, id: &str, value: &'a str) -> Modal<'a, Msg> {
    let lang = model.config.language;
    let provider = model.providers.registered_service(id);
    let name = provider.map_or(lang.service(), |p| lang.provider(p.name()));
    let default = provider
        .and_then(|p| p.default_base_url())
        .unwrap_or_default();
    let apply = Msg::Preference(crate::app::preferences::Action::ApplyBaseUrl);
    let address = TextInput::new("", value)
        .id("provider-url")
        .on_input(|s| Msg::Input(Field::BaseUrl, s))
        .on_submit(apply.clone());
    form(model, address)
        .title(format!("{} · {name}", lang.base_url()))
        .on_enter(apply)
        .frame_action(
            lang.reset_default(),
            Msg::Input(Field::BaseUrl, default.into()),
        )
}

fn account<'a>(model: &'a Model, id: &str, token: &'a str) -> Modal<'a, Msg> {
    use crate::app::account::Action;

    let lang = model.config.language;
    let service = model.providers.registered_service(id);
    let name = service.map_or(lang.service(), |p| lang.provider(p.name()));
    let browser = service
        .and_then(|p| p.account())
        .is_some_and(|a| a.browser_sign_in());
    let submit = Msg::Account(Action::SignIn);
    let field = TextInput::new("", token)
        .id("provider-token")
        .secure(id != "spotify")
        .on_input(|s| Msg::Input(Field::Token, s))
        .on_submit(submit.clone());
    let help = if id == "spotify" {
        lang.developer_portal()
    } else {
        lang.token_help()
    };
    let hint = match id {
        "spotify" => lang.client_id_optional(),
        _ if browser && token.trim().is_empty() => lang.enter_to_sign_in(),
        _ => lang.oauth_token(),
    };
    form(model, field)
        .title(format!("{name} · {hint}"))
        .on_enter(submit)
        .frame_action(help, Msg::Account(Action::OAuth))
}

fn link(model: &Model) -> Modal<'_, Msg> {
    let lang = model.config.language;
    let add = Msg::Library(Library::Link(false));
    let raw = model.link.trim();
    let page = Page::from_link(&model.providers, raw);
    let download = raw.is_empty()
        || page.is_none()
            && model
                .providers
                .track_link(raw)
                .is_ok_and(|track| model.can_download(&track));
    let input = TextInput::new("", &model.link)
        .id("track-link")
        .on_input(|s| Msg::Input(Field::Link, s))
        .on_submit(add.clone());
    let title = match page {
        Some(page) if page.is_album() => lang.open_album(),
        Some(Page::Browse(..)) => lang.open_artist(),
        Some(_) => lang.open_playlist(),
        None => lang.add_to_playlist(),
    };
    let modal = form(model, input).title(title).on_enter(add);
    if download {
        modal.frame_action(lang.download(), Msg::Library(Library::Link(true)))
    } else {
        modal
    }
}

fn quality<'a>(
    model: &'a Model,
    options: &Arc<Selection>,
    choice: Option<usize>,
) -> Modal<'a, Msg> {
    let download = |label: String, index| {
        Choice::option(label, choice == index)
            .on_press(Msg::Dialog(Some(Dialog::Quality(options.clone(), index))))
    };
    let lang = model.config.language;
    let mut list = column![download(lang.best_quality().into(), None)].spacing(gap::SM);
    for (index, option) in options.common.iter().enumerate() {
        list = list.push(download(option.label(lang), Some(index)));
    }
    form(model, ScrollList::panel(list).limited(260.0))
        .title(format!("{} · {}", lang.download(), options.len()))
        .on_enter(Msg::Transfer(Transfer::Confirm(choice)))
}
