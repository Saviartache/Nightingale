use super::*;
use crate::downloads::Download;
use image::ImageEncoder;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug)]
enum Step {
    App(Message),
    Capture,
    Rendered(window::Screenshot),
    Timeout,
}

struct Test {
    model: Model,
    stage: u8,
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().to_owned();
    iced::application(
        move || Test::boot(Storage::at(root.clone()).expect("test storage")),
        Test::update,
        Test::view,
    )
    .title("Nightingale · UI test")
    .theme(|_: &Test| uikit::ThemeType::Dark.to_iced_theme())
    .window(crate::platform::desktop::window_settings()?)
    .window_size(Size::new(1024.0, 680.0))
    .font(uikit::font::NERD_FONT_BYTES)
    .run()?;
    Ok(())
}

impl Test {
    fn boot(storage: Storage) -> (Self, Task<Step>) {
        let boot = Bootstrap::isolated(storage).expect("temporary catalog");
        let (model, events) = Arc::new(boot).start().expect("start player");
        let timeout = Task::perform(tokio::time::sleep(Duration::from_secs(30)), |_| {
            Step::Timeout
        });
        let tasks = Task::batch([events.map(Step::App), timeout]);
        (Self { model, stage: 0 }, tasks)
    }

    fn view(&self) -> Element<'_, Step> {
        ui::view(&self.model).map(Step::App)
    }

    fn update(&mut self, step: Step) -> Task<Step> {
        match step {
            Step::App(Message::Exit(result)) => {
                result.expect("shutdown");
                iced::exit()
            }
            Step::App(message) => {
                let ready = matches!(message, Message::Loaded(_, Ok(_)));
                let task = self.model.update(message).map(Step::App);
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
        for i in 0..250 {
            let url = format!("https://example.org/song-{i}.flac");
            let mut track = Download::direct(&url).unwrap().track;
            track.title = format!("Запись №{}", i + 1);
            track.artist = "Тестовый исполнитель".into();
            track.duration_ms = 185_000;
            self.model.catalog.tracks.push(track);
        }
        assert!(self.model.range().len() < 40);
        let track = self.model.catalog.tracks[0].clone();
        self.model.player.queue.push(track);
        self.model.player.duration = 185_000;
    }

    fn next(&mut self, frame: window::Screenshot) -> Task<Step> {
        assert!(frame.rgba.as_chunks::<4>().0.iter().any(|p| p[0] > 170));
        let message = match self.stage {
            1 => {
                let encoder = image::codecs::png::PngEncoder::new(std::io::stdout().lock());
                encoder
                    .write_image(
                        &frame.rgba,
                        frame.size.width,
                        frame.size.height,
                        image::ExtendedColorType::Rgba8,
                    )
                    .unwrap();
                Message::Navigate(Page::Settings)
            }
            2 => Message::Dialog(Some(Dialog::Link)),
            3 => {
                self.model.dialog = None;
                Message::Mini
            }
            4 => {
                assert!(frame.size.width as f32 / frame.scale_factor < 700.0);
                Message::Close
            }
            _ => panic!("unexpected frame"),
        };
        self.stage += 1;
        let task = self.model.update(message).map(Step::App);
        if self.stage > 4 {
            task
        } else {
            Task::batch([task, settle()])
        }
    }
}

fn settle() -> Task<Step> {
    Task::perform(tokio::time::sleep(Duration::from_millis(450)), |_| {
        Step::Capture
    })
}
