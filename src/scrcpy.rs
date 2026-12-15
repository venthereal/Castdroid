//! scrcpy argument construction and parsing helpers.
//!
//! The prototype's `updateCli()` logic is mirrored here, with two deliberate
//! compatibility fixes for current scrcpy releases:
//!
//! * the background colour flag is `--background-color` (there is no
//!   `--window-bg` option in scrcpy 2.x/3.x/5.x);
//! * `--power-on` does not exist. scrcpy powers the device on by default, so
//!   the "Keep Active" toggle adds `--no-power-on` when it is disabled.

use crate::state::{AppState, AudioMode, CaptureSource, Codec, Renderer};

/// A fully-resolved process invocation (program, args and environment).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

impl CommandSpec {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
        }
    }

    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// Shell-like representation used by the live CLI preview and logs.
    pub fn command_line(&self) -> String {
        let mut out = String::new();
        for (key, value) in &self.env {
            out.push_str(key);
            out.push('=');
            out.push_str(&shell_quote(value));
            out.push(' ');
        }
        out.push_str(&shell_quote(&self.program));
        for arg in &self.args {
            out.push(' ');
            out.push_str(&shell_quote(arg));
        }
        out
    }
}

/// Quote an argument only when necessary, keeping the preview readable.
pub fn shell_quote(value: &str) -> String {
    let safe = !value.is_empty()
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(
                    c,
                    '-' | '_' | '.' | '/' | ':' | '=' | '+' | ',' | '@' | '%' | '#'
                )
        });
    if safe {
        return value.to_owned();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Build the complete scrcpy invocation for the given state and device.
#[cfg(test)]
fn build_scrcpy_command(state: &AppState, serial: Option<&str>) -> CommandSpec {
    build_scrcpy_command_with_program(state, serial, "scrcpy")
}

/// Build a scrcpy invocation using the resolved executable path.
pub fn build_scrcpy_command_with_program(
    state: &AppState,
    serial: Option<&str>,
    program: impl Into<String>,
) -> CommandSpec {
    let mut spec = CommandSpec::new(program);

    if let Some(serial) = serial.filter(|serial| !serial.is_empty()) {
        spec = spec.arg("-s").arg(serial);
    }

    // --- HID input -------------------------------------------------------
    // `--otg` replaces the whole video session, so it is only valid for plain
    // display mirroring. Camera and virtual-display sessions still accept the
    // individual UHID input flags.
    if !state.no_control {
        if state.gamepad {
            spec = spec.arg(if state.gamepad_mode == "aoa" {
                "--gamepad=aoa"
            } else {
                "--gamepad=uhid"
            });
        }
        if state.hid_keyboard && state.hid_mouse && state.source == CaptureSource::Screen {
            spec = spec.arg("--otg");
        } else {
            if state.hid_keyboard {
                spec = spec.arg("--keyboard=uhid");
            }
            if state.hid_mouse {
                spec = spec.arg("--mouse=uhid");
            }
        }
    }

    // --- Capture source -------------------------------------------------
    match state.source {
        CaptureSource::Screen => {
            if state.max_resolution > 0 {
                spec = spec.arg(format!("-m{}", state.max_resolution));
            }
        }
        CaptureSource::Camera => {
            spec = spec.arg("--video-source=camera");
            if !state.camera_id.trim().is_empty() {
                spec = spec.arg(format!("--camera-id={}", state.camera_id.trim()));
            }
            if state.camera_aspect != "default" && !state.camera_aspect.trim().is_empty() {
                spec = spec.arg(format!("--camera-ar={}", state.camera_aspect.trim()));
            }
            if state.camera_torch {
                spec = spec.arg("--camera-torch");
            }
            if state.camera_zoom > 1.0 {
                spec = spec.arg(format!("--camera-zoom={:.1}", state.camera_zoom));
            }
            if state.max_resolution > 0 {
                spec = spec.arg(format!("-m{}", state.max_resolution));
            }
        }
        CaptureSource::Desktop => {
            spec = spec.arg(format!(
                "--new-display={}x{}/{}",
                state.vd_w, state.vd_h, state.vd_dpi
            ));
            if !state.desktop_app.trim().is_empty() {
                spec = spec.arg(format!("--start-app={}", state.desktop_app.trim()));
            }
            if !state.vd_bg.eq_ignore_ascii_case("#1a1a1a") && !state.vd_bg.trim().is_empty() {
                spec = spec.arg(format!("--background-color={}", state.vd_bg.trim()));
            }
        }
    }

    // --- Shared video / engine parameters -------------------------------
    spec = spec.arg(format!("-b{}M", state.bitrate));

    if state.codec != Codec::H264 {
        spec = spec.arg(format!("--video-codec={}", state.codec.value()));
    }
    if let Some(fps) = state.max_fps {
        spec = spec.arg(format!("--max-fps={fps}"));
    }
    if let Some(orientation) = state.orientation {
        spec = spec.arg(format!("--orientation={orientation}"));
    }
    if state.unlock_codec {
        spec = spec.arg("--video-codec-options=i-frame-interval=1");
    }

    // --- Session behaviour ----------------------------------------------
    if state.stay_awake {
        spec = spec.arg("-w");
    }
    if !state.keep_active {
        spec = spec.arg("--no-power-on");
    }
    if state.screen_off {
        spec = spec.arg("-S");
    }
    if state.always_on_top {
        spec = spec.arg("--always-on-top");
    }
    if state.fullscreen {
        spec = spec.arg("-f");
    }
    if state.borderless {
        spec = spec.arg("--window-borderless");
    }
    if state.no_control {
        spec = spec.arg("--no-control");
    }

    // --- Audio -----------------------------------------------------------
    match state.audio {
        AudioMode::System => {}
        AudioMode::Mic => {
            spec = spec.arg("--audio-source=mic");
        }
        AudioMode::Off => {
            spec = spec.arg("--no-audio");
        }
    }

    // --- Recording -------------------------------------------------------
    if state.record && !state.record_path.trim().is_empty() {
        spec = spec.arg(format!("--record={}", state.expanded_record_path()));
    }

    // --- SDL environment -------------------------------------------------
    if state.renderer != Renderer::OpenGles2 {
        spec = spec.env("SDL_RENDER_DRIVER", state.renderer.env_value());
    }
    if !state.vsync {
        spec = spec.env("SDL_RENDER_VSYNC", "0");
    }

    spec
}

/// One camera advertised by `scrcpy --list-cameras`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameraLens {
    pub id: String,
    pub label: String,
}

