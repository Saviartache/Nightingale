use crate::{Command, Services, artwork, catalog, player};
use std::path::PathBuf;
use std::sync::Mutex;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::{mpsc, watch};

pub struct Client {
    catalog: mpsc::Sender<Command>,
    player: mpsc::Sender<Command>,
    focus: watch::Sender<u8>,
    events: Mutex<mpsc::Receiver<String>>,
    services: Services,
    runtime: Runtime,
}

impl Client {
    pub fn open(root: PathBuf) -> Result<Self, String> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(8)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let (output, events) = mpsc::channel(16);
        let (catalog, browse) = mpsc::channel(32);
        let (player, controls) = mpsc::channel(32);
        let (selections, changes) = mpsc::channel(4);
        let (focus, levels) = watch::channel(0);
        let services = {
            let _guard = runtime.enter();
            Services::new(root, output)?
        };
        let audio = runtime.block_on(player::Player::open(services.clone()))?;
        runtime.spawn(audio.run(controls, changes, levels));
        runtime.spawn(catalog::run(services.clone(), browse, selections));
        Ok(Self {
            catalog,
            player,
            focus,
            events: Mutex::new(events),
            services,
            runtime,
        })
    }

    pub fn send(&self, action: String, value: String, number: i64) -> bool {
        if action.len() > 32 || value.len() > 16_384 {
            return false;
        }
        let sender = match action.as_str() {
            "focus" => return self.focus.send(number.clamp(0, 100) as u8).is_ok(),
            "play" | "pause" | "stop" | "previous" | "next" | "seek" | "jump" | "clear"
            | "speed" | "shuffle" | "repeat" | "preset" => &self.player,
            _ => &self.catalog,
        };
        sender
            .try_send(Command {
                action,
                value,
                number,
            })
            .is_ok()
    }

    // Called by the single Android IO consumer. An idle player never polls the JVM.
    pub fn receive(&self) -> Option<String> {
        self.events.lock().ok()?.blocking_recv()
    }

    pub fn cover(&self, key: &str) -> Option<Vec<u8>> {
        let (provider, url) = key.split_once('\n')?;
        self.runtime
            .block_on(artwork::fetch(&self.services, provider, url))
    }
}
