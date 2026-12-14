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
            Step::Capture => {
                window::oldest().and_then(|id| window::screenshot(id).map(Step::Rendered))
            }
            Step::Rendered(frame) => self.next(frame),
            Step::Timeout => panic!("desktop integration timed out"),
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
        let track = model.catalog.tracks[0].clone();
        model.player.queue.push(track);
        model.player.duration = 185_000;
    }

    fn next(&mut self, frame: window::Screenshot) -> Task<Step> {
        assert!(frame.rgba.as_chunks::<4>().0.iter().any(|p| p[0] > 170));
        if self.stage == 1 {
            #[cfg(target_os = "macos")]
            assert!(self.app.tray.is_some(), "menu bar icon was not created");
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
                Message::Navigate(Page::Settings)
            }
            3 => Message::Dialog(Some(Dialog::Link)),
            4 => {
                self.app.model.as_mut().unwrap().dialog = None;
                Message::Mini
            }
            5 => {
                assert!(frame.size.width as f32 / frame.scale_factor < 700.0);
                Message::Mini
            }
            6 => {
                assert!(frame.size.width as f32 / frame.scale_factor >= 900.0);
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
