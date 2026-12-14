mod appearance;
mod artwork;
mod bootstrap;
mod catalog;
mod chrome;
#[cfg(feature = "desktop-test")]
#[path = "../../tests/app/desktop.rs"]
pub mod desktop;
mod library;
mod message;
mod persistence;
mod playback;
mod quality;
mod transfers;
#[path = "../ui/mod.rs"]
mod ui;
mod update;

use crate::content_blocker::ContentBlocker;
use crate::core::{ProviderRegistry, Track};
use crate::database::Database;
use crate::downloads::{DownloadManager, Progress};
use crate::engine::NativePlaybackEngine;
use crate::platform::MediaSession;
use crate::player::Queue;
use crate::storage::{Config, Storage};
use iced::{Element, Subscription, Task, keyboard, window};
use std::collections::BTreeMap;

use appearance::Appearance;
use artwork::Artwork;
use bootstrap::Bootstrap;
pub(crate) use message::*;
use persistence::Saving;

pub fn run() -> iced::Result {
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
    model: Option<Box<Model>>,
    failure: Option<String>,
}

#[derive(Default)]
struct Catalog {
    page: Page,
    tracks: Vec<Track>,
    playlists: Vec<(i64, String)>,
    query: String,
    generation: u64,
    request: Option<iced::task::Handle>,
    more: bool,
    local_count: usize,
    first: usize,
    visible: usize,
}

#[derive(Default)]
struct Playback {
    queue: Queue,
    position: u64,
    duration: u64,
    active: bool,
    playing: bool,
    request: Option<iced::task::Handle>,
    revision: u64,
    recorded: bool,
    checkpoint: u64,
    media: Option<MediaSession>,
}

pub(crate) struct Model {
    storage: Storage,
    db: Database,
    providers: ProviderRegistry,
    client: reqwest::Client,
    blocker: ContentBlocker,
    config: Config,
    native: NativePlaybackEngine,
    manager: DownloadManager,
    downloads: BTreeMap<String, Progress>,
    catalog: Catalog,
    player: Playback,
    artwork: Artwork,
    saving: Saving,
    dialog: Option<Dialog>,
    notice: Option<(bool, String)>,
    playlist_name: String,
    link: String,
    importing: usize,
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let app = Self {
            appearance: Appearance::load(crate::storage::projects_dir().ok()),
            window: chrome::Window::default(),
            model: None,
            failure: None,
        };
        (app, bootstrap::load())
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            iced::event::listen_with(chrome::event),
            self.window.motion(),
            keyboard::listen().filter_map(update::shortcut),
        ])
    }

    fn view(&self) -> Element<'_, Message> {
        let body = match &self.model {
            Some(model) => ui::view(model, &self.window),
            None => ui::startup(self.failure.as_deref()),
        };
        ui::frame(&self.window, body)
    }
}
