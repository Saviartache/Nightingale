use super::*;
use serde_json::Value;

impl Player {
    pub(super) async fn init(&mut self) {
        let presets: Vec<_> = Preset::ALL
            .iter()
            .filter(|&&p| p != Preset::Custom)
            .map(ToString::to_string)
            .collect();
        self.services
            .emit(json!({"type":"presets", "presets":presets}))
            .await;
        self.publish_queue().await;
        self.publish().await;
    }

    pub(super) fn length(&self) -> u64 {
        if self.duration != 0 {
            self.duration
        } else {
            self.queue.current().map_or(0, |item| item.duration_ms)
        }
    }

    pub(super) async fn progress(&mut self, position: u64) {
        self.position = position;
        self.services
            .emit(json!({"type":"position", "position":position}))
            .await;
        if self.last_save_attempt.abs_diff(position) >= 10_000
            && let Err(error) = self.checkpoint().await
        {
            self.services.notice(error).await;
        }
    }

    pub(super) async fn checkpoint(&mut self) -> Result<(), String> {
        // A failed full save leaves the database pointing at the previous queue.
        let Some(saved) = self.saved_at else {
            return self.save_queue().await;
        };
        if self.queue.current().is_some() && self.position != saved {
            self.last_save_attempt = self.position;
            self.services
                .db
                .checkpoint(self.queue.index, self.position)
                .await?;
            self.saved_at = Some(self.position);
        }
        Ok(())
    }

    pub(super) async fn save_queue(&mut self) -> Result<(), String> {
        self.publish_queue().await;
        let queue = self.queue.snapshot(|t| self.services.providers.bookmark(t));
        self.saved_at = None;
        self.last_save_attempt = self.position;
        self.services.db.save_playback(queue, self.position).await?;
        self.saved_at = Some(self.position);
        Ok(())
    }

    pub(super) async fn publish_queue(&mut self) {
        let items: Value = (0..self.queue.tracks.len())
            .filter_map(|rank| self.queue.slot(rank))
            .map(|slot| track(&self.services, &self.queue.tracks[slot]))
            .collect();
        self.services
            .emit(json!({"type":"queue","tracks":items}))
            .await;
    }

    pub(super) async fn publish(&mut self) {
        let eq = self.config.equalizer;
        let current = self.queue.current();
        let upcoming = self.queue.upcoming_where(false, |t| {
            t.local_path.is_some() || self.services.providers.can_stream(t)
        });
        let next = upcoming.is_some_and(|t| current.is_none_or(|c| c.id != t.id));
        self.services.emit(json!({
            "type":"playback",
            "track": current.map(|t| track(&self.services, t)),
            "playing": self.phase == Phase::Playing,
            "loading": matches!(self.phase, Phase::WaitingForFocus | Phase::Loading),
            "position": self.position, "duration": self.length(), "speed": f32::from(self.speed) / 100.0,
            "next": next, "shuffle": self.queue.shuffle,
            "repeat": match self.queue.repeat_mode() { Repeat::Off => 0, Repeat::All => 1, Repeat::One => 2 },
            "preset": if eq.enabled { eq.preset.to_string() } else { String::new() },
        })).await;
    }
}
