use std::fs::File;
use std::io::{Read, Write};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::Storage;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: String,
    pub block_ads: bool,
    pub download_limit: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            volume: 0.8,
            shuffle: false,
            repeat: "off".into(),
            block_ads: true,
            download_limit: 3,
        }
    }
}

impl Config {
    fn validate(&self) -> Result<(), String> {
        if !(0.0..=1.0).contains(&self.volume)
            || !(1..=8).contains(&self.download_limit)
            || !matches!(self.repeat.as_str(), "off" | "one" | "all")
        {
            return Err("Недопустимые параметры config.json".into());
        }
        Ok(())
    }
}

impl Storage {
    pub fn config(&self) -> Result<Config, String> {
        let file = File::open(self.resolve("config.json")?).map_err(|e| e.to_string())?;
        let mut data = Vec::new();
        file.take(65_537)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        if data.len() > 65_536 {
            return Err("Файл config.json слишком большой".into());
        }
        let config: Config = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        config.validate()?;
        Ok(config)
    }

    pub fn save_config(&self, config: &Config) -> Result<(), String> {
        config.validate()?;
        let path = self.resolve("config.json")?;
        let mut file = NamedTempFile::new_in(&self.root).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?;
        file.write_all(&bytes)
            .and_then(|_| file.as_file().sync_all())
            .map_err(|e| e.to_string())?;
        file.persist(path).map_err(|e| e.error.to_string())?;
        Ok(())
    }
}
