//! Persistent application state shared by the UI and the command builders.

use serde::{Deserialize, Serialize};

/// Which capture source scrcpy should use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureSource {
    #[default]
    Screen,
    Camera,
    Desktop,
}

impl CaptureSource {
    pub const ALL: [Self; 3] = [Self::Screen, Self::Camera, Self::Desktop];

    pub fn label(self) -> &'static str {
        match self {
            Self::Screen => "Screen",
            Self::Camera => "Camera",
            Self::Desktop => "Desktop",
        }
    }
}

/// Audio routing mode. `System` is scrcpy's default (no flag).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioMode {
    #[default]
    System,
    Mic,
    Off,
}

impl AudioMode {
    pub fn next(self) -> Self {
        match self {
            Self::System => Self::Mic,
            Self::Mic => Self::Off,
            Self::Off => Self::System,
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::System => "SYS",
            Self::Mic => "MIC",
            Self::Off => "OFF",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::System => "audio-volume-high-symbolic",
            Self::Mic => "audio-input-microphone-symbolic",
            Self::Off => "audio-volume-muted-symbolic",
        }
    }
}

/// Video codec passed to scrcpy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Codec {
    #[default]
    H264,
    H265,
    Av1,
}

impl Codec {
    pub fn value(self) -> &'static str {
        match self {
            Self::H264 => "h264",
            Self::H265 => "h265",
            Self::Av1 => "av1",
        }
    }
}

/// SDL renderer used by the scrcpy window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Renderer {
    #[default]
    OpenGles2,
    OpenGl,
    Vulkan,
    Software,
}

impl Renderer {
    pub fn env_value(self) -> &'static str {
        match self {
            Self::OpenGles2 => "opengles2",
            Self::OpenGl => "opengl",
            Self::Vulkan => "vulkan",
            Self::Software => "software",
        }
    }
}

/// One-click quality presets shared by Screen and Desktop capture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityProfile {
    Custom,
    Low,
    Mid,
    #[default]
    High,
    Ultra,
    Extreme,
}

impl QualityProfile {
    pub const ALL: [Self; 6] = [
        Self::Custom,
        Self::Low,
        Self::Mid,
        Self::High,
        Self::Ultra,
        Self::Extreme,
    ];

    pub fn from_index(index: u32) -> Self {
        Self::ALL
            .get(index as usize)
            .copied()
            .unwrap_or(Self::Custom)
    }

    pub fn index(self) -> u32 {
        Self::ALL
            .iter()
            .position(|profile| *profile == self)
            .unwrap_or(0) as u32
    }
}

/// Accent palette used by the CSS provider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    #[default]
    Blue,
    Rust,
    BlueRust,
    Ocean,
    Aurora,
    Emerald,
}

impl Accent {
    pub const ALL: [Self; 6] = [
        Self::Blue,
        Self::Rust,
        Self::BlueRust,
        Self::Ocean,
        Self::Aurora,
        Self::Emerald,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Blue => "Adwaita Blue",
            Self::Rust => "Rust Orange",
            Self::BlueRust => "Blue to Rust",
            Self::Ocean => "Ocean",
            Self::Aurora => "Aurora",
            Self::Emerald => "Emerald",
        }
    }

    pub fn css_class(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Rust => "rust",
            Self::BlueRust => "blue-rust",
            Self::Ocean => "ocean",
            Self::Aurora => "aurora",
            Self::Emerald => "emerald",
        }
    }

    pub fn colors(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Blue => ("#3584e4", "#3584e4", "#1c71d8"),
            Self::Rust => ("#e45b35", "#e45b35", "#c94a27"),
            Self::BlueRust => ("#3584e4", "#e45b35", "#1c71d8"),
            Self::Ocean => ("#06b6d4", "#2563eb", "#0891b2"),
            Self::Aurora => ("#8b5cf6", "#ec4899", "#7c3aed"),
            Self::Emerald => ("#10b981", "#14b8a6", "#059669"),
        }
    }
}

