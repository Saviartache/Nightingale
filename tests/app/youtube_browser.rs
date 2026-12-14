use crate::core::engine::{Control, PlaybackEvent};
use crate::plugins::providers::embed::{self, Event};
use crate::plugins::providers::{MusicProvider, YouTubeMusicProvider};
use futures::StreamExt;
use std::error::Error;
use std::time::Duration;

// Big Buck Bunny, Blender Foundation. Opt-in probe with no Nightingale account or database.
const PUBLIC_VIDEO: &str = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";

#[tokio::main(flavor = "current_thread")]
pub(super) async fn run() -> Result<(), Box<dyn Error>> {
    let provider = YouTubeMusicProvider::new(crate::network::client()?);
    let track = provider
        .track_link(&PUBLIC_VIDEO.parse()?)?
        .ok_or("Missing video")?;
    let (player, events) = embed::launch(&track, 0, 0.0)?;
    let mut events = events.boxed();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(45);
    let mut pausing = false;
    while let Some((_, event)) = tokio::time::timeout_at(deadline, events.next()).await? {
        match event {
            Event::Audio(PlaybackEvent::Failed(error)) => return Err(error.into()),
            Event::Blocked => return Err("Browser requires a click to start playback".into()),
            Event::Audio(PlaybackEvent::Position(ms)) if ms >= 500 && !pausing => {
                player.control(Control::Pause)?;
                pausing = true;
            }
            Event::Playing(false) if pausing => {
                println!("YouTube browser playback, progress and pause verified");
                return Ok(());
            }
            _ => {}
        }
    }
    Err("Browser disconnected before confirming playback".into())
}
