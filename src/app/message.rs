use super::{Bootstrap, catalog::Results};
use crate::core::engine::PlaybackEvent;
use crate::core::{PlaybackSource, Track};
use crate::downloads::{Bulk, DownloadEvent};
use crate::platform::MediaKey;
use crate::plugins::providers::{CatalogItem, CatalogKind, Refusal};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Home,
    AllTracks,
    Library,
    Favorites,
    Downloaded,
    Downloads,
    Queue,
    Service(&'static str),
    Settings,
    History,
    Search(SearchQuery),
    Browse(&'static str, CatalogItem),
    Artist(String),
    Album(String, String),
    Playlist(i64, String),
    Smart(i64, String),
    PublicPlaylist(&'static str, String),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Scope {
    pub kind: Option<CatalogKind>,
    pub provider: Option<&'static str>,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct SearchQuery {
    pub text: String,
    pub scope: Scope,
}

impl From<&str> for SearchQuery {
    fn from(text: &str) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemotePage {
    Next(usize),
    Retry(usize),
}

#[derive(Clone)]
pub enum Dialog {
    Update(String),
    Account(&'static str, String),
    Refused(&'static str, Refusal),
    Artists,
    Playlist,
    SmartPlaylist,
    Add(Box<Track>),
    AddAlbum,
    BaseUrl(&'static str, String),
    CopyPlaylist,
    Details(Box<Track>),
    Remove(Box<Track>),
    DeletePlaylist(i64),
    ClearHistory,
    CancelDownloads,
    Restore,
    Link,
    Quality(Arc<super::quality::Selection>, Option<usize>),
}

#[derive(Clone, Copy)]
pub enum Field {
    Token,
    Search,
    Title,
    Artist,
    Album,
    Playlist,
    Link,
    BaseUrl,
}

#[derive(Clone)]
pub enum Library {
    Pick,
    Attach,
    Import(Vec<PathBuf>),
    Favorite(usize),
    ChoosePlaylist(usize),
    Original,
    OriginalAt(usize),
    Create,
    CreateSmart,
    CopyPlaylist,
    Delete(i64),
    ClearHistory,
    Add(i64),
    Unlink(i64, String),
    Edit,
    Remove(String),
    Backup,
    ClearCache,
    Restore,
    Link(bool),
}

#[derive(Clone)]
pub enum Player {
    Play(usize),
    SelectQueued(usize),
    Append(usize),
    AppendAlbum,
    Next(usize),
    Clear,
    Remove(usize),
    Switch(bool),
    Key(MediaKey),
    Speed(u16),
    Repeat,
    Mute,
}

#[derive(Clone)]
pub enum Transfer {
    Automatic(Arc<super::quality::Selection>),
    Queue(Option<usize>),
    Confirm(Option<usize>),
    Pause(String),
    Resume(String),
    Cancel(String),
    All(Bulk),
    ClearComplete,
    /// Collect everything by the artist on the open page.
    Collect,
    Collected(Result<(Vec<Track>, usize), String>),
    Artist(Result<super::transfers::Found, String>),
}

#[derive(Clone)]
pub enum Message {
    Boot(Result<Arc<Bootstrap>, (crate::i18n::Language, String)>),
    Retry,
    Handle(isize),
    Obs(super::obs::Event),
    ShowLoading(u64),
    Close,
    Exit(Result<(), String>),
    Updates(super::updates::Action),
    Restarted(Result<Arc<std::process::Child>, crate::updater::Error>),
    Mini,
    MiniAction(super::mini::Action),
    Fullscreen,
    Escape,
    Screen(super::fullscreen::Action),
    ToggleLyrics,
    RetryLyrics,
    OpenLyrics,
    ReadLyrics(uikit::widgets::media::lyrics::Action),
    LyricsLoaded(u64, super::lyrics::Response),
    LyricsTiming(u64, u64, Option<Arc<[u64]>>),
    Equalizer(super::equalizer::Action),
    Window(super::chrome::Action),
    #[cfg(windows)]
    TaskbarTheme(bool),
    NextTheme,
    ThemeSaved(uikit::ThemeType, bool),
    Navigate(Page),
    Back,
    Refresh,
    More,
    MoreRemote(u64, RemotePage),
    Filter(super::catalog::Filter),
    Find,
    FindArtist(String),
    SearchKind(Option<CatalogKind>),
    ShowTracks(bool),
    Scroll(usize, usize),
    Loaded(u64, Result<Results, String>),
    HomeLoaded(u64, Result<Vec<Track>, String>),
    Remote(
        u64,
        usize,
        &'static str,
        Result<super::catalog::Matches, String>,
    ),
    HistoryChanged(Result<(), String>),
    Preference(super::preferences::Action),
    Account(super::account::Action),
    Art(super::artwork::Event),
    Input(Field, String),
    Dialog(Option<Dialog>),
    Details(usize),
    Library(Library),
    Updated(Result<String, String>),
    PlaylistAdded(i64, Result<String, String>),
    Imported(Result<String, String>),
    MiniImported((Vec<Track>, Option<String>)),
    Attached(Result<Option<Box<Track>>, String>),
    Changed(Result<Box<Track>, String>),
    Removed(String, Result<(), String>),
    Player(Player),
    Resolved(u64, Result<PlaybackSource, String>),
    Reopen(u64),
    Prepared(u64, Result<PlaybackSource, String>),
    Suggested(u64, Result<Vec<Track>, String>),
    Buffered(u64, bool),
    Audio(u64, PlaybackEvent),
    Transfer(Transfer),
    Download(Box<DownloadEvent>),
    Block(bool),
    Provider(&'static str, bool),
    Sidebar(&'static str, bool),
    ResetSidebar,
    ToggleServices,
    MoveService(&'static str, &'static str),
    ResetServiceOrder,
    RefreshRules,
    Limit(usize),
    Saved(Result<(), String>),
    ConfigSaved(Result<(), String>),
    Notice(Result<String, String>),
    ExpireError(tokio::time::Instant),
    Dismiss,
}

impl std::fmt::Debug for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::mem::discriminant(self).fmt(f)
    }
}
