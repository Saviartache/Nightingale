mod artwork;
mod bootstrap;
mod catalog;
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
use iced::{Element, Size, Subscription, Task, keyboard, window};
use std::collections::BTreeMap;

use artwork::Artwork;
use bootstrap::Bootstrap;
pub(crate) use message::*;
use persistence::Saving;

pub fn run() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .title("Nightingale")
        .window(window::Settings {
            size: Size::new(1150.0, 770.0),
            min_size: Some(Size::new(470.0, 138.0)),
            exit_on_close_request: false,
            ..crate::platform::desktop::window_settings()?
        })
        .font(uikit::font::NERD_FONT_BYTES)
        .theme(|app: &App| app.theme.clone())
        .subscription(App::subscription)
        .run()
}

struct App {
    theme: iced::Theme,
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
    window: Option<window::Id>,
    full_size: Size,
    mini: bool,
    playlist_name: String,
    link: String,
    importing: usize,
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let app = Self {
            theme: uikit::ThemeType::Dark.to_iced_theme(),
            model: None,
            failure: None,
        };
        (app, bootstrap::load())
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            window::close_requests().map(|_| Message::Close),
            window::resize_events().map(|(_, size)| Message::Resize(size)),
            window::events().filter_map(|(_, event)| match event {
                window::Event::FileDropped(path) => {
                    Some(Message::Library(Library::Import(vec![path])))
                }
                _ => None,
            }),
            keyboard::listen().filter_map(update::shortcut),
        ])
    }

    fn view(&self) -> Element<'_, Message> {
        match &self.model {
            Some(model) => ui::view(model),
            None => ui::startup(self.failure.as_deref()),
        }
    }
}
