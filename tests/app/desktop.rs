use super::*;
use crate::downloads::Download;
use crate::storage::{PROJECT_ID, theme};
use iced::Size;
use image::ImageEncoder;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use uikit::ThemeType;
use uikit::window::frame;

#[derive(Clone, Debug)]
enum Step {
    App(Message),
    Capture,
    Mode(window::Id, window::Mode),
    Rendered(window::Screenshot),
    Timeout,
}

struct Test {
    app: App,
    stage: u8,
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().to_owned();
    theme::save(&root, ThemeType::Dark)?;
    iced::application(move || Test::boot(root.clone()), Test::update, Test::view)
        .title("Nightingale · UI test")
        .theme(|test: &Test| test.app.appearance.palette.clone())
        .style(|_, theme| ui::root_style(theme))
        .subscription(|test: &Test| test.app.subscription().map(Step::App))
        .window(crate::platform::desktop::window_settings()?)
        .window_size(frame::outer(Size::new(1024.0, 680.0)))
        .font(uikit::font::NERD_FONT_BYTES)
        .default_font(uikit::font::NERD_FONT)
        .run()?;
    assert_eq!(theme::load(temp.path())?, ThemeType::LightPurple);
    Ok(())
}

impl Test {
    fn boot(root: PathBuf) -> (Self, Task<Step>) {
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
        let timeout = Task::perform(tokio::time::sleep(Duration::from_secs(30)), |_| {
            Step::Timeout
        });
        let tasks = Task::batch([events.map(Step::App), timeout]);
        (Self { app, stage: 0 }, tasks)
    }

    fn view(&self) -> Element<'_, Step> {
        self.app.view().map(Step::App)
    }

    fn update(&mut self, step: Step) -> Task<Step> {
        match step {
            Step::App(Message::Exit(Err(error))) => panic!("shutdown failed: {error}"),
            Step::App(message) => {
                let ready = matches!(message, Message::Loaded(_, Ok(_)));
                let task = self.app.update(message).map(Step::App);
                if ready && self.stage == 0 {
                    self.stage = 1;
                    self.fixtures();
                    Task::batch([task, settle()])
                } else {
                    task
                }
            }
            Step::Capture => window::oldest()
                .and_then(|id| window::mode(id).map(move |mode| Step::Mode(id, mode))),
            Step::Mode(id, mode) => {
                let expected = if matches!(self.stage, 7..=9 | 12) {
                    window::Mode::Fullscreen
                } else {
                    window::Mode::Windowed
                };
                if mode != expected {
                    return settle();
                }
                window::screenshot(id).map(Step::Rendered)
            }
            Step::Rendered(frame) => self.next(frame),
            Step::Timeout => panic!("desktop integration timed out at stage {}", self.stage),
        }
    }

    fn fixtures(&mut self) {
        let model = self.app.model.as_mut().unwrap();
        for i in 0..250 {
            let url = format!("https://example.org/song-{i}.flac");
            let mut track = Download::direct(&url).unwrap().track;
            track.title = format!("Запись №{}", i + 1);
            track.artist = "Тестовый исполнитель".into();
            track.duration_ms = 185_000;
            model.catalog.tracks.push(track);
        }
        assert!(model.range().len() < 40);
        model.catalog.tracks[0].title =
            "Очень длинное название трека для проверки ширины панели и кнопок управления (Live)"
                .into();
        model.catalog.tracks[0].artist = "Исполнитель и приглашённые музыканты".repeat(3);
        model.player.queue = Queue::restore(model.catalog.tracks.clone(), 0);
        model.player.duration = 185_000;
        model.notice = Some((
            true,
            "Сервис не предоставил прямой аудиопоток для этой записи. В сведениях о треке можно привязать свой файл."
                .into(),
        ));
    }

    fn next(&mut self, frame: window::Screenshot) -> Task<Step> {
        // macOS may still be animating the window after acknowledging the mode change.
        let width = frame.size.width as f32 / frame.scale_factor;
        if (self.stage == 10 && width > frame::outer(Size::new(1024.0, 680.0)).width + 1.0)
            || (matches!(self.stage, 5 | 11 | 13) && width >= 700.0)
        {
            return settle();
        }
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
            3 => Message::Dialog(Some(Dialog::Link)),
            4 => {
                self.app.model.as_mut().unwrap().dialog = None;
                let _ = self.app.update(Message::Player(Player::Mute));
                Message::Mini
            }
            5 => {
                assert!(width < 700.0);
                assert_eq!(self.app.model.as_ref().unwrap().config.volume, 0.0);
                let _ = self.app.update(Message::Player(Player::Mute));
                Message::Mini
            }
            6 => {
                assert!(width >= 900.0);
                Message::Fullscreen
            }
            7 => {
                assert!(self.app.model.as_ref().unwrap().fullscreen.open());
                Message::Screen(fullscreen::Action::Panel(fullscreen::Panel::Queue))
            }
            8 => {
                let model = self.app.model.as_mut().unwrap();
                assert!(model.fullscreen.visible_tracks(&model.player.queue).len() < 60);
                let lines = (0..10)
                    .map(|i| lyrics::Line {
                        text: format!("Строка текста песни · {}", i + 1),
                        start_ms: Some(i * 5000),
                    })
                    .collect();
                model.fullscreen.lines = Some(Ok(lines));
                model.player.position = 15_000;
                Message::Screen(fullscreen::Action::Panel(fullscreen::Panel::Lyrics))
            }
            9 => Message::Escape,
            10 => {
                assert!(!self.app.model.as_ref().unwrap().fullscreen.open());
                assert_eq!(self.app.model.as_ref().unwrap().config.volume, 0.8);
                Message::Mini
            }
            11 => {
                assert!(width < 700.0);
                Message::Fullscreen
            }
            12 => {
                assert!(self.app.model.as_ref().unwrap().fullscreen.open());
                Message::Escape
            }
            13 => {
                assert!(self.app.window.mini);
                assert!(!self.app.model.as_ref().unwrap().fullscreen.open());
                assert!(width < 700.0);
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
        self.stage += 1;
        let task = self.app.update(message).map(Step::App);
        Task::batch([task, settle()])
    }
}

fn settle() -> Task<Step> {
    Task::perform(tokio::time::sleep(Duration::from_millis(450)), |_| {
        Step::Capture
    })
}