/// Every option that survives an application restart.
///
/// The defaults intentionally mirror the HTML prototype's initial state.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    // Tool overrides. Empty values use Castdroid-managed tools, then PATH.
    pub scrcpy_path: String,
    pub adb_path: String,
    // Capture source
    pub source: CaptureSource,
    pub quality_profile: QualityProfile,

    // Screen mode
    pub hid_keyboard: bool,
    pub hid_mouse: bool,
    pub gamepad: bool,
    pub gamepad_mode: String,
    pub gamepad_id: String,

    // Camera mode
    pub camera_id: String,
    pub camera_aspect: String,
    pub camera_torch: bool,
    pub camera_zoom: f64,

    // Desktop (virtual display) mode
    pub vd_w: u32,
    pub vd_h: u32,
    pub vd_dpi: u32,
    pub ratio_lock: bool,
    pub vd_bg: String,
    pub desktop_app: String,

    // Shared video / engine parameters
    pub max_resolution: u32,
    pub codec: Codec,
    #[serde(default)]
    pub max_fps: Option<u32>,
    #[serde(default)]
    pub orientation: Option<u32>,
    pub renderer: Renderer,
    pub vsync: bool,
    pub unlock_codec: bool,
    pub bitrate: u32,

    // Session behaviour
    pub stay_awake: bool,
    pub keep_active: bool,
    pub screen_off: bool,
    pub audio: AudioMode,
    pub always_on_top: bool,
    pub fullscreen: bool,
    pub borderless: bool,
    pub save_pos: bool,
    pub no_control: bool,
    pub record: bool,
    pub record_path: String,
    pub record_auto_name: bool,

    // Appearance
    pub accent: Accent,
    pub dark_mode: bool,

    // Last selected device (not shown in the prototype but persisted for UX)
    pub selected_device: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            scrcpy_path: String::new(),
            adb_path: String::new(),
            source: CaptureSource::Screen,
            quality_profile: QualityProfile::High,
            hid_keyboard: false,
            hid_mouse: false,
            gamepad: false,
            gamepad_mode: "uhid".to_owned(),
            gamepad_id: String::new(),
            camera_id: "0".to_owned(),
            camera_aspect: "default".to_owned(),
            camera_torch: false,
            camera_zoom: 1.0,
            vd_w: 1920,
            vd_h: 1080,
            vd_dpi: 320,
            ratio_lock: true,
            vd_bg: "#1a1a1a".to_owned(),
            desktop_app: String::new(),
            max_resolution: 1920,
            codec: Codec::H264,
            max_fps: Some(60),
            orientation: None,
            renderer: Renderer::OpenGles2,
            vsync: true,
            unlock_codec: false,
            bitrate: 8,
            stay_awake: true,
            keep_active: false,
            screen_off: true,
            audio: AudioMode::System,
            always_on_top: false,
            fullscreen: false,
            borderless: false,
            save_pos: true,
            no_control: false,
            record: false,
            record_path: "~/videos/droidcast/castdroid.mp4".to_owned(),
            record_auto_name: true,
            accent: Accent::Blue,
            dark_mode: true,
            selected_device: None,
        }
    }
}

impl AppState {
    pub fn apply_quality_profile(&mut self, profile: QualityProfile) {
        self.quality_profile = profile;
        match profile {
            QualityProfile::Custom => {}
            QualityProfile::Low => {
                self.max_resolution = 1280;
                self.max_fps = Some(30);
                self.bitrate = 2;
                self.vd_w = 1280;
                self.vd_h = 720;
                self.vd_dpi = 180;
            }
            QualityProfile::Mid => {
                self.max_resolution = 1920;
                self.max_fps = Some(30);
                self.bitrate = 4;
                self.vd_w = 1600;
                self.vd_h = 900;
                self.vd_dpi = 240;
            }
            QualityProfile::High => {
                self.max_resolution = 1920;
                self.max_fps = Some(60);
                self.bitrate = 8;
                self.vd_w = 1920;
                self.vd_h = 1080;
                self.vd_dpi = 320;
            }
            QualityProfile::Ultra => {
                self.max_resolution = 2560;
                self.max_fps = Some(60);
                self.bitrate = 12;
                self.vd_w = 2560;
                self.vd_h = 1440;
                self.vd_dpi = 420;
            }
            QualityProfile::Extreme => {
                self.max_resolution = 3840;
                self.max_fps = Some(120);
                self.bitrate = 20;
                self.vd_w = 3840;
                self.vd_h = 2160;
                self.vd_dpi = 560;
            }
        }
    }

    pub fn set_no_control(&mut self, enabled: bool) {
        self.no_control = enabled;
        if enabled {
            self.hid_keyboard = false;
            self.hid_mouse = false;
        }
    }

    pub fn set_hid_keyboard(&mut self, enabled: bool) {
        self.hid_keyboard = enabled;
        if enabled {
            self.no_control = false;
        }
    }

    pub fn set_hid_mouse(&mut self, enabled: bool) {
        self.hid_mouse = enabled;
        if enabled {
            self.no_control = false;
        }
    }