/// One launchable Android app reported by `scrcpy --list-apps`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceApp {
    pub name: String,
    pub package: String,
    pub system: bool,
}

impl CameraLens {
    pub fn fallback() -> Vec<Self> {
        vec![
            Self {
                id: "0".to_owned(),
                label: "Back Camera".to_owned(),
            },
            Self {
                id: "1".to_owned(),
                label: "Front Camera".to_owned(),
            },
        ]
    }
}

/// Parse scrcpy's `--list-apps` output, including labels wrapped onto a
/// separate line when they exceed scrcpy's display column.
pub fn parse_apps(output: &str) -> Vec<DeviceApp> {
    let mut apps = Vec::new();
    let mut pending: Option<(String, bool)> = None;

    for line in output.lines() {
        let line = line.trim();
        let line = line
            .strip_prefix("[server] ")
            .and_then(|line| line.split_once(": ").map(|(_, message)| message))
            .unwrap_or(line)
            .trim();

        let entry = if let Some(name) = line.strip_prefix("* ") {
            Some((name, true))
        } else {
            line.strip_prefix("- ").map(|name| (name, false))
        };

        if let Some((name, system)) = entry {
            if let Some((name, package)) = split_app_entry(name) {
                push_app(&mut apps, name, package, system);
                pending = None;
            } else if !name.trim().is_empty() {
                pending = Some((name.trim().to_owned(), system));
            } else {
                pending = None;
            }
            continue;
        }

        if let Some((name, system)) = pending.take() {
            if is_package_name(line) {
                push_app(&mut apps, &name, line, system);
            }
        }
    }

    apps
}

fn split_app_entry(entry: &str) -> Option<(&str, &str)> {
    let package_start = entry
        .char_indices()
        .rev()
        .find(|(_, ch)| ch.is_whitespace())
        .map(|(index, _)| index + 1)?;
    let (name, package) = entry.split_at(package_start);
    let package = package.trim();
    if name.trim().is_empty() || !is_package_name(package) {
        return None;
    }
    Some((name.trim(), package))
}

