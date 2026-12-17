use super::*;
use crate::core::equalizer::Preset;
use crate::downloads::Download;
use crate::i18n::Language;
use crate::storage::{PROJECT_ID, theme};
use image::ImageEncoder;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use uikit::window::frame;
use uikit::{Size, ThemeType};

#[path = "desktop/placement.rs"]
mod placement;

#[cfg(target_os = "macos")]
#[path = "desktop/resize.rs"]
mod resize;

#[cfg(feature = "youtube")]
#[path = "youtube_native.rs"]
mod youtube_native;

#[derive(Clone, Debug)]
enum Step {
    App(Message),
    PlacementFailed(String),
    Capture,
    PanelSize(window::Id, Size),
    Mode(window::Id, window::Mode),
    Rendered(window::Screenshot),
    Timeout,
}

struct Test {
    app: App,
    stage: u8,
    before_player: Option<Size>,
    panel_heights: Vec<f32>,
    youtube: Option<std::sync::mpsc::Sender<Result<(), String>>>,
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    // macOS uses the executable name in the menu bar when launched without an .app.
    #[cfg(target_os = "macos")]
    assert!(std::env::current_exe()?.ends_with("Nightingale"));

    let youtube = std::env::args_os().nth(2).is_some_and(|s| s == "youtube");
    if youtube && !cfg!(feature = "youtube") {
        return Err("Missing youtube feature".into());
    }
    let temp = tempfile::tempdir()?;
    let root = temp.path().to_owned();
    theme::save(&root, ThemeType::Dark)?;
    let (sender, result) = std::sync::mpsc::channel();
    let probe = youtube.then_some(sender);
    let boot = move || Test::boot(root.clone(), probe.clone());
    crate::platform::desktop::window_settings()?
        .size(frame::outer(Size::new(1137.0, 762.0)))
        .run(
            boot,
            Test::update,
            Test::view,
            "Nightingale · UI test",
            |test: &Test| test.app.appearance.palette.clone(),
            |test: &Test| test.app.subscription().map(Step::App),
        )?;
    if youtube {
        result
            .try_recv()
            .map_err(|_| "YouTube probe closed early")??;
    } else {
        assert_eq!(theme::load(temp.path())?, ThemeType::LightPurple);
        let config = Storage::at(temp.path().join(PROJECT_ID))?.config()?;
        assert_eq!(config.language, Language::En);
        assert!(config.equalizer.enabled);
        assert_eq!(config.equalizer.preset, Preset::Custom);
        assert_eq!(config.equalizer.output().gains[4], -6);
        assert_eq!(config.volume, 0.8);
    }
    Ok(())
}

impl Test {
    fn boot(
        root: PathBuf,
        youtube: Option<std::sync::mpsc::Sender<Result<(), String>>>,
    ) -> (Self, Task<Step>) {
        let storage = Storage::at(root.join(PROJECT_ID)).expect("test storage");
        let boot = Bootstrap::isolated(storage).expect("temporary catalog");
        let (model, events) = Arc::new(boot).start().expect("start player");
        let app = App {
            appearance: Appearance::load(Some(root)),
            window: chrome::Window::default(),
            tray: None,
            model: Some(Box::new(model)),
            failure: None,
        };
        let deadline = Duration::from_secs(if youtube.is_some() { 240 } else { 30 });
        let timeout = Task::perform(tokio::time::sleep(deadline), |_| Step::Timeout);
        let tasks = Task::batch([events.map(Step::App), timeout]);
        let test = Self {
            app,
            stage: 0,
            before_player: None,
            panel_heights: Vec::new(),
            youtube,
        };
        (test, tasks)
    }

