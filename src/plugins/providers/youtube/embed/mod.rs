mod http;
mod state;

use super::{Track, account, track_id};
use crate::core::engine::{Control, PlaybackEvent};
use futures::{SinkExt, Stream, StreamExt, channel::mpsc, stream::FuturesUnordered};
use http::{Access, Incoming};
use state::State;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep_until, timeout};

#[cfg(test)]
#[path = "../../../../../tests/plugins/providers/embed.rs"]
mod tests;

const CLOSED: &str = "Нет связи с плеером YouTube в браузере";
const LISTEN: &str = "Не удалось открыть локальный адрес плеера YouTube";
const HANDSHAKE: Duration = Duration::from_secs(30);
const CLIENT_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Audio(PlaybackEvent),
    Playing(bool),
    Blocked,
}

pub(crate) struct Player {
    generation: u64,
    state: Arc<Mutex<State>>,
    alive: oneshot::Sender<()>,
}

impl Player {
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn load(&mut self, track: &Track, position: u64, volume: f32) -> Result<(), String> {
        if self.alive.is_closed() {
            return Err(CLOSED.into());
        }
        let generation = self.generation.checked_add(1).ok_or(CLOSED)?;
        let state = State::new(track_id(track)?, generation, position, volume)?;
        *self.state.lock().map_err(|_| CLOSED)? = state;
        self.generation = generation;
        Ok(())
    }

    pub(crate) fn control(&self, command: Control) -> Result<(), String> {
        if self.alive.is_closed() {
            return Err(CLOSED.into());
        }
        self.state.lock().map_err(|_| CLOSED)?.control(command)
    }
}

type Output = mpsc::Sender<(u64, Event)>;

pub(crate) fn launch(
    track: &Track,
    position: u64,
    volume: f32,
) -> Result<
    (
        Player,
        impl Stream<Item = (u64, Event)> + Send + 'static + use<>,
    ),
    String,
> {
    let state = State::new(track_id(track)?, 1, position, volume)?;
    let state = Arc::new(Mutex::new(state));
    let (alive, cancel) = oneshot::channel();
    let player = Player {
        generation: 1,
        state: state.clone(),
        alive,
    };
    let stream = iced::stream::channel(16, async move |mut output: Output| {
        let error = tokio::select! {
            biased;
            _ = cancel => return,
            result = run(&state, &mut output) => result.err(),
        };
        if let Some(message) = error {
            let generation = state.lock().map_or(1, |s| s.generation);
            let failure = Event::Audio(PlaybackEvent::Failed(message));
            let _ = output.send((generation, failure)).await;
        }
    });
    Ok((player, stream))
}

async fn run(state: &Mutex<State>, output: &mut Output) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|_| LISTEN)?;
    let access = Access::new(listener.local_addr().map_err(|_| LISTEN)?.to_string())?;
    timeout(Duration::from_secs(10), account::open(access.url()))
        .await
        .map_err(|_| CLOSED)??;
    serve(listener, &access, state, output).await
}

async fn serve(
    listener: TcpListener,
    access: &Access,
    state: &Mutex<State>,
    output: &mut Output,
) -> Result<(), String> {
    let mut connections = FuturesUnordered::new();
    let mut watch = None;
    let mut generation = 1;
    let mut deadline = Instant::now() + HANDSHAKE;
    loop {
        let incoming = tokio::select! {
            _ = sleep_until(deadline) => return Err(CLOSED.into()),
            request = listener.accept(), if connections.len() < 4 => {
                let (socket, _) = request.map_err(|_| LISTEN)?;
                connections.push(timeout(CLIENT_TIMEOUT, http::accept(socket, access)));
                continue;
            }
            request = connections.next(), if !connections.is_empty() => {
                let Some(Ok(Some(message))) = request else { continue };
                message
            }
        };
        let (socket, report) = match incoming {
            Incoming::Watch(socket) if watch.is_none() => {
                watch = Some(
                    timeout(CLIENT_TIMEOUT, http::watch(socket))
                        .await
                        .map_err(|_| CLOSED)?
                        .map_err(|_| CLOSED)?,
                );
                continue;
            }
            Incoming::Sync(socket, report) if watch.is_some() => (socket, report),
            _ => continue,
        };
        let update = state.lock().map_err(|_| CLOSED)?.sync(report);
        timeout(CLIENT_TIMEOUT, http::reply(socket, &update.reply))
            .await
            .map_err(|_| CLOSED)?
            .map_err(|_| CLOSED)?;
        if update.reply.generation != generation {
            generation = update.reply.generation;
            deadline = Instant::now() + HANDSHAKE;
        }
        if update.ready {
            deadline = Instant::now() + Duration::from_secs(15);
        }
        for event in update.events {
            output.send((generation, event)).await.map_err(|_| CLOSED)?;
        }
        if update.closed {
            return Ok(());
        }
    }
}
