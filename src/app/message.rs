use super::{Bootstrap, catalog::Results};
use crate::core::engine::PlaybackEvent;
use crate::core::{PlaybackSource, Track};
use crate::downloads::DownloadEvent;
use crate::platform::MediaKey;
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Home,
    Library,
    Favorites,
    Downloaded,
    Downloads,
    Queue,
    Service(&'static str),
    Settings,
    History,
    Search(String),
    Artist(String),
    Album(String),
    Playlist(i64, String),
    Smart(i64, String),
    PublicPlaylist(&'static str, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemotePage {
    Next(usize),
    Retry(usize),
}

#[derive(Clone)]
pub enum Dialog {
    Artists,
    Playlist,
    SmartPlaylist,
    Add(Box<Track>),
    CopyPlaylist,
    Details(Box<Track>),
    Remove(Box<Track>),
    DeletePlaylist(i64),
    ClearHistory,
    Restore,
    Link,
    Quality(Arc<super::quality::Selection>, Option<usize>),
}

#[derive(Clone, Copy)]
pub enum Field {
    Search,
    Title,
    Artist,
    Album,
    Playlist,
    Link,
}

#[derive(Clone)]
pub enum Library {
    Pick,
    Attach,
    Import(Vec<PathBuf>),
    Favorite(usize),
    ChoosePlaylist(usize),
    Original,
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
}

#[derive(Clone)]
pub enum Message {
    Boot(Result<Arc<Bootstrap>, String>),
    Retry,
    Handle(isize),
    ShowLoading(u64),
    Close,
    Exit(Result<(), String>),
    Mini,
    MiniAction(super::mini::Action),
    Fullscreen,
    Escape,
    Screen(super::fullscreen::Action),
    Equalizer(super::equalizer::Action),
    Window(super::chrome::Action),
    #[cfg(windows)]
    TaskbarTheme(bool),
    NextTheme,
    ThemeSaved(uikit::ThemeType, bool),
    Navigate(Page),
    More,
    MoreRemote(u64, RemotePage),
    Filter(super::catalog::Filter),
    Find,
    Scroll(usize, usize),
    Loaded(u64, Result<Results, String>),
    Remote(u64, usize, Result<Vec<Track>, String>),
    HistoryChanged(Result<(), String>),
    Preference(super::preferences::Action),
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
    RefreshRules,
    Limit(usize),
    Saved(Result<(), String>),
    Notice(Result<String, String>),
    ExpireError(tokio::time::Instant),
    Dismiss,
}

impl std::fmt::Debug for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::mem::discriminant(self).fmt(f)
    }
}
