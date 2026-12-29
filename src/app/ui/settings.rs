mod obs;
mod pixel_grid;
mod playback;
mod updates;

use super::*;
use crate::app::preferences::Action;
use uikit::layout::Grid;
use uikit::widgets::controls::tiles;
use uikit::widgets::{Toggle, column};

pub(super) fn view(model: &Model) -> View<'_> {
    let lang = model.config.language;
    let language = Select::new(Language::ALL, Some(lang), |lang| {
        Msg::Preference(Action::Language(lang))
    });
    let header = row![
        Label::display(lang.settings()).width(Fill),
        Label::muted(lang.language()),
        container(language).width(126),
    ]
    .spacing(gap::SM)
    .align_y(Center);
    let content = column![
        row![
            Card::new(playback::startup(model)),
            Card::new(playback::queue(model)),
        ]
        .spacing(gap::MD),
        Card::new(continuation(model)),
        Card::new(updates::view(model)),
        Card::new(obs::view(model)),
        Card::new(pixel_grid::view(lang, model.config.pixel_grid)),
        Card::new(line_effects::view(model, false)),
        Card::new(providers(model)),
        Card::new(playback::network(model)),
        Card::new(menu(model)),
        Card::new(storage(model)),
    ]
    .spacing(gap::MD);
    ScrollList::panel(column![header, content].spacing(gap::SM)).into()
}

pub(super) fn smart_toggle(model: &Model) -> Toggle<'_, Msg> {
    let mut toggle =
        Toggle::new(model.config.smart_queue).label(model.config.language.smart_queue());
    if model.config.auto_advance {
        toggle = toggle.on_toggle(|on| Msg::Preference(Action::SmartQueue(on)));
    }
    toggle
}

fn continuation(model: &Model) -> View<'_> {
    let lang = model.config.language;
    let search = Toggle::new(model.config.search_artists)
        .label(lang.search_artists())
        .on_toggle(|on| Msg::Preference(Action::SearchArtists(on)));
    let hint = if model.config.auto_advance {
        lang.smart_queue_hint()
    } else {
        lang.enable_auto_advance()
    };
    column![
        row![container(smart_toggle(model)).width(Fill), search].align_y(Center),
        Label::muted(hint),
    ]
    .spacing(gap::SM)
    .into()
}

fn providers(model: &Model) -> View<'_> {
    const MAX_TILE_WIDTH: f32 = 410.0;

    let lang = model.config.language;
    let active = model.providers.remote().count();
    let total = model.providers.registered_remote().count();
    let header = row![
        Label::title(lang.providers()).width(Fill),
        Badge::accent(format!(
            "{} · {active} {} {total}",
            lang.enabled(),
            lang.of()
        )),
    ]
    .align_y(Center);
    let services = model.providers.registered_remote().map(|service| {
        let id = service.id();
        let state = model.providers.find(id).is_some();
        let pending = model.login.pending(id);
        let mut switch = Toggle::new(state);
        if !pending {
            switch = switch.on_toggle(move |on| Msg::Provider(id, on));
        }
        let account = service.account();
        let restoring = model.login.restoring(id);
        let waiting = pending && (restoring || account.is_some_and(|a| a.browser_sign_in()));
        let closed = account.is_some_and(|a| a.playback_closed());
        let hint = if restoring {
            lang.restoring_login()
        } else if waiting {
            lang.waiting_for_browser()
        } else if closed {
            lang.playback_closed()
        } else {
            lang.provider(service.description())
        };
        let title = row![
            Label::title(lang.provider(service.name())).width(Fill),
            (closed && !pending).then(|| {
                let check = Msg::Account(crate::app::account::Action::CheckPlayback(id));
                Button::secondary(lang.check_again())
                    .hug()
                    .on_press_maybe((!model.login.checking(id)).then_some(check))
            }),
            account.map(|account| {
                if waiting {
                    return Button::secondary(lang.cancel())
                        .hug()
                        .on_press(Msg::Account(model.login.cancel_action(id)));
                }
                if pending {
                    return Button::secondary(lang.checking()).hug();
                }
                let (label, action) = if account.signed_in() {
                    (
                        lang.sign_out(),
                        Msg::Account(crate::app::account::Action::SignOut(id)),
                    )
                } else {
                    (
                        lang.sign_in(),
                        Msg::Dialog(Some(Dialog::Account(id, String::new()))),
                    )
                };
                Button::secondary(label).hug().on_press(action)
            }),
            service.base_url().map(|url| {
                let address = url.origin().ascii_serialization();
                Button::secondary(lang.address())
                    .hug()
                    .on_press(Msg::Dialog(Some(Dialog::BaseUrl(id, address))))
            }),
            switch,
        ];
        Card::tile(title, hint).into()
    });
    column![header, tiles(services, total, MAX_TILE_WIDTH)]
        .spacing(gap::MD)
        .into()
}

fn menu(model: &Model) -> View<'_> {
    let lang = model.config.language;
    let header = row![
        Label::title(lang.sidebar()).width(Fill),
        Button::icon(glyph::EYE)
            .variant(ButtonVariant::Neutral)
            .on_press_maybe((!model.config.hidden_sidebar.is_empty()).then_some(Msg::ResetSidebar)),
    ]
    .align_y(Center);
    let choices = sidebar::choices(lang).map(|(id, label)| {
        Toggle::new(model.config.sidebar_visible(id))
            .label(label)
            .on_toggle(move |visible| Msg::Sidebar(id, visible))
    });
    let grid = Grid::new(3).gap(gap::SM).extend(choices);
    column![header, grid, Label::muted(lang.sidebar_hint())]
        .spacing(gap::MD)
        .into()
}

fn storage(model: &Model) -> View<'_> {
    let lang = model.config.language;
    column![
        row![
            Label::title(lang.storage()).width(Fill),
            Button::icon(glyph::COPY)
                .variant(ButtonVariant::Neutral)
                .on_press(Msg::Preference(Action::CopyPath)),
        ]
        .align_y(Center),
        Label::lead(model.storage.root.display().to_string()).mono(),
        row![
            Label::muted(lang.backup()).width(Fill),
            Button::icon(icons::DATABASE_EXPORT).on_press(Msg::Library(Library::Backup)),
            Button::icon(icons::DATABASE_IMPORT).on_press(Msg::Dialog(Some(Dialog::Restore))),
            Button::icon(icons::BROOM)
                .variant(ButtonVariant::Neutral)
                .on_press(Msg::Library(Library::ClearCache)),
        ]
        .align_y(Center)
        .spacing(gap::SM),
    ]
    .spacing(gap::MD)
    .into()
}
