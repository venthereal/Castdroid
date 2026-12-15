//! TOML persistence for the last session and window geometry.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::state::AppState;

/// Window geometry persisted between launches.
///
/// Wayland does not expose global window coordinates, so `x`/`y` are kept for
/// X11 sessions (and for forward compatibility); width/height are always saved.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 900,
            height: 800,
            x: 0,
            y: 0,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub state: AppState,
    pub window: WindowConfig,
}

impl Config {
    /// `$XDG_CONFIG_HOME/castdroid/config.toml` (usually `~/.config/...`).
    pub fn path() -> PathBuf {
        gtk::glib::user_config_dir()
            .join("castdroid")
            .join("config.toml")
    }

    /// Load the config, falling back to defaults on any error.
    pub fn load() -> Self {
        Self::load_from(&Self::path()).unwrap_or_default()
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("could not read {}", path.display()))?;
        let document: toml::Value =
            toml::from_str(&text).with_context(|| format!("could not parse {}", path.display()))?;
        let has_state = document.get("state").is_some();
        let has_quality_profile = document
            .get("state")
            .and_then(|state| state.get("quality_profile"))
            .is_some();
        let has_record_auto_name = document
            .get("state")
            .and_then(|state| state.get("record_auto_name"))
            .is_some();
        let mut config: Self = document
            .try_into()
            .with_context(|| format!("could not parse {}", path.display()))?;
        if has_state && !has_quality_profile {
            config.state.quality_profile = crate::state::QualityProfile::Custom;
        }
        if has_state && !has_record_auto_name {
            if config.state.record_path == "~/Videos/castdroid.mp4"
                || config.state.record_path == "~/videos/droidcast/castdroid.mp4"
                || config.state.record_path.trim().is_empty()
            {
                config.state.record_path = "~/videos/droidcast/castdroid.mp4".to_owned();
                config.state.record_auto_name = true;
            } else {
                config.state.record_auto_name = false;
            }
        }
        config.state.normalize_control_flags();
        Ok(config)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        let text = toml::to_string_pretty(self).context("could not serialize config")?;
        fs::write(path, text).with_context(|| format!("could not write {}", path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Accent, CaptureSource, Codec};

    #[test]
    fn round_trips_through_toml() {
        let mut config = Config::default();
        config.state.source = CaptureSource::Desktop;
        config.state.vd_w = 2560;
        config.state.vd_h = 1440;
        config.state.codec = Codec::H265;
        config.state.accent = Accent::Aurora;
        config.state.quality_profile = crate::state::QualityProfile::Ultra;
        config.state.desktop_app = "com.example.notes".to_owned();
        config.state.max_fps = None;
        config.state.orientation = Some(90);
        config.window.width = 1024;
        config.window.height = 768;

        let text = toml::to_string_pretty(&config).expect("serialize");
        let parsed: Config = toml::from_str(&text).expect("deserialize");
        assert_eq!(parsed.state.source, CaptureSource::Desktop);
        assert_eq!(parsed.state.vd_w, 2560);
        assert_eq!(parsed.state.codec, Codec::H265);
        assert_eq!(parsed.state.accent, Accent::Aurora);
        assert_eq!(
            parsed.state.quality_profile,
            crate::state::QualityProfile::Ultra
        );
        assert_eq!(parsed.state.desktop_app, "com.example.notes");
        assert_eq!(parsed.state.max_fps, None);
        assert_eq!(parsed.state.orientation, Some(90));
        assert_eq!(parsed.window.width, 1024);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let parsed: Config = toml::from_str("[state]\nbitrate = 20\n").expect("parse");
        assert_eq!(parsed.state.bitrate, 20);
        assert_eq!(parsed.state.source, CaptureSource::Screen);
        assert!(parsed.state.desktop_app.is_empty());
        assert_eq!(parsed.window.width, 900);
    }

    #[test]
    fn loading_config_disables_hid_when_no_control_is_set() {
        let dir = std::env::temp_dir().join(format!(
            "castdroid-test-config-conflicts-{}",
            std::process::id()
        ));
        let path = dir.join("config.toml");
        fs::create_dir_all(&dir).expect("create temp config directory");
        fs::write(
            &path,
            "[state]\nno_control = true\nhid_keyboard = true\nhid_mouse = true\nrecord_path = \"~/Videos/castdroid.mp4\"\n",
        )
        .expect("write config");

        let loaded = Config::load_from(&path).expect("load config");
        assert!(loaded.state.no_control);
        assert!(!loaded.state.hid_keyboard);
        assert!(!loaded.state.hid_mouse);
        assert_eq!(
            loaded.state.quality_profile,
            crate::state::QualityProfile::Custom
        );
        assert_eq!(loaded.state.record_path, "~/videos/droidcast/castdroid.mp4");
        assert!(loaded.state.record_auto_name);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn legacy_custom_recording_path_is_not_auto_renamed() {
        let dir = std::env::temp_dir().join(format!(
            "castdroid-test-recording-config-{}",
            std::process::id()
        ));
        let path = dir.join("config.toml");
        fs::create_dir_all(&dir).expect("create temp config directory");
        fs::write(
            &path,
            "[state]\nrecord_path = \"~/Videos/my-capture.mp4\"\n",
        )
        .expect("write config");

        let loaded = Config::load_from(&path).expect("load config");
        assert_eq!(loaded.state.record_path, "~/Videos/my-capture.mp4");
        assert!(!loaded.state.record_auto_name);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn saves_and_loads_file() {
        let dir = std::env::temp_dir().join(format!("castdroid-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        let mut config = Config::default();
        config.state.bitrate = 42;
        config.save_to(&path).expect("save");
        let loaded = Config::load_from(&path).expect("load");
        assert_eq!(loaded.state.bitrate, 42);
        let _ = fs::remove_dir_all(dir);
    }
}
