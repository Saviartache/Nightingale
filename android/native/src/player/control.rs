use super::*;

pub(super) fn navigate(
    queue: &mut Queue,
    forward: bool,
    position: u64,
    available: impl Fn(&Track) -> bool,
) -> bool {
    if !forward && position >= 5_000 {
        return true;
    }
    // The catalog can replace a pending row without moving the visible queue index.
    let cursor = |q: &Queue| (q.index, q.context.as_ref().map(|c| c.list.rank()));
    let before = cursor(queue);
    let moved = queue.step_where(forward, false, available);
    moved && cursor(queue) != before || !forward && position != 0
}

impl Player {
    pub(super) async fn command(&mut self, command: Command) -> Result<(), String> {
        let Command {
            action,
            value,
            number,
        } = command;
        match action.as_str() {
            "play" if self.phase == Phase::Idle => self.start()?,
            "play" => {}
            "pause" | "stop" => {
                self.stop()?;
                self.checkpoint().await?;
            }
            "clear" => {
                self.queue.clear();
                self.switch(false).await?;
            }
            "seek" => self.seek(number).await?,
            "next" | "previous" => {
                let providers = &self.services.providers;
                let moved = navigate(&mut self.queue, action == "next", self.position, |t| {
                    t.local_path.is_some() || providers.can_stream(t)
                });
                if moved {
                    self.switch(self.phase != Phase::Idle).await?;
                }
            }
            "jump" => {
                let slot = self
                    .queue
                    .tracks
                    .iter()
                    .position(|t| t.id == value)
                    .ok_or("Трек удалён из очереди")?;
                if self.queue.play_queued(slot) {
                    self.switch(true).await?;
                }
            }
            "speed" => {
                let rate = u16::try_from(number).map_err(|_| "Скорость вне диапазона")?;
                self.engine.control(Control::Speed(rate))?;
                self.speed = rate;
            }
            "preset" | "shuffle" | "repeat" => self.configure(&action, &value).await?,
            _ => return Err("Неизвестная команда плеера".into()),
        }
        Ok(())
    }

    async fn seek(&mut self, target: i64) -> Result<(), String> {
        if self.queue.current().is_none() {
            return Ok(());
        }
        let duration = self.length();
        let target = u64::try_from(target).map_err(|_| "Недопустимая позиция")?;
        if target > duration {
            return Err("Позиция за пределами трека".into());
        }
        self.position = target;
        if self.phase == Phase::Playing || self.phase == Phase::Loading && self.lookup.is_empty() {
            self.engine.control(Control::Seek(target))?;
            self.phase = Phase::Loading;
        }
        self.checkpoint().await
    }

    pub(super) async fn select(&mut self, selection: Selection) -> Result<(), String> {
        match selection {
            Selection::Play {
                mut tracks,
                index,
                append,
            } => {
                if index >= tracks.len() {
                    return Err("Трек не найден".into());
                }
                if append {
                    self.queue.push(tracks.swap_remove(index));
                    self.save_queue().await?;
                    self.services
                        .emit(json!({"type":"message", "message":"Добавлено в очередь"}))
                        .await;
                } else {
                    self.queue
                        .play_from(Queue::restore(tracks, index), None, false);
                    self.switch(true).await?;
                }
            }
            Selection::Change(item) => {
                update(&mut self.queue, &item);
                if let Some(context) = self.queue.context.as_mut() {
                    update(&mut context.list, &item);
                }
                self.publish_queue().await;
            }
            Selection::SignedOut(provider) => {
                if self.queue.current().is_some_and(|t| t.provider == provider) {
                    self.stop()?;
                    self.checkpoint().await?;
                }
                self.engine.clear_cache();
            }
        }
        Ok(())
    }

    pub(super) async fn switch(&mut self, play: bool) -> Result<(), String> {
        self.position = 0;
        self.duration = 0;
        self.recorded = false;
        if play {
            self.start()?;
        } else {
            self.stop()?;
        }
        self.save_queue().await
    }

    async fn configure(&mut self, action: &str, value: &str) -> Result<(), String> {
        match action {
            "shuffle" => {
                self.queue.toggle_shuffle();
                self.config.shuffle = self.queue.shuffle;
                self.save_queue().await?;
            }
            "repeat" => {
                self.queue.cycle_repeat();
                self.config.repeat = match self.queue.repeat {
                    Repeat::All => "all",
                    Repeat::One => "one",
                    Repeat::Off => "off",
                }
                .into();
            }
            _ => {
                let equalizer = &mut self.config.equalizer;
                if value.is_empty() {
                    equalizer.enabled = false;
                } else {
                    let preset = Preset::ALL
                        .into_iter()
                        .find(|p| p.to_string() == value)
                        .ok_or("Неизвестная настройка эквалайзера")?;
                    equalizer.select(preset);
                }
                self.engine
                    .control(Control::Equalizer(equalizer.output()))?;
            }
        }
        let storage = self.services.storage.clone();
        let config = self.config.clone();
        tokio::task::spawn_blocking(move || storage.save_config(&config))
            .await
            .map_err(|_| "Не удалось сохранить настройки")?
    }
}

fn update(queue: &mut Queue, item: &Track) {
    for row in queue.tracks.iter_mut().filter(|row| row.id == item.id) {
        row.favorite = item.favorite;
        row.local_path.clone_from(&item.local_path);
    }
}
