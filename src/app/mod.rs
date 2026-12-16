mod account;
mod appearance;
mod artists;
mod artwork;
mod bootstrap;
mod catalog;
mod chrome;
#[cfg(feature = "desktop-test")]
#[path = "../../tests/app/desktop.rs"]
pub mod desktop;
mod equalizer;
mod fullscreen;
mod library;
mod message;
mod mini;
mod notice;
mod obs;
mod persistence;
mod playback;
mod preferences;
mod quality;
mod service_order;
mod transfers;
mod tray;
mod ui;
mod update;
mod updates;

use crate::core::Track;
use crate::core::engine::NativePlaybackEngine;
use crate::core::queue::Queue;
use crate::database::Database;
use crate::downloads::{DownloadManager, Progress};
use crate::network::Filters;
use crate::platform::MediaSession;
use crate::plugins::providers::{CatalogItem, CatalogKind, ProviderRegistry};
use crate::storage::{Config, Storage};
use iced::{Element, Subscription, Task, keyboard, window};
use std::collections::BTreeMap;

use appearance::Appearance;
use artwork::Artwork;
use bootstrap::Bootstrap;
pub(crate) use message::*;
use persistence::Saving;
use playback::Playback;

pub fn run() -> iced::Result {
    crate::updater::wait_for_parent();
    iced::application(App::new, App::update, App::view)
        .title("Nightingale")
        .window(crate::platform::desktop::window_settings()?)
        .font(uikit::font::NERD_FONT_BYTES)
        .default_font(uikit::font::NERD_FONT)
        .theme(|app: &App| app.appearance.palette.clone())
        .style(|_, theme| ui::root_style(theme))
        .subscription(App::subscription)
        .run()
}

struct App {
    appearance: Appearance,
    window: chrome::Window,
    tray: Option<tray::Tray>,
    model: Option<Box<Model>>,
    failure: Option<(crate::i18n::Language, String)>,
}

#[derive(Default)]
struct Catalog {
    page: Page,
    filters: catalog::PlaylistFilters,
    pending_page: Option<Page>,
    show_loading: bool,
    tracks: Vec<Track>,
    items: Vec<(&'static str, CatalogItem)>,
    show_tracks: bool,
    parents: Vec<Page>,
    playlists: Vec<(i64, String)>,
    smart: BTreeMap<i64, Option<i64>>,
    quick_access: Vec<usize>,
    services_expanded: bool,
    remote_page: Option<RemotePage>,
    search: catalog::Search,
    tabs: catalog::Tabs,
    list_id: u64,
    search_kind: Option<CatalogKind>,
    query: String,
    generation: u64,
    request: Option<iced::task::Handle>,
    more: bool,
    local_count: usize,
    first: usize,
    visible: usize,
}

pub(crate) struct Model {
    storage: Storage,
    db: Database,
    providers: ProviderRegistry,
    client: reqwest::Client,
    filters: Filters,
    config: Config,
    preferences: preferences::State,
    updates: updates::State,
    line_focus: Option<usize>,
    login: account::Login,
    native: NativePlaybackEngine,
    manager: DownloadManager,
    downloads: BTreeMap<String, Progress>,
    catalog: Catalog,
    player: Playback,
    mini: mini::State,
    equalizer_focus: Option<usize>,
    fullscreen: fullscreen::Screen,
    artwork: Artwork,
    obs: obs::State,
    saving: Saving,
    dialog: Option<Dialog>,
    notice: Option<(bool, String)>,
    last_error_at: Option<tokio::time::Instant>,
    playlist_name: String,
    link: String,
    importing: usize,
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let app = Self {
            appearance: Appearance::load(crate::storage::projects_dir().ok()),
            window: chrome::Window::default(),
            tray: None,
            model: None,
            failure: None,
        };
        (app, bootstrap::load())
    }

    fn subscription(&self) -> Subscription<Message> {
        let shortcuts = if self
            .model
            .as_ref()
            .is_some_and(|m| m.equalizer_focus.is_some())
        {
            keyboard::listen().filter_map(equalizer::shortcut)
        } else {
            keyboard::listen().filter_map(update::shortcut)
        };
        Subscription::batch([
            iced::event::listen_with(chrome::event),
            self.window.motion(),
            self.model
                .as_deref()
                .map_or_else(Subscription::none, Model::error_timer),
            uikit::tray::events().filter_map(tray::message),
            #[cfg(windows)]
            Subscription::run(crate::platform::taskbar::changes).map(Message::TaskbarTheme),
            shortcuts,
        ])
    }

    fn view(&self) -> Element<'_, Message> {
        let body = match &self.model {
            Some(model) => ui::view(model, &self.window),
            None => ui::startup(self.failure.as_ref()),
        };
        let expanded = self.model.as_ref().is_some_and(|m| m.fullscreen.open());
        ui::frame(&self.window, body, expanded)
    }
}
