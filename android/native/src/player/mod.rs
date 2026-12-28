mod control;
mod session;

use crate::{Command, Selection, Services, track};
use futures::{
    FutureExt, StreamExt, future::BoxFuture, stream::BoxStream, stream::FuturesUnordered,
};
use nightingale::core::engine::{
    Control, NativePlaybackEngine, PlaybackEngine, PlaybackEvent, Recovery,
};
use nightingale::core::equalizer::Preset;
use nightingale::core::queue::{Queue, Repeat};
use nightingale::core::{PlaybackSource, Track};
use nightingale::storage::Config;
use serde_json::json;
use std::time::Duration;
use tokio::sync::{mpsc, watch};

#[cfg(test)]
#[path = "../../tests/player/mod.rs"]
mod tests;

type Lookup = BoxFuture<'static, Result<PlaybackSource, String>>;

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Idle,
    WaitingForFocus,
    Loading,
    Playing,
}

pub(super) struct Player {
    services: Services,
    engine: NativePlaybackEngine,
    events: BoxStream<'static, (u64, PlaybackEvent)>,
    lookup: FuturesUnordered<Lookup>,
    queue: Queue,
    config: Config,
    phase: Phase,
    position: u64,
    saved_at: Option<u64>,
    last_save_attempt: u64,
    duration: u64,
    recorded: bool,
    recovery: Recovery,
    speed: u16,
    gain: f32,
}

impl Player {
    pub async fn open(services: Services) -> Result<Self, String> {
        let config = services.storage.config()?;
        let (mut queue, position) = services.db.playback(config.shuffle).await?;
        queue.repeat = match config.repeat.as_str() {
            "all" => Repeat::All,
            "one" => Repeat::One,
            _ => Repeat::Off,
        };
        let (engine, events) = NativePlaybackEngine::new_tagged(
            services.storage.clone(),
            services.client.clone(),
            services.filters.clone(),
        )?;
        engine.control(Control::Equalizer(config.equalizer.output()))?;
        Ok(Self {
            services,
            engine,
            events: events.boxed(),
            lookup: FuturesUnordered::new(),
            queue,
            config,
            phase: Phase::Idle,
            position,
            saved_at: Some(position),
            last_save_attempt: position,
            duration: 0,
            recorded: false,
            recovery: Recovery::default(),
            speed: 100,
            gain: 0.0,
        })
    }

    pub async fn run(
        mut self,
        mut commands: mpsc::Receiver<Command>,
        mut selections: mpsc::Receiver<Selection>,
        mut levels: watch::Receiver<u8>,
    ) {
        self.init().await;
        loop {
            let result = tokio::select! {
                // Consume an already pending focus loss before accepting another play command.
                biased;
                level = levels.changed() => {
                    if level.is_err() { break; }
                    self.focus(*levels.borrow_and_update())
                }
                command = commands.recv() => {
                    let Some(command) = command else { break };
                    self.command(command).await
                }
                Some(selection) = selections.recv() => self.select(selection).await,
                Some(source) = self.lookup.next() => self.resolved(source),
                event = self.events.next() => {
                    let Some((revision, event)) = event else {
                        self.services.notice("Аудиопоток недоступен").await;
                        break;
                    };
                    if revision != self.engine.revision() { continue; }
                    if let PlaybackEvent::Position(position) = event {
                        self.recovery.progress(position);
                        self.progress(position).await;
                        continue;
                    }
                    self.audio(event).await
                }
            };
            if let Err(error) = result {
                self.services.notice(error).await;
            }
            self.publish().await;
        }
    }

    fn focus(&mut self, percent: u8) -> Result<(), String> {
        self.gain = f32::from(percent) / 100.0;
        self.engine.control(Control::Volume(self.gain))?;
        if percent == 0 && matches!(self.phase, Phase::Playing | Phase::Loading) {
            return self.stop();
        }
        if percent != 0 && self.phase == Phase::WaitingForFocus {
            self.start()?;
        }
        Ok(())
    }

    fn stop(&mut self) -> Result<(), String> {
        self.lookup.clear();
        self.phase = Phase::Idle;
        self.engine.control(Control::Stop)
    }

    fn start(&mut self) -> Result<(), String> {
        self.recovery = Recovery::default();
        self.open_after(Duration::ZERO)
    }

    fn open_after(&mut self, delay: Duration) -> Result<(), String> {
        self.stop()?;
        let Some(current) = self.queue.current().cloned() else {
            return Ok(());
        };
        if self.gain == 0.0 {
            self.phase = Phase::WaitingForFocus;
            return Ok(());
        }
        self.phase = Phase::Loading;
        if current.local_path.is_none() {
            self.services.filters.prepare(&current.provider);
        }
        let providers = self.services.providers.clone();
        let lookup = async move {
            tokio::time::sleep(delay).await;
            providers.resolve(current, false).await
        };
        self.lookup.push(lookup.boxed());
        Ok(())
    }

    // Stopping, losing focus or switching tracks drops the pending attempt.
    fn retry(&mut self, error: String) -> Result<(), String> {
        let Some(delay) = self.recovery.retry(self.position) else {
            self.stop()?;
            return Err(error);
        };
        eprintln!(
            r#"{{"event":"playback_retry","attempt":{},"delay_ms":{}}}"#,
            self.recovery.attempt(),
            delay.as_millis()
        );
        self.open_after(delay)
    }

    fn resolved(&mut self, result: Result<PlaybackSource, String>) -> Result<(), String> {
        let started = result.and_then(|source| self.engine.play(source, self.position, self.gain));
        if let Err(error) = started {
            return self.retry(error);
        }
        self.phase = Phase::Loading;
        Ok(())
    }

    async fn audio(&mut self, event: PlaybackEvent) -> Result<(), String> {
        match event {
            PlaybackEvent::Started(duration) => {
                self.phase = Phase::Playing;
                self.duration = duration;
                self.queue.mark_played();
                if !self.recorded
                    && self.config.record_history
                    && let Some(item) = self.queue.current()
                {
                    let row = self.services.providers.bookmark(item);
                    self.services.db.record_playback(row).await?;
                    self.recorded = true;
                }
            }
            PlaybackEvent::Buffering(waiting) => {
                self.phase = if waiting {
                    Phase::Loading
                } else {
                    Phase::Playing
                };
            }
            PlaybackEvent::OutputUnavailable => {
                self.stop()?;
                self.checkpoint().await?;
            }
            PlaybackEvent::Interrupted => {
                self.retry("Соединение с источником прервано".into())?;
            }
            PlaybackEvent::Failed(error) => self.retry(error)?,
            PlaybackEvent::Ended => {
                let providers = &self.services.providers;
                let advance = self.queue.step_where(true, true, |item| {
                    item.local_path.is_some() || providers.can_stream(item)
                });
                self.switch(advance).await?;
            }
            PlaybackEvent::Position(_) => unreachable!(),
        }
        Ok(())
    }
}
