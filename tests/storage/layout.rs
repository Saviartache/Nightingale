use super::Storage;

#[test]
fn pixel_grid_settings_support_legacy_and_partial_configs_and_round_trip() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let legacy: super::Config = serde_json::from_str("{}").unwrap();
    assert_eq!(legacy.pixel_grid, super::PixelGrid::default());
    let mut config: super::Config = serde_json::from_str(r#"{"pixel_grid":{"speed":0}}"#).unwrap();
    assert_eq!(config.pixel_grid.density, 1.0);
    assert_eq!(config.pixel_grid.pixel_size, 3.0);
    assert_eq!(config.pixel_grid.glow, 1.0);
    assert_eq!(config.pixel_grid.speed, 0.0);
    assert!(!config.pixel_grid.effects.is_active());
    assert_eq!(config.pixel_grid.effects.delay_ms, 180);
    config.pixel_grid.density = 2.0;
    config.pixel_grid.pixel_size = 1.0;
    config.pixel_grid.glow = 0.0;
    storage.save_config(&config).unwrap();
    assert_eq!(storage.config().unwrap(), config);
}

#[test]
fn line_effects_mix_and_persist_without_enabling_other_effects() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let mut config: super::Config =
        serde_json::from_str(r#"{"pixel_grid":{"effects":{"blur":0.25,"trails":0.6,"echo":1}}}"#)
            .unwrap();
    assert_eq!(
        config.pixel_grid.effects,
        super::LineEffects {
            thickness: 1.0,
            spacing: 1.0,
            vertical_gap: 0.0,
            detail: 1.0,
            blur: 0.25,
            trails: 0.6,
            echo: 1.0,
            ..Default::default()
        }
    );
    assert!(config.pixel_grid.effects.is_active());
    config.pixel_grid.effects.thickness = 0.25;
    config.pixel_grid.effects.spacing = 0.0;
    config.pixel_grid.effects.vertical_gap = 0.75;
    config.pixel_grid.effects.detail = 2.5;
    config.pixel_grid.effects.delay_ms = 400;
    storage.save_config(&config).unwrap();
    assert_eq!(storage.config().unwrap(), config);
    config.pixel_grid.effects = super::LineEffects {
        delay_ms: 60,
        ..Default::default()
    };
    storage.save_config(&config).unwrap();
    let restored = storage.config().unwrap();
    assert_eq!(restored, config);
    assert!(!restored.pixel_grid.effects.is_active());
}

#[test]
fn each_line_effect_can_be_enabled_independently_and_rejects_invalid_strength() {
    let defaults = serde_json::to_value(super::LineEffects::default()).unwrap();
    for (name, value) in defaults.as_object().unwrap() {
        let (min, neutral, max) = match name.as_str() {
            "delay_ms" | "lines" => continue,
            "thickness" | "detail" => (0.25, 1.0, 2.5),
            "spacing" => (0.0, 1.0, 2.5),
            _ => (0.0, 0.0, 1.0),
        };
        assert_eq!(value.as_f64(), Some(neutral), "{name}");
        for strength in [min - 0.01, min, neutral, max, max + 0.01] {
            let grid: super::PixelGrid = serde_json::from_value(serde_json::json!({
                "effects": { (name): strength }
            }))
            .unwrap();
            let valid = (min..=max).contains(&strength);
            assert_eq!(grid.valid(), valid, "{name} {strength}");
            let active = strength > neutral || (neutral == 1.0 && strength < neutral);
            assert_eq!(grid.effects.is_active(), active, "{name} {strength}");
        }
    }
}

#[test]
fn individual_line_settings_default_to_neutral_and_round_trip_in_band_order() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let neutral = super::LineTuning {
        offset: 0.0,
        thickness: 1.0,
        amplitude: 1.0,
        detail: 1.0,
        brightness: 1.0,
        sensitivity: 1.0,
        speed: 1.0,
    };
    let legacy: super::LineEffects = serde_json::from_str(r#"{"blur":0.5}"#).unwrap();
    assert_eq!(legacy.lines, [neutral; 3]);
    let config: super::Config = serde_json::from_str(
        r#"{"pixel_grid":{"effects":{"lines":[
            {"offset":-0.4,"thickness":2.5,"amplitude":0.5},
            {"detail":0.25,"brightness":0},
            {"sensitivity":2,"speed":3}
        ]}}}"#,
    )
    .unwrap();
    let [bass, mids, treble] = config.pixel_grid.effects.lines;
    assert_eq!(bass.offset, -0.4);
    assert_eq!(bass.speed, neutral.speed);
    assert_eq!(mids.brightness, 0.0);
    assert_eq!(mids.offset, neutral.offset);
    assert_eq!(treble.speed, 3.0);
    assert_eq!(treble.detail, neutral.detail);
    storage.save_config(&config).unwrap();
    assert_eq!(storage.config().unwrap(), config);
}

