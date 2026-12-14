use super::{Control, Event, PlaybackEvent};
use serde::{Deserialize, Serialize};

const MAX_MS: u64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Status {
    Init,
    Ready,
    Playing,
    Paused,
    Position,
    Blocked,
    Ended,
    Error,
    Closed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Report {
    event: Status,
    generation: u64,
    #[serde(default)]
    position: u64,
    #[serde(default)]
    duration: u64,
}

impl Report {
    pub fn valid(&self) -> bool {
        self.position <= MAX_MS
            && self.duration <= MAX_MS
            && (self.event == Status::Init) == (self.generation == 0)
    }
}

#[derive(Serialize)]
#[serde(tag = "action", content = "value", rename_all = "lowercase")]
enum Command {
    Play,
    Pause,
    Stop,
    Seek(u64),
    Volume(f32),
}

#[derive(Serialize)]
pub(super) struct Reply {
    id: String,
    pub generation: u64,
    commands: Vec<Command>,
}

pub(super) struct Update {
    pub reply: Reply,
    pub events: Vec<Event>,
    pub ready: bool,
    pub closed: bool,
}

pub(super) struct State {
    id: String,
    pub generation: u64,
    ready: bool,
    started: bool,
    paused: bool,
    stopped: bool,
    mode: Option<Command>,
    seek: Option<Command>,
    volume: Option<Command>,
}

impl State {
    pub fn new(id: &str, generation: u64, position: u64, volume: f32) -> Result<Self, String> {
        if !volume.is_finite() || position > MAX_MS {
            return Err("Недопустимые параметры плеера YouTube".into());
        }
        Ok(Self {
            id: id.into(),
            generation,
            ready: false,
            started: false,
            paused: false,
            stopped: false,
            mode: Some(Command::Play),
            seek: (position > 0).then_some(Command::Seek(position)),
            volume: Some(Command::Volume(volume.clamp(0.0, 1.0))),
        })
    }

    pub fn control(&mut self, command: Control) -> Result<(), String> {
        match command {
            Control::Stop => {
                self.stopped = true;
                self.mode = Some(Command::Stop);
                self.seek = None;
                self.volume = None;
            }
            Control::Pause => self.mode = Some(Command::Pause),
            Control::Resume => self.mode = Some(Command::Play),
            Control::Volume(v) if v.is_finite() => {
                self.volume = Some(Command::Volume(v.clamp(0.0, 1.0)));
            }
            Control::Seek(ms) if ms <= MAX_MS => self.seek = Some(Command::Seek(ms)),
            _ => return Err("Недопустимая команда для плеера YouTube".into()),
        }
        Ok(())
    }

    pub fn sync(&mut self, report: Report) -> Update {
        let current = report.generation == self.generation;
        if current && report.event == Status::Ready {
            self.ready = true;
        }
        let mut events = Vec::new();
        let mut commands = Vec::new();
        if current {
            self.process(&report, &mut events);
            if self.ready {
                commands.extend(self.volume.take());
                commands.extend(self.seek.take());
                commands.extend(self.mode.take());
            }
        }
        Update {
            reply: Reply {
                id: self.id.clone(),
                generation: self.generation,
                commands,
            },
            events,
            ready: self.ready,
            closed: current && report.event == Status::Closed,
        }
    }

    fn process(&mut self, report: &Report, events: &mut Vec<Event>) {
        use PlaybackEvent::*;
        if self.stopped {
            return;
        }
        match report.event {
            Status::Closed => events.push(Event::Audio(Failed("Плеер YouTube закрыт".into()))),
            Status::Error => events.push(Event::Audio(Failed(
                "YouTube не разрешил показ во встроенном плеере. Выберите «В браузере»".into(),
            ))),
            _ if !self.ready => return,
            Status::Playing if !matches!(self.mode, Some(Command::Pause)) => {
                if !self.started {
                    self.started = true;
                    events.push(Event::Audio(Started(report.duration)));
                }
                self.paused = false;
                events.push(Event::Playing(true));
            }
            Status::Paused if self.mode.is_none() => {
                self.paused = true;
                events.push(Event::Playing(false));
            }
            Status::Blocked => events.push(Event::Blocked),
            Status::Ended if self.started && self.seek.is_none() => {
                self.stopped = true;
                // Some iframe players send PAUSED immediately before a natural end.
                if self.paused {
                    events.push(Event::Playing(true));
                }
                events.push(Event::Audio(Ended));
                return;
            }
            _ => {}
        }
        if self.started
            && self.seek.is_none()
            && matches!(
                report.event,
                Status::Playing | Status::Paused | Status::Position
            )
        {
            events.push(Event::Audio(Position(report.position)));
        }
    }
}