    pub fn normalize_control_flags(&mut self) {
        if self.no_control {
            self.hid_keyboard = false;
            self.hid_mouse = false;
        }
    }

    /// Expand a leading `~` because scrcpy is spawned directly (without a shell).
    pub fn expanded_record_path(&self) -> String {
        expand_tilde(&self.record_path)
    }
}

/// Expand `~/...` using `$HOME`.
pub fn expand_tilde(path: &str) -> String {
    if path == "~" {
        return std::env::var("HOME").unwrap_or_else(|_| path.to_owned());
    }
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{home}/{rest}");
        }
    }
    path.to_owned()
}

/// Shorten an absolute home path back to `~/...` for display/persistence.
pub fn contract_home(path: &str) -> String {
    if let Ok(home) = std::env::var("HOME") {
        if let Some(rest) = path.strip_prefix(&home) {
            if rest.is_empty() {
                return "~".to_owned();
            }
            if rest.starts_with('/') {
                return format!("~{rest}");
            }
        }
    }
    path.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_prototype() {
        let state = AppState::default();
        assert_eq!(state.source, CaptureSource::Screen);
        assert_eq!(state.quality_profile, QualityProfile::High);
        assert_eq!(state.vd_w, 1920);
        assert_eq!(state.vd_h, 1080);
        assert_eq!(state.vd_dpi, 320);
        assert_eq!(state.max_resolution, 1920);
        assert_eq!(state.max_fps, Some(60));
        assert_eq!(state.bitrate, 8);
        assert_eq!(state.audio, AudioMode::System);
        assert!(state.stay_awake);
        assert!(state.screen_off);
        assert!(state.save_pos);
        assert_eq!(state.record_path, "~/videos/droidcast/castdroid.mp4");
        assert!(state.record_auto_name);
    }

    #[test]
    fn quality_profiles_apply_source_specific_dimensions_and_shared_quality() {
        let mut state = AppState::default();
        let profiles = [
            (QualityProfile::Low, 1280, 30, 2, (1280, 720, 180)),
            (QualityProfile::Mid, 1920, 30, 4, (1600, 900, 240)),
            (QualityProfile::High, 1920, 60, 8, (1920, 1080, 320)),
            (QualityProfile::Ultra, 2560, 60, 12, (2560, 1440, 420)),
            (QualityProfile::Extreme, 3840, 120, 20, (3840, 2160, 560)),
        ];
        for (profile, resolution, fps, bitrate, desktop) in profiles {
            state.apply_quality_profile(profile);
            assert_eq!(state.quality_profile, profile);
            assert_eq!(state.max_resolution, resolution);
            assert_eq!(state.max_fps, Some(fps));
            assert_eq!(state.bitrate, bitrate);
            assert_eq!((state.vd_w, state.vd_h, state.vd_dpi), desktop);
        }

        state.apply_quality_profile(QualityProfile::Custom);
        assert_eq!(state.quality_profile, QualityProfile::Custom);
        assert_eq!(state.max_fps, Some(120));
    }

    #[test]
    fn audio_cycles() {
        assert_eq!(AudioMode::System.next(), AudioMode::Mic);
        assert_eq!(AudioMode::Mic.next(), AudioMode::Off);
        assert_eq!(AudioMode::Off.next(), AudioMode::System);
    }

    #[test]
    fn no_control_and_hid_flags_are_mutually_exclusive() {
        let mut state = AppState::default();
        state.set_hid_keyboard(true);
        state.set_hid_mouse(true);
        state.set_no_control(true);
        assert!(state.no_control);
        assert!(!state.hid_keyboard);
        assert!(!state.hid_mouse);

        state.set_hid_mouse(true);
        assert!(!state.no_control);
        assert!(state.hid_mouse);
    }

    #[test]
    fn normalizes_conflicting_saved_control_flags() {
        let mut state = AppState {
            no_control: true,
            hid_keyboard: true,
            hid_mouse: true,
            ..AppState::default()
        };
        state.normalize_control_flags();
        assert!(state.no_control);
        assert!(!state.hid_keyboard);
        assert!(!state.hid_mouse);
    }

    #[test]
    fn tilde_round_trip() {
        let home = std::env::var("HOME").unwrap();
        let expanded = expand_tilde("~/Videos/castdroid.mp4");
        assert_eq!(expanded, format!("{home}/Videos/castdroid.mp4"));
        assert_eq!(contract_home(&expanded), "~/Videos/castdroid.mp4");
    }
}