#[test]
fn each_band_validates_its_own_tuning_independently_of_filters() {
    for (name, min, neutral, max) in [
        ("offset", -0.4, 0.0, 0.4),
        ("thickness", 0.25, 1.0, 2.5),
        ("amplitude", 0.0, 1.0, 2.0),
        ("detail", 0.25, 1.0, 2.5),
        ("brightness", 0.0, 1.0, 2.0),
        ("sensitivity", 0.0, 1.0, 2.0),
        ("speed", 0.0, 1.0, 3.0),
    ] {
        for band in 0_usize..3 {
            for value in [min - 0.01, min, neutral, max, max + 0.01] {
                let mut lines = serde_json::json!([{}, {}, {}]);
                lines[band][name] = serde_json::json!(value);
                let fx: super::LineEffects =
                    serde_json::from_value(serde_json::json!({ "lines": lines })).unwrap();
                let valid = (min..=max).contains(&value);
                assert_eq!(fx.valid(), valid, "{band} {name} {value}");
                assert_eq!(fx.is_active(), value != neutral, "{band} {name} {value}");
                assert!(!fx.has_filters());
            }
        }
    }
}

#[test]
fn invalid_pixel_grid_values_cannot_replace_the_saved_config() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let original = storage.config().unwrap();
    for data in [
        r#"{"pixel_grid":{"density":0}}"#,
        r#"{"pixel_grid":{"pixel_size":7}}"#,
        r#"{"pixel_grid":{"glow":-1}}"#,
        r#"{"pixel_grid":{"speed":4}}"#,
        r#"{"pixel_grid":{"effects":{"delay_ms":59}}}"#,
        r#"{"pixel_grid":{"effects":{"delay_ms":401}}}"#,
        r#"{"pixel_grid":{"effects":{"glitch":1.1}}}"#,
        r#"{"pixel_grid":{"effects":{"thickness":0.24}}}"#,
        r#"{"pixel_grid":{"effects":{"spacing":-0.01}}}"#,
        r#"{"pixel_grid":{"effects":{"vertical_gap":1.01}}}"#,
        r#"{"pixel_grid":{"effects":{"detail":2.51}}}"#,
        r#"{"pixel_grid":{"effects":{"lines":[{},{},{"offset":0.41}]}}}"#,
    ] {
        let invalid = serde_json::from_str(data).unwrap();
        assert!(storage.save_config(&invalid).is_err());
    }
    assert_eq!(storage.config().unwrap(), original);
}

#[test]
fn equalizer_defaults_to_bypass_and_persists_manual_sound_behind_a_preset() {
    use crate::core::equalizer::{Curve, Preset};

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let mut config: super::Config = serde_json::from_str(r#"{"volume":0.5}"#).unwrap();
    assert_eq!(config.equalizer.output(), Curve::default());
    config.equalizer.set_band(5, -5);
    config.equalizer.set_preamp(Some(2));
    let saved = config.equalizer.output();
    config.equalizer.select(Preset::Jazz);
    storage.save_config(&config).unwrap();
    let mut restored = storage.config().unwrap();
    assert_eq!(restored, config);
    restored.equalizer.select(Preset::Custom);
    assert_eq!(restored.equalizer.output(), saved);
}

#[test]
fn out_of_range_equalizer_values_cannot_replace_the_saved_config() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let original = storage.config().unwrap();
    for data in [
        r#"{"equalizer":{"custom":{"gains":[0,0,0,0,0,0,0,0,0,13]}}}"#,
        r#"{"equalizer":{"custom":{"preamp":-13}}}"#,
    ] {
        let invalid = serde_json::from_str(data).unwrap();
        assert!(storage.save_config(&invalid).is_err());
        assert_eq!(storage.config().unwrap(), original);
    }
}