    fn view(&self) -> window::View<'_, Step> {
        self.app.view().map(Step::App)
    }

    fn update(&mut self, step: Step) -> Task<Step> {
        match step {
            Step::PlacementFailed(error) => panic!("window placement failed: {error}"),
            Step::App(Message::Exit(Err(error))) => panic!("shutdown failed: {error}"),
            #[cfg(feature = "youtube")]
            Step::App(message) if self.youtube.is_some() => {
                self.probe_youtube(message).map(Step::App)
            }
            Step::App(message @ Message::MoreRemote(..)) => {
                assert_eq!(self.stage, 37, "unexpected page request");
                let model = self.app.model.as_mut().unwrap();
                assert!(model.catalog.request.is_none());
                // Hold the response until the loading rows have been captured.
                let _ = model.update(message);
                assert!(model.catalog.show_loading);
                settle()
            }
            Step::App(message) => {
                if matches!(self.stage, 13 | 16)
                    && let Message::Window(chrome::Action::Resized(size)) = &message
                {
                    self.panel_heights.push(size.height);
                }
                let ready = match self.stage {
                    0 => matches!(message, Message::HomeLoaded(_, Ok(_))),
                    _ => matches!(message, Message::Loaded(_, Ok(_))),
                };
                let task = self.app.update(message).map(Step::App);
                if ready && self.stage == 0 {
                    self.stage = 1;
                    self.fixtures();
                    Task::batch([task, settle()])
                } else if ready && matches!(self.stage, 18 | 20..=23) {
                    Task::batch([task, settle()])
                } else {
                    task
                }
            }
            Step::PanelSize(id, size) => self.panel_size(id, size, false),
            Step::Capture => window::oldest()
                .and_then(|id| window::mode(id).map(move |mode| Step::Mode(id, mode))),
            Step::Mode(id, mode) => {
                assert_eq!(mode, window::Mode::Windowed, "stage {}", self.stage);
                window::screenshot(id).map(Step::Rendered)
            }
            Step::Rendered(frame) => self.next(frame),
            Step::Timeout if self.youtube.is_some() => {
                self.youtube
                    .take()
                    .unwrap()
                    .send(Err(format!("YouTube timed out at stage {}", self.stage)))
                    .unwrap();
                self.app.update(Message::Close).map(Step::App)
            }
            Step::Timeout => panic!("desktop integration timed out at stage {}", self.stage),
        }
    }

    fn fixtures(&mut self) {
        let model = self.app.model.as_mut().unwrap();
        model.catalog.tracks = (0..250).map(recording).collect();
        assert!(model.range().len() < 40);
        model.catalog.tracks[0].title =
            "Очень длинное название трека для проверки ширины панели и кнопок управления (Live)"
                .into();
        model.catalog.tracks[0].artist = "Исполнитель и приглашённые музыканты".repeat(3);
        model.catalog.tracks[0].quality = "920 кбит/с · 44100 Гц".into();
        model.player.queue = Queue::restore(model.catalog.tracks.clone(), 0);
        model.player.duration = 185_000;
        model.notice = Some((
            true,
            "Сервис не предоставил прямой аудиопоток для этой записи. В сведениях о треке можно привязать свой файл."
                .into(),
        ));
    }

    fn check_window(&mut self, size: Size) {
        let mini = matches!(self.stage, 5 | 11..=16 | 31..=34);
        assert_eq!(self.app.window.mini, mini, "stage {}", self.stage);
        assert_eq!(self.app.window.mini_layout, mini, "stage {}", self.stage);
        let model = self.app.model.as_ref().unwrap();
        let expanded = matches!(self.stage, 7..=9);
        assert_eq!(model.fullscreen.open(), expanded, "stage {}", self.stage);
        let eq = matches!(self.stage, 7 | 25 | 26 | 28 | 29 | 32 | 33);
        assert_eq!(model.equalizer_focus.is_some(), eq, "stage {}", self.stage);
        match self.stage {
            4 | 6 | 11 => self.before_player = Some(size),
            13..=15 => {
                assert!(self.app.window.panels.super_mini());
                assert_eq!(
                    size,
                    frame::outer(crate::platform::desktop::SUPER_MINI_SIZE)
                );
            }
            7..=10 | 12 | 16 | 27..=30 | 35 => {
                assert_eq!(Some(size), self.before_player, "stage {}", self.stage);
            }
            _ => {}
        }
    }

    fn check_capture(&self, frame: &window::Screenshot) {
        assert!(frame.rgba.as_chunks::<4>().0.iter().any(|p| p[0] > 170));
        #[cfg(target_os = "macos")]
        if self.stage == 1 {
            assert!(self.app.tray.is_some(), "menu bar icon was not created");
        }
        let capture = std::env::args()
            .nth(2)
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        if self.stage == capture {
            let encoder = image::codecs::png::PngEncoder::new(std::io::stdout().lock());
            encoder
                .write_image(
                    &frame.rgba,
                    frame.size.width,
                    frame.size.height,
                    image::ExtendedColorType::Rgba8,
                )
                .unwrap();
        }
    }

    fn next(&mut self, frame: window::Screenshot) -> Task<Step> {
        use equalizer::Action as EqAction;
        use fullscreen::Action;
        let size = Size::new(
            frame.size.width as f32 / frame.scale_factor,
            frame.size.height as f32 / frame.scale_factor,
        );
        if (matches!(self.stage, 5 | 11 | 31) && size.width >= 700.0)
            || (matches!(self.stage, 6 | 17 | 35) && size.width < 900.0)
        {
            return settle();
        }
        if matches!(self.stage, 13 | 16) {
            let mini = self.before_player.unwrap();
            let tiny = frame::outer(crate::platform::desktop::SUPER_MINI_SIZE);
            let (start, end) = if self.stage == 13 {
                (mini, tiny)
            } else {
                (tiny, mini)
            };
            if self.app.window.panels.animating() || size != end {
                return settle();
            }
            assert_eq!(self.app.window.panels.super_mini(), self.stage == 13);
            self.check_height_progress(start.height, end.height);
            self.panel_heights.clear();
        }
        self.check_window(size);
        self.check_capture(&frame);
        let message = match self.stage {
            1 => {
                assert!(self.app.appearance.palette.extended_palette().is_dark);
                Message::NextTheme
            }
            2 => {
                assert!(!self.app.appearance.palette.extended_palette().is_dark);
                self.app.model.as_mut().unwrap().notice = None;
                Message::Navigate(Page::Settings)
            }
            3 => {
                let change = Message::Preference(preferences::Action::Language(Language::En));
                let save = self.app.update(change).map(Step::App);
                let open = self.advance(Message::Dialog(Some(Dialog::Link)));
                return Task::batch([save, open]);
            }
            4 => {
                let model = self.app.model.as_mut().unwrap();
                assert_eq!(model.config.language, Language::En);
                model.dialog = None;
                let _ = self.app.update(Message::Player(Player::Mute));
                Message::Mini
            }
            5 => {
                assert_eq!(self.app.model.as_ref().unwrap().config.volume, 0.0);
                let _ = self.app.update(Message::Player(Player::Mute));
                self.stage += 1;
                let id = self.app.window.id().unwrap();
                return placement::check_corner(id, size).chain(placement::expand_from_corner(
                    id,
                    size,
                    self.before_player.unwrap(),
                ));
            }
            6 | 11 => {
                if self.stage == 6 {
                    self.app.model.as_mut().unwrap().notice =
                        Some((true, "Соединение с источником прервано".into()));
                    let open = self.app.update(Message::Fullscreen).map(Step::App);
                    return Task::batch([open, self.advance(Message::Equalizer(EqAction::Toggle))]);
                }
                self.app.model.as_mut().unwrap().player.queue.index = 24;
                Message::Fullscreen
            }
            7 => {
                self.app.model.as_mut().unwrap().notice = None;
                let close = self.app.update(Message::Escape).map(Step::App);
                let queue = self.advance(Message::Screen(Action::ToggleQueue));
                return Task::batch([close, queue]);
            }
            8 => {
                let model = self.app.model.as_mut().unwrap();
                let visible = model.fullscreen.visible_tracks(&model.player.queue);
                assert!((1..60).contains(&visible.len()));
                model.player.position = 15_000;
                Message::Screen(Action::ToggleQueue)
            }
            9 => {
                let screen = &self.app.model.as_ref().unwrap().fullscreen;
                assert!(screen.open() && !screen.queue_open());
                Message::Escape
            }
            10 => {
                assert_eq!(self.app.model.as_ref().unwrap().config.volume, 0.8);
                Message::Mini
            }
            12 => {
                assert_eq!(self.app.model.as_ref().unwrap().mini.first, 22);
                Message::MiniAction(mini::Action::SuperMini)
            }
            13 => {
                let corner = placement::check_corner(self.app.window.id().unwrap(), size);
                let open = self.app.update(Message::Fullscreen).map(Step::App);
                let queue = self.advance(Message::Screen(Action::ToggleQueue));
                return corner.chain(Task::batch([open, queue]));
            }
            14 => {
                let screen = &self.app.model.as_ref().unwrap().fullscreen;
                assert!(!screen.queue_open());
                Message::Screen(Action::Scroll(10, 4))
            }
            15 => {
                let screen = &self.app.model.as_ref().unwrap().fullscreen;
                assert!(!screen.queue_open());
                assert_eq!(screen.first, 0);
                Message::Escape
            }
            16 => {
                let model = self.app.model.as_mut().unwrap();
                assert_eq!(model.mini.first, 22, "queue jumped after restoring mini");
                model.player.queue.index = 0;
                return self.panel_size(self.app.window.id().unwrap(), size, true);
            }
            17 => {
                let model = self.app.model.as_mut().unwrap();
                assert!(model.catalog.playlists.is_empty());
                let _ = model.update(Message::Dialog(Some(Dialog::Playlist)));
                let _ = model.update(Message::Input(Field::Playlist, "Своё".into()));
                Message::Library(Library::Create)
            }
            18 => {
                let model = self.app.model.as_ref().unwrap();
                if matches!(model.catalog.page, Page::Playlist(..)) {
                    assert!(model.rows().is_empty());
                    return self
                        .app
                        .update(Message::Navigate(Page::Queue))
                        .map(Step::App);
                }
                assert!(matches!(model.catalog.page, Page::Queue));
                Message::Library(Library::ChoosePlaylist(1))
            }
            19 => {
                let model = self.app.model.as_ref().unwrap();
                assert!(matches!(model.dialog, Some(Dialog::Add(_))));
                let [(id, name)] = model.catalog.playlists.as_slice() else {
                    panic!("expected one playlist");
                };
                assert_eq!(name, "Своё");
                let open = Message::Navigate(Page::Playlist(*id, name.clone()));
                return self
                    .advance(Message::Library(Library::Add(*id)))
                    .chain(Task::done(Step::App(open)));
            }
            20 => {
                let model = self.app.model.as_ref().unwrap();
                assert!(matches!(model.catalog.page, Page::Playlist(..)));
                assert_eq!(model.rows().len(), 1);
                assert_eq!(model.rows()[0].id, model.player.queue.tracks[1].id);
                assert!(model.downloads.is_empty());
                Message::Navigate(Page::Favorites)
            }
            21 => {
                assert_eq!(self.app.model.as_ref().unwrap().rows().len(), 1);
                Message::Navigate(Page::Library)
            }
            22 => {
                let model = self.app.model.as_ref().unwrap();
                assert_eq!(model.catalog.playlists.len(), 1);
                assert!(model.rows().is_empty());
                Message::Navigate(Page::Queue)
            }
            23 => {
                self.before_player = Some(size);
                self.stage += 1;
                let bottom = uikit::widgets::operation::RelativeOffset::END;
                return uikit::widgets::operation::snap_to("songs", bottom).chain(settle());
            }
            24..=26 => return self.resize_queue(size),
            27 => {
                let model = self.app.model.as_ref().unwrap();
                assert_eq!(model.range().end, 250, "closing EQ moved the queue");
                let clear = self.app.update(Message::Player(Player::Clear));
                let open = self.advance(Message::Equalizer(EqAction::Toggle));
                return Task::batch([clear.map(Step::App), open]);
            }
            28 => {
                assert!(self.app.model.as_ref().unwrap().rows().is_empty());
                Message::Equalizer(EqAction::Select(Preset::Rock))
            }
            29 | 32 => {
                let eq = self.app.model.as_ref().unwrap().config.equalizer;
                assert!(eq.enabled);
                assert_eq!(eq.preset, Preset::Rock);
                if self.stage == 29 {
                    Message::Escape
                } else {
                    Message::Equalizer(EqAction::Gain(4, -6))
                }
            }
            30 | 34 => Message::Mini,
            31 => {
                assert!(self.app.model.as_ref().unwrap().rows().is_empty());
                Message::Equalizer(EqAction::Toggle)
            }
            33 => Message::Escape,
            35 => {
                let model = self.app.model.as_mut().unwrap();
                assert_eq!(model.config.equalizer.output().gains[4], -6);
                assert!(matches!(model.catalog.page, Page::Queue));
                model.catalog.query = "Запись".into();
                model.catalog.page = Page::Search(model.catalog.query.as_str().into());
                model.catalog.first = 0;
                let first = (0..10).map(recording).collect();
                Message::Remote(
                    model.catalog.generation,
                    0,
                    "direct",
                    Ok(catalog::Matches::Tracks(first)),
                )
            }
            36 => {
                use uikit::widgets::operation::{AbsoluteOffset, scroll_to};
                self.stage += 1;
                let offset = AbsoluteOffset { x: 0.0, y: 360.0 };
                return scroll_to("songs", offset);
            }
            37 => {
                let model = self.app.model.as_ref().unwrap();
                assert_eq!(model.rows().len(), 10);
                assert!(model.catalog.first > 0);
                let next = (10..20).map(recording).collect();
                Message::Remote(
                    model.catalog.generation,
                    10,
                    "direct",
                    Ok(catalog::Matches::Tracks(next)),
                )
            }
            38 => {
                let model = self.app.model.as_ref().unwrap();
                assert_eq!(model.rows().len(), 20);
                assert!(!model.catalog.show_loading);
                assert_eq!(model.rows()[10].title, "Запись №11");
                // Rapid switches followed by close must persist the last selection.
                return Task::batch([
                    self.app.update(Message::NextTheme),
                    self.app.update(Message::NextTheme),
                    self.app.update(Message::NextTheme),
                    self.app.update(Message::Close),
                ])
                .map(Step::App);
            }
            _ => panic!("unexpected frame"),
        };
        self.advance(message)
    }

    fn check_height_progress(&self, start: f32, end: f32) {
        let heights = &self.panel_heights;
        let intermediate = heights
            .iter()
            .any(|&h| h > start.min(end) && h < start.max(end));
        let monotonic = if start < end {
            heights.is_sorted()
        } else {
            heights.is_sorted_by(|a, b| a >= b)
        };
        assert!(
            intermediate && monotonic,
            "expected progressive resize from {start} to {end}, got {heights:?}"
        );
    }

    fn panel_size(&mut self, id: window::Id, size: Size, initial: bool) -> Task<Step> {
        use crate::app::mini::Action::{Bands, Queue};
        use crate::platform::desktop::{MINI_EQ, MINI_HEAD};
        let panels = &self.app.window.panels;
        let original = self.before_player.unwrap();
        let header = MINI_HEAD + 2.0 * frame::INSET;
        let (expected, action) = match (panels.bands, panels.queue_open()) {
            (true, true) => (original.height, initial.then_some(Bands)),
            (false, true) => (original.height - MINI_EQ, Some(Queue)),
            (false, false) => (header, Some(Bands)),
            (true, false) => (header + MINI_EQ, Some(Queue)),
        };
        let measure = || {
            settle()
                .discard()
                .chain(window::size(id).map(move |size| Step::PanelSize(id, size)))
        };
        if panels.animating() || (expected - size.height).abs() > 1.0 {
            return measure();
        }
        assert_eq!(size.width, original.width);
        if !initial && panels.bands {
            let start = if panels.queue_open() {
                header + MINI_EQ
            } else {
                header
            };
            self.check_height_progress(start, expected);
        }
        self.panel_heights.clear();
        let corner = placement::check_corner(id, size);
        let Some(action) = action else {
            let model = self.app.model.as_mut().unwrap();
            assert_eq!(model.mini.first, 46, "queue lost the current track");
            model.player.queue.index = 0;
            return corner.chain(self.advance(Message::Mini));
        };
        if matches!(action, Queue) && !panels.queue_open() {
            self.app.model.as_mut().unwrap().player.queue.index = 48;
        }
        let toggle = self.app.update(Message::MiniAction(action)).map(Step::App);
        assert!(self.app.window.panels.animating());
        #[cfg(target_os = "macos")]
        let toggle = toggle.chain(resize::check_surface(id));
        corner.chain(toggle).chain(measure())
    }

    fn resize_queue(&mut self, size: Size) -> Task<Step> {
        let model = self.app.model.as_ref().unwrap();
        let len = model.rows().len();
        assert_eq!(len, 250);
        assert_eq!(model.range().end, len);
        assert!((len - 20..len).contains(&model.catalog.first));
        let initial = self.before_player.unwrap();
        if self.stage == 26 {
            assert_eq!(size, initial);
            return self.advance(Message::Escape);
        }
        let (target, edit) = if self.stage == 24 {
            self.app.model.as_mut().unwrap().notice =
                Some((true, "Соединение с источником прервано".into()));
            (
                frame::outer(crate::platform::desktop::MIN_SIZE),
                equalizer::Action::Toggle,
            )
        } else {
            assert!(size.height < initial.height);
            self.app.model.as_mut().unwrap().notice = None;
            (initial, equalizer::Action::Select(Preset::Speech))
        };
        self.stage += 1;
        let edit = self.app.update(Message::Equalizer(edit)).map(Step::App);
        let id = self.app.window.id().unwrap();
        #[cfg(target_os = "macos")]
        if self.stage == 25 {
            return Task::batch([
                edit,
                resize::drag_corner(id, initial, target).chain(settle()),
            ]);
        }
        Task::batch([edit, window::resize(id, target).chain(settle())])
    }

    fn advance(&mut self, message: Message) -> Task<Step> {
        self.stage += 1;
        let task = self.app.update(message).map(Step::App);
        if matches!(self.stage, 13 | 16) {
            assert!(self.app.window.panels.animating(), "stage {}", self.stage);
        }
        if matches!(self.stage, 18 | 20..=23) {
            return task;
        }
        if matches!(self.stage, 4 | 19) {
            // Wait for the UI-kit modal's 480 ms entrance before capturing its content.
            let shown = Task::perform(tokio::time::sleep(Duration::from_millis(650)), |_| {
                Step::Capture
            });
            return Task::batch([task, shown]);
        }
        Task::batch([task, settle()])
    }
}

fn recording(index: usize) -> Track {
    let url = format!("https://example.org/song-{index}.flac");
    let mut track = Download::direct(&url).unwrap().track;
    track.title = format!("Запись №{}", index + 1);
    track.artist = "Тестовый исполнитель".into();
    track.duration_ms = 185_000;
    track
}

fn settle() -> Task<Step> {
    Task::future(async {
        tokio::time::sleep(Duration::from_millis(150)).await;
        Step::Capture
    })
}