fn is_package_name(value: &str) -> bool {
    (value == "android" || value.contains('.'))
        && value.split('.').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        })
}

fn push_app(apps: &mut Vec<DeviceApp>, name: &str, package: &str, system: bool) {
    if apps.iter().any(|app| app.package == package) {
        return;
    }
    apps.push(DeviceApp {
        name: name.to_owned(),
        package: package.to_owned(),
        system,
    });
}

/// Parse scrcpy's `--list-cameras` output.
///
/// The server prints lines such as:
/// `    --camera-id=0    (back, 4000x3000, fps=30)`
pub fn parse_cameras(output: &str) -> Vec<CameraLens> {
    let mut cameras: Vec<CameraLens> = Vec::new();

    for line in output.lines() {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix("--camera-id=") else {
            continue;
        };
        let mut parts = rest.splitn(2, char::is_whitespace);
        let id = parts.next().unwrap_or("").trim();
        if id.is_empty() {
            continue;
        }
        let description = parts
            .next()
            .unwrap_or("")
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')');

        let mut fields = description.split(',').map(str::trim);
        let facing = fields.next().unwrap_or("");
        let size = fields.next().unwrap_or("");
        let mut label = camera_name(id, facing);
        if !size.is_empty() {
            label.push_str(" · ");
            label.push_str(size);
        }

        if !cameras.iter().any(|camera| camera.id == id) {
            cameras.push(CameraLens {
                id: id.to_owned(),
                label,
            });
        }
    }

    cameras
}

fn camera_name(id: &str, facing: &str) -> String {
    if facing.eq_ignore_ascii_case("back") {
        "Back Camera".to_owned()
    } else if facing.eq_ignore_ascii_case("front") {
        "Front Camera".to_owned()
    } else if facing.is_empty() {
        match id {
            "0" => "Back Camera".to_owned(),
            "1" => "Front Camera".to_owned(),
            _ => format!("Camera {id}"),
        }
    } else {
        format!("{} Camera", title_case(facing))
    }
}