#[test]
fn old_config_preserves_playback_defaults_and_new_preferences_round_trip() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let mut config: super::Config =
        serde_json::from_str(r#"{"shuffle":true,"auto_ffmpeg":false}"#).unwrap();
    assert!(config.shuffle);
    assert!(config.restore_queue && config.record_history && config.show_artwork);
    assert!(config.auto_advance && config.preload_next && config.ask_quality);
    assert!(!config.start_mini);
    assert!(config.check_updates);
    assert!(!config.obs_enabled);
    config.restore_queue = false;
    config.record_history = false;
    config.show_artwork = false;
    config.auto_advance = false;
    config.preload_next = false;
    config.ask_quality = false;
    config.start_mini = true;
    config.check_updates = false;
    config.obs_enabled = true;
    storage.save_config(&config).unwrap();
    assert_eq!(storage.config().unwrap(), config);
    let saved = std::fs::read(storage.root.join("config.json")).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert!(json.get("auto_ffmpeg").is_none());
}

#[test]
fn language_defaults_to_russian_and_survives_config_updates() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    for (json, language) in [
        (r#"{"volume":0.4}"#, "ru"),
        (r#"{"volume":0.4,"language":"en"}"#, "en"),
        (r#"{"volume":0.4,"language":"ru"}"#, "ru"),
        (r#"{"volume":0.4,"language":"unknown"}"#, "ru"),
    ] {
        let config = serde_json::from_str(json).unwrap();
        storage.save_config(&config).unwrap();
        let loaded = storage.config().unwrap();
        assert_eq!(loaded.volume, 0.4);
        assert_eq!(serde_json::to_value(loaded).unwrap()["language"], language);
    }
}

#[test]
fn navigation_preferences_default_to_visible_and_round_trip() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let mut config: super::Config = serde_json::from_str(r#"{"volume":0.3}"#).unwrap();
    assert!(config.disabled_providers.is_empty());
    assert!(config.sidebar_visible("home"));
    config.disabled_providers.insert("youtube".into());
    config.hidden_sidebar.insert("home".into());
    storage.save_config(&config).unwrap();
    let saved = storage.config().unwrap();
    assert_eq!(saved, config);
    assert!(!saved.sidebar_visible("home"));
    assert!(saved.sidebar_visible("settings"));
}

#[test]
fn fresh_storage_creates_only_the_config_and_reads_without_creating_directories() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    assert_eq!(storage.config().unwrap(), super::Config::default());
    assert!(!storage.resolve("music/missing.wav").unwrap().exists());
    storage.clear_cache().unwrap();
    assert_eq!(std::fs::read_dir(&storage.root).unwrap().count(), 1);
}

#[test]
fn reopening_prunes_only_empty_directories_owned_by_the_player() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let empty = [
        "temp",
        "downloads",
        "backups/music",
        "backups/artwork",
        "cache",
        "logs",
        "providers/youtube",
    ];
    for dir in empty {
        std::fs::create_dir_all(storage.root.join(dir)).unwrap();
    }
    std::fs::create_dir(storage.root.join("music")).unwrap();
    std::fs::write(storage.root.join("music/song.wav"), b"keep").unwrap();
    std::fs::create_dir(storage.root.join("personal")).unwrap();
    let storage = Storage::at(storage.root).unwrap();
    for dir in empty.into_iter().chain(["backups", "providers"]) {
        assert!(!storage.root.join(dir).exists(), "{dir}");
    }
    assert!(storage.root.join("personal").is_dir());
    assert_eq!(
        std::fs::read(storage.root.join("music/song.wav")).unwrap(),
        b"keep"
    );
}

#[cfg(unix)]
#[test]
fn reopening_does_not_follow_links_during_cleanup() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let other = temp.path().join("external");
    std::fs::create_dir_all(other.join("youtube")).unwrap();
    let link = storage.root.join("providers");
    std::os::unix::fs::symlink(&other, &link).unwrap();
    Storage::at(storage.root).unwrap();
    assert!(link.is_symlink());
    assert!(other.join("youtube").is_dir());
}

#[cfg(all(unix, feature = "catalog"))]
#[test]
fn media_directories_are_private_and_reject_symbolic_links() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let music = storage.ensure_dir("music").unwrap();
    assert_eq!(music.metadata().unwrap().permissions().mode() & 0o077, 0);
    std::os::unix::fs::symlink(temp.path(), storage.root.join("backups")).unwrap();
    assert!(storage.ensure_dir("backups/music").is_err());
    assert!(!temp.path().join("music").exists());
}

#[cfg(unix)]
#[test]
fn cache_cleanup_rejects_a_link_to_another_directory() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let other = temp.path().join("other");
    std::fs::create_dir(&other).unwrap();
    std::os::unix::fs::symlink(&other, storage.root.join("cache")).unwrap();
    assert!(storage.clear_cache().is_err());
    assert!(other.is_dir());
}
