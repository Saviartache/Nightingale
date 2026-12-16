use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::{LineEffects, Storage};
use crate::core::equalizer::Equalizer;
use crate::i18n::Language;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PixelGrid {
    pub density: f32,
    pub pixel_size: f32,
    pub glow: f32,
    pub speed: f32,
    pub effects: LineEffects,
}

impl Default for PixelGrid {
    fn default() -> Self {
        Self {
            density: 1.0,
            pixel_size: 3.0,
            glow: 1.0,
            speed: 1.0,
            effects: LineEffects::default(),
        }
    }
}

impl PixelGrid {
    pub(crate) const DENSITY: RangeInclusive<f32> = 0.5..=2.0;
    pub(crate) const PIXEL_SIZE: RangeInclusive<f32> = 1.0..=6.0;
    pub(crate) const GLOW: RangeInclusive<f32> = 0.0..=2.0;
    pub(crate) const SPEED: RangeInclusive<f32> = 0.0..=3.0;

    pub(crate) fn valid(self) -> bool {
        Self::DENSITY.contains(&self.density)
            && Self::PIXEL_SIZE.contains(&self.pixel_size)
            && Self::GLOW.contains(&self.glow)
            && Self::SPEED.contains(&self.speed)
            && self.effects.valid()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub language: Language,
    pub volume: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume_before_mute: Option<f32>,
    pub equalizer: Equalizer,
    pub shuffle: bool,
    pub repeat: String,
    pub start_mini: bool,
    pub check_updates: bool,
    pub restore_queue: bool,
    pub record_history: bool,
    pub show_artwork: bool,
    pub obs_enabled: bool,
    pub pixel_grid: PixelGrid,
    pub auto_advance: bool,
    pub smart_queue: bool,
    pub search_artists: bool,
    pub preload_next: bool,
    pub ask_quality: bool,
    pub block_ads: bool,
    pub download_limit: usize,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub disabled_providers: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub provider_urls: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden_sidebar: BTreeSet<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub service_order: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recent_playlists: Vec<i64>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: Language::default(),
            volume: 0.8,
            volume_before_mute: None,
            equalizer: Equalizer::default(),
            shuffle: false,
            repeat: "off".into(),
            start_mini: false,
            check_updates: true,
            restore_queue: true,
            record_history: true,
            show_artwork: true,
            obs_enabled: false,
            pixel_grid: PixelGrid::default(),
            auto_advance: true,
            smart_queue: false,
            search_artists: true,
            preload_next: true,
            ask_quality: true,
            block_ads: true,
            download_limit: 3,
            disabled_providers: BTreeSet::new(),
            provider_urls: BTreeMap::new(),
            hidden_sidebar: BTreeSet::new(),
            service_order: Vec::new(),
            recent_playlists: Vec::new(),
        }
    }
}

impl Config {
    pub fn sidebar_visible(&self, id: &str) -> bool {
        !self.hidden_sidebar.contains(id)
    }

    fn validate(&self) -> Result<(), String> {
        if !(0.0..=1.0).contains(&self.volume)
            || self
                .volume_before_mute
                .is_some_and(|v| !(v > 0.0 && v <= 1.0))
            || !self.equalizer.valid()
            || !self.pixel_grid.valid()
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
        super::write_json(&path, config).map_err(|e| e.to_string())
    }
}