fn title_case(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Extract the major version from `scrcpy --version` output.
pub fn parse_scrcpy_version(output: &str) -> Option<u32> {
    for line in output.lines() {
        let mut words = line.split_whitespace();
        if words.next() != Some("scrcpy") {
            continue;
        }
        let version = words.next()?;
        let major = version.split('.').next()?;
        if let Ok(major) = major.parse::<u32>() {
            return Some(major);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{AudioMode, CaptureSource, Codec, Renderer};

    fn base_state() -> AppState {
        AppState::default()
    }

    #[test]
    fn screen_mode_matches_prototype_cli() {
        let state = base_state();
        let spec = build_scrcpy_command(&state, Some("192.168.1.5:5555"));
        assert_eq!(
            spec.command_line(),
            "scrcpy -s 192.168.1.5:5555 -m1920 -b8M --max-fps=60 -w --no-power-on -S"
        );
    }

    #[test]
    fn gamepad_modes_are_added_only_when_enabled_and_control_is_allowed() {
        let mut state = base_state();
        let default = build_scrcpy_command(&state, None);
        assert!(!default.args.iter().any(|arg| arg.starts_with("--gamepad=")));

        state.gamepad = true;
        let uhid = build_scrcpy_command(&state, None);
        assert!(uhid.args.iter().any(|arg| arg == "--gamepad=uhid"));

        state.gamepad_mode = "aoa".to_owned();
        let aoa = build_scrcpy_command(&state, None);
        assert!(aoa.args.iter().any(|arg| arg == "--gamepad=aoa"));

        state.no_control = true;
        let disabled = build_scrcpy_command(&state, None);
        assert!(!disabled
            .args
            .iter()
            .any(|arg| arg.starts_with("--gamepad=")));
    }

    #[test]
    fn hid_toggles_and_otg() {
        let mut state = base_state();
        state.hid_keyboard = true;
        let spec = build_scrcpy_command(&state, Some("ABC"));
        assert!(spec.args.iter().any(|arg| arg == "--keyboard=uhid"));
        assert!(!spec.args.iter().any(|arg| arg == "--otg"));

        state.hid_mouse = true;
        let spec = build_scrcpy_command(&state, Some("ABC"));
        assert!(spec.args.iter().any(|arg| arg == "--otg"));
        assert!(!spec.args.iter().any(|arg| arg == "--keyboard=uhid"));
        assert!(!spec.args.iter().any(|arg| arg == "--mouse=uhid"));
    }

    #[test]
    fn hid_flags_survive_camera_and_desktop_modes() {
        let mut state = base_state();
        state.hid_keyboard = true;
        state.hid_mouse = true;

        // Camera mode cannot use --otg, so both UHID flags are emitted.
        state.source = CaptureSource::Camera;
        let spec = build_scrcpy_command(&state, Some("ABC"));
        assert!(spec.args.iter().any(|arg| arg == "--keyboard=uhid"));
        assert!(spec.args.iter().any(|arg| arg == "--mouse=uhid"));
        assert!(!spec.args.iter().any(|arg| arg == "--otg"));

        // Same for a virtual display session.
        state.source = CaptureSource::Desktop;
        let spec = build_scrcpy_command(&state, Some("ABC"));
        assert!(spec.args.iter().any(|arg| arg == "--keyboard=uhid"));
        assert!(spec.args.iter().any(|arg| arg == "--mouse=uhid"));
        assert!(!spec.args.iter().any(|arg| arg == "--otg"));
    }

    #[test]
    fn no_control_suppresses_hid_flags() {
        let mut state = base_state();
        state.no_control = true;
        state.hid_keyboard = true;
        state.hid_mouse = true;

        let spec = build_scrcpy_command(&state, Some("ABC"));
        assert!(spec.args.iter().any(|arg| arg == "--no-control"));
        assert!(!spec.args.iter().any(|arg| arg == "--otg"));
        assert!(!spec.args.iter().any(|arg| arg == "--keyboard=uhid"));
        assert!(!spec.args.iter().any(|arg| arg == "--mouse=uhid"));
    }

    #[test]
    fn desktop_mode_builds_virtual_display() {
        let mut state = base_state();
        state.source = CaptureSource::Desktop;
        state.vd_w = 2560;
        state.vd_h = 1440;
        state.vd_dpi = 240;
        state.vd_bg = "#202020".to_owned();
        let spec = build_scrcpy_command(&state, None);
        assert!(spec
            .args
            .iter()
            .any(|arg| arg == "--new-display=2560x1440/240"));
        assert!(spec
            .args
            .iter()
            .any(|arg| arg == "--background-color=#202020"));
        assert!(!spec.args.iter().any(|arg| arg.starts_with("-m")));
    }

    #[test]
    fn desktop_mode_starts_selected_app_only_when_set() {
        let mut state = base_state();
        state.source = CaptureSource::Desktop;
        let spec = build_scrcpy_command(&state, None);
        assert!(!spec.args.iter().any(|arg| arg.starts_with("--start-app=")));

        state.desktop_app = "com.example.notes".to_owned();
        let spec = build_scrcpy_command(&state, None);
        assert!(spec
            .args
            .iter()
            .any(|arg| arg == "--start-app=com.example.notes"));

        state.source = CaptureSource::Screen;
        let spec = build_scrcpy_command(&state, None);
        assert!(!spec.args.iter().any(|arg| arg.starts_with("--start-app=")));
    }

    #[test]
    fn camera_mode_builds_camera_flags() {
        let mut state = base_state();
        state.source = CaptureSource::Camera;
        state.camera_id = "2".to_owned();
        state.camera_aspect = "16:9".to_owned();
        state.camera_torch = true;
        state.camera_zoom = 2.5;
        let spec = build_scrcpy_command(&state, Some("XYZ"));
        assert!(spec.args.iter().any(|arg| arg == "--video-source=camera"));
        assert!(spec.args.iter().any(|arg| arg == "--camera-id=2"));
        assert!(spec.args.iter().any(|arg| arg == "--camera-ar=16:9"));
        assert!(spec.args.iter().any(|arg| arg == "--camera-torch"));
        assert!(spec.args.iter().any(|arg| arg == "--camera-zoom=2.5"));
    }

    #[test]
    fn video_options_and_environment() {
        let mut state = base_state();
        state.codec = Codec::Av1;
        state.max_fps = Some(120);
        state.orientation = Some(90);
        state.renderer = Renderer::Vulkan;
        state.vsync = false;
        state.unlock_codec = true;
        state.bitrate = 20;
        state.audio = AudioMode::Mic;
        let spec = build_scrcpy_command(&state, Some("S"));
        let cli = spec.command_line();
        assert!(cli.starts_with("SDL_RENDER_DRIVER=vulkan SDL_RENDER_VSYNC=0 scrcpy"));
        assert!(cli.contains("--video-codec=av1"));
        assert!(cli.contains("--max-fps=120"));
        assert!(cli.contains("--orientation=90"));
        assert!(cli.contains("--video-codec-options=i-frame-interval=1"));
        assert!(cli.contains("-b20M"));
        assert!(cli.contains("--audio-source=mic"));
    }

    #[test]
    fn record_path_is_expanded_and_quoted() {
        let mut state = base_state();
        state.record = true;
        state.record_path = "~/My Videos/castdroid.mp4".to_owned();
        let spec = build_scrcpy_command(&state, None);
        let record = spec
            .args
            .iter()
            .find(|arg| arg.starts_with("--record="))
            .expect("record arg");
        let home = std::env::var("HOME").unwrap();
        assert_eq!(record, &format!("--record={home}/My Videos/castdroid.mp4"));
        assert!(spec.command_line().contains("'--record="));
    }

    #[test]
    fn parses_camera_list() {
        let output = "\
[server] INFO: List of cameras:
    --camera-id=0    (back, 4000x3000, fps=30, zoom-range=1.0-10.0)
    --camera-id=1    (front, 3264x2448, fps=30)
    --camera-id=0    (duplicate)
";
        let cameras = parse_cameras(output);
        assert_eq!(cameras.len(), 2);
        assert_eq!(cameras[0].id, "0");
        assert!(cameras[0].label.starts_with("Back Camera"));
        assert!(cameras[0].label.contains("4000x3000"));
        assert_eq!(cameras[1].id, "1");
        assert!(cameras[1].label.starts_with("Front Camera"));
        assert!(!cameras[0].label.contains("ID 0"));
    }

    #[test]
    fn fallback_camera_names_use_front_and_back_labels() {
        let cameras = CameraLens::fallback();
        assert_eq!(cameras[0].label, "Back Camera");
        assert_eq!(cameras[1].label, "Front Camera");
    }

    #[test]
    fn parses_app_list_with_wrapped_names_and_server_prefixes() {
        let output = "\
[server] INFO: List of apps:
 * Android System                android
 - Google Play Store             com.android.vending
 - An application name that is longer than scrcpy's app label column
                                  com.example.longlabel
 - Duplicate                     com.android.vending
";
        let apps = parse_apps(output);
        assert_eq!(apps.len(), 3);
        assert_eq!(apps[0].name, "Android System");
        assert_eq!(apps[0].package, "android");
        assert!(apps[0].system);
        assert_eq!(apps[1].name, "Google Play Store");
        assert_eq!(apps[1].package, "com.android.vending");
        assert!(!apps[1].system);
        assert_eq!(apps[2].package, "com.example.longlabel");
        assert_eq!(
            apps[2].name,
            "An application name that is longer than scrcpy's app label column"
        );
    }

    #[test]
    fn parses_scrcpy_version() {
        assert_eq!(
            parse_scrcpy_version("scrcpy 5.0.1 <https://github.com/Genymobile/scrcpy>\n"),
            Some(5)
        );
        assert_eq!(parse_scrcpy_version("scrcpy 2.7\n"), Some(2));
        assert_eq!(parse_scrcpy_version("nothing"), None);
    }

    #[test]
    fn quotes_only_when_needed() {
        assert_eq!(shell_quote("--max-fps=60"), "--max-fps=60");
        assert_eq!(shell_quote("/home/u/Videos/a.mp4"), "/home/u/Videos/a.mp4");
        assert_eq!(shell_quote("My Video.mp4"), "'My Video.mp4'");
        assert_eq!(shell_quote(""), "''");
    }
}
