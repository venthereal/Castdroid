//! ADB device discovery and asynchronous adb/scrcpy helper commands.

use std::process::Command;
use std::thread;

use async_channel::Sender;

use crate::backend::{self, BackendEvent, LogLevel};
use crate::scrcpy::{parse_apps, parse_cameras, CommandSpec};

fn adb_program() -> String {
    std::env::var("CASTDROID_ADB_PATH")
        .ok()
        .filter(|path| !path.trim().is_empty())
        .or_else(crate::scrcpy_install::adb_program)
        .unwrap_or_else(|| "adb".to_owned())
}

/// A device reported by `adb devices -l`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub serial: String,
    pub model: String,
    pub state: String,
    pub wireless: bool,
    pub battery: Option<u32>,
    pub battery_temperature_tenths_c: Option<i32>,
    pub android: Option<String>,
    pub resolution: Option<String>,
    pub ram_total_kb: Option<u64>,
    pub ram_available_kb: Option<u64>,
    pub storage_total_kb: Option<u64>,
    pub storage_available_kb: Option<u64>,
    pub chipset: Option<String>,
}

impl Device {
    pub fn display_name(&self) -> String {
        if self.model.trim().is_empty() {
            self.serial.clone()
        } else {
            self.model.clone()
        }
    }

    pub fn usable(&self) -> bool {
        self.state == "device"
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WifiMode {
    Connect,
    Pair,
}

/// Parse the output of `adb devices -l`.
pub fn parse_devices(output: &str) -> Vec<Device> {
    let mut devices = Vec::new();

    for line in output.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with("List of devices")
            || line.starts_with('*')
            || line.starts_with("adb server")
        {
            continue;
        }

        let mut fields = line.split_whitespace();
        let Some(serial) = fields.next() else {
            continue;
        };
        let Some(state) = fields.next() else {
            continue;
        };

        // `adb devices -l` can print `no permissions (...)` as the state.
        let state = if state == "no" {
            "no permissions".to_owned()
        } else {
            state.to_owned()
        };

        let mut model = String::new();
        let mut has_usb = false;
        for field in fields {
            if let Some(value) = field.strip_prefix("model:") {
                model = value.replace('_', " ");
            } else if field.starts_with("usb:") {
                has_usb = true;
            }
        }

        let wireless = serial.contains(':') || !has_usb;
        if model.is_empty() {
            model = serial.to_owned();
        }

        if devices
            .iter()
            .any(|device: &Device| device.serial == serial)
        {
            continue;
        }

        devices.push(Device {
            serial: serial.to_owned(),
            model,
            state,
            wireless,
            battery: None,
            battery_temperature_tenths_c: None,
            android: None,
            resolution: None,
            ram_total_kb: None,
            ram_available_kb: None,
            storage_total_kb: None,
            storage_available_kb: None,
            chipset: None,
        });
    }

    devices
}

/// Parse the battery level from `adb shell dumpsys battery`.
pub fn parse_battery(output: &str) -> Option<u32> {
    for line in output.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("level:") {
            if let Ok(level) = value.trim().parse::<u32>() {
                return Some(level.min(100));
            }
        }
    }
    None
}

/// Snapshot of one device's properties read with a single `adb shell` call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceStatus {
    pub model: Option<String>,
    pub android: Option<String>,
    pub resolution: Option<String>,
    pub battery: Option<u32>,
    pub battery_temperature_tenths_c: Option<i32>,
    pub ram_total_kb: Option<u64>,
    pub ram_available_kb: Option<u64>,
    pub storage_total_kb: Option<u64>,
    pub storage_available_kb: Option<u64>,
    pub chipset: Option<String>,
}

/// Parse the marker-based output produced by [`fetch_device_info`]:
///
/// ```text
/// MODEL=moto g45 5G
/// ANDROID=15
/// SIZE=Physical size: 720x1600
/// MemTotal:        8072000 kB
/// MemAvailable:    2468000 kB
/// /dev/block/dm-1  120000000 64000000 56000000 54% /data
/// ... dumpsys battery ...
/// ```
pub fn parse_device_status(output: &str) -> DeviceStatus {
    let mut status = DeviceStatus {
        battery: parse_battery(output),
        battery_temperature_tenths_c: parse_battery_temperature(output),
        ..DeviceStatus::default()
    };
    let mut ram_free_kb = None;
    let mut soc_vendor = None;
    let mut soc_model = None;
    let mut soc_board = None;
    let mut hardware = None;

    for line in output.lines().map(str::trim) {
        if let Some(value) = line.strip_prefix("MODEL=") {
            let value = value.trim();
            if !value.is_empty() {
                status.model = Some(value.to_owned());
            }
        } else if let Some(value) = line.strip_prefix("ANDROID=") {
            let value = value.trim();
            if !value.is_empty() {
                status.android = Some(value.to_owned());
            }
        } else if let Some(value) = line.strip_prefix("SIZE=") {
            let value = value
                .trim()
                .trim_start_matches("Physical size:")
                .trim_start_matches("Override size:")
                .trim();
            if !value.is_empty() && value.contains('x') {
                status.resolution = Some(value.to_owned());
            }
        } else if let Some(value) = line.strip_prefix("SOC_MANUFACTURER=") {
            soc_vendor = nonempty(value);
        } else if let Some(value) = line.strip_prefix("SOC_MODEL=") {
            soc_model = nonempty(value);
        } else if let Some(value) = line.strip_prefix("SOC_BOARD=") {
            soc_board = nonempty(value);
        } else if let Some(value) = line.strip_prefix("SOC_HARDWARE=") {
            hardware = nonempty(value);
        } else if let Some(value) = line.strip_prefix("MemTotal:") {
            status.ram_total_kb = parse_first_number(value);
        } else if let Some(value) = line.strip_prefix("MemAvailable:") {
            status.ram_available_kb = parse_first_number(value);
        } else if let Some(value) = line.strip_prefix("MemFree:") {
            ram_free_kb = parse_first_number(value);
        } else if let Some((total, available)) = parse_data_storage_line(line) {
            status.storage_total_kb = Some(total);
            status.storage_available_kb = Some(available);
        }
    }

    if status.ram_available_kb.is_none() {
        status.ram_available_kb = ram_free_kb;
    }

    status.chipset = match (soc_vendor, soc_model, soc_board, hardware) {
        (Some(vendor), Some(model), _, _) => Some(format!("{vendor} {model}")),
        (_, Some(model), _, _) => Some(model),
        (Some(vendor), None, Some(board), _) => Some(format!("{vendor} {board}")),
        (_, None, Some(board), _) => Some(board),
        (Some(vendor), None, None, Some(hardware)) => Some(format!("{vendor} {hardware}")),
        (_, None, None, Some(hardware)) => Some(hardware),
        _ => None,
    };

    // Fallback for the legacy `getprop`-only output (no structured markers).
    let has_model_marker = output
        .lines()
        .any(|line| line.trim_start().starts_with("MODEL="));
    if status.model.is_none() && !has_model_marker {
        status.model = output
            .lines()
            .map(str::trim)
            .find(|line| {
                !line.is_empty()
                    && !line.contains(':')
                    && !line.contains('=')
                    && !line.starts_with("Current Battery")
                    && line.len() <= 64
            })
            .map(str::to_owned);
    }

    status
}

fn nonempty(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn parse_first_number(value: &str) -> Option<u64> {
    value.split_whitespace().next()?.parse().ok()
}

fn parse_data_storage_line(line: &str) -> Option<(u64, u64)> {
    let fields: Vec<_> = line.split_whitespace().collect();
    if fields.len() < 6 || !fields.last()?.starts_with('/') || !fields.get(4)?.ends_with('%') {
        return None;
    }
    let total = fields[1].parse().ok()?;
    let available = fields[3].parse().ok()?;
    (total > 0 && available <= total).then_some((total, available))
}

fn parse_battery_temperature(output: &str) -> Option<i32> {
    output.lines().find_map(|line| {
        line.trim()
            .strip_prefix("temperature:")
            .and_then(|value| value.trim().parse().ok())
    })
}

/// Pick a symbolic battery icon matching the level.
pub fn battery_icon(level: Option<u32>) -> &'static str {
    match level {
        None => "battery-symbolic",
        Some(level) => match level {
            0..=10 => "battery-level-10-symbolic",
            11..=20 => "battery-level-20-symbolic",
            21..=30 => "battery-level-30-symbolic",
            31..=40 => "battery-level-40-symbolic",
            41..=50 => "battery-level-50-symbolic",
            51..=60 => "battery-level-60-symbolic",
            61..=70 => "battery-level-70-symbolic",
            71..=80 => "battery-level-80-symbolic",
            81..=90 => "battery-level-90-symbolic",
            _ => "battery-level-100-symbolic",
        },
    }
}

fn adb_shell_spec(serial: &str, args: &[&str]) -> CommandSpec {
    let mut spec = CommandSpec::new(adb_program())
        .arg("-s")
        .arg(serial)
        .arg("shell");
    for arg in args {
        spec = spec.arg(*arg);
    }
    spec
}

/// Scan devices on a worker thread and report the parsed list.
pub fn scan_devices(tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let spec = CommandSpec::new(adb_program()).arg("devices").arg("-l");
        match backend::run_collect(&spec) {
            Ok(output) => {
                let devices = parse_devices(&output);
                let _ = tx.send_blocking(BackendEvent::Devices(devices));
            }
            Err(err) => {
                backend::send_log(&tx, LogLevel::Error, err);
                let _ = tx.send_blocking(BackendEvent::Devices(Vec::new()));
            }
        }
    });
}

/// Read device identity, resource usage and battery information in a single
/// non-blocking `adb shell` call.
pub fn fetch_device_info(serial: String, tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let script = "printf 'MODEL=%s\\n' \"$(getprop ro.product.model)\"; \
                      printf 'ANDROID=%s\\n' \"$(getprop ro.build.version.release)\"; \
                      printf 'SIZE=%s\\n' \"$(wm size | tail -n 1)\"; \
                      printf 'SOC_MANUFACTURER=%s\\n' \"$(getprop ro.soc.manufacturer)\"; \
                      printf 'SOC_MODEL=%s\\n' \"$(getprop ro.soc.model)\"; \
                      printf 'SOC_BOARD=%s\\n' \"$(getprop ro.board.platform)\"; \
                      printf 'SOC_HARDWARE=%s\\n' \"$(getprop ro.hardware)\"; \
                      cat /proc/meminfo; \
                      df -k /data; \
                      dumpsys battery";
        let spec = adb_shell_spec(&serial, &[script]);
        let status = match backend::run_collect(&spec) {
            Ok(output) => parse_device_status(&output),
            Err(err) => {
                backend::send_log(&tx, LogLevel::Error, err);
                DeviceStatus::default()
            }
        };
        let _ = tx.send_blocking(BackendEvent::DeviceInfo {
            serial,
            model: status.model,
            android: status.android,
            resolution: status.resolution,
            battery: status.battery,
            battery_temperature_tenths_c: status.battery_temperature_tenths_c,
            ram_total_kb: status.ram_total_kb,
            ram_available_kb: status.ram_available_kb,
            storage_total_kb: status.storage_total_kb,
            storage_available_kb: status.storage_available_kb,
            chipset: status.chipset,
        });
    });
}

/// Detect adb/scrcpy and their versions.
pub fn probe_tools_with_paths(adb_path: String, scrcpy_path: String, tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let adb_program = if adb_path.trim().is_empty() {
            "adb".to_owned()
        } else {
            adb_path
        };
        let adb_version = Command::new(&adb_program)
            .arg("version")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .and_then(|output| {
                String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .next()
                    .map(str::to_owned)
            });

        let scrcpy_program = crate::scrcpy_install::program_for(&scrcpy_path);
        let scrcpy_output = Command::new(&scrcpy_program)
            .arg("--version")
            .output()
            .ok()
            .filter(|output| output.status.success());
        let scrcpy_version = scrcpy_output.as_ref().and_then(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .next()
                .map(str::to_owned)
        });
        let _ = tx.send_blocking(BackendEvent::Tools {
            adb_version,
            scrcpy_version,
        });
    });
}

/// `adb connect <ip>:<port>`.
pub fn connect(ip: String, port: String, tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let address = format!("{ip}:{port}");
        let spec = CommandSpec::new(adb_program()).arg("connect").arg(&address);
        match backend::run_logged(&spec, "adb", &tx) {
            Ok(output) => {
                let lower = output.to_ascii_lowercase();
                let success = lower.contains("connected to")
                    || lower.contains("already connected")
                    || (lower.contains("connected") && !lower.contains("failed"));
                let _ = tx.send_blocking(BackendEvent::WifiDone {
                    mode: WifiMode::Connect,
                    success,
                    output,
                });
            }
            Err(err) => {
                backend::send_log(&tx, LogLevel::Error, err.clone());
                let _ = tx.send_blocking(BackendEvent::WifiDone {
                    mode: WifiMode::Connect,
                    success: false,
                    output: err,
                });
            }
        }
    });
}

/// `adb pair <ip>:<port> <code>`.
pub fn pair(ip: String, port: String, code: String, tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let address = format!("{ip}:{port}");
        let spec = CommandSpec::new(adb_program())
            .arg("pair")
            .arg(&address)
            .arg(&code);
        match backend::run_logged(&spec, "adb", &tx) {
            Ok(output) => {
                let lower = output.to_ascii_lowercase();
                let success = lower.contains("successfully paired")
                    || lower.contains("paired")
                    || lower.contains("success");
                let _ = tx.send_blocking(BackendEvent::WifiDone {
                    mode: WifiMode::Pair,
                    success,
                    output,
                });
            }
            Err(err) => {
                backend::send_log(&tx, LogLevel::Error, err.clone());
                let _ = tx.send_blocking(BackendEvent::WifiDone {
                    mode: WifiMode::Pair,
                    success: false,
                    output: err,
                });
            }
        }
    });
}

/// `adb kill-server`, followed by a fresh scan.
pub fn kill_server(tx: Sender<BackendEvent>) {
    let scan_tx = tx.clone();
    thread::spawn(move || {
        let spec = CommandSpec::new(adb_program()).arg("kill-server");
        match backend::run_logged(&spec, "adb", &tx) {
            Ok(_) => backend::send_log(&tx, LogLevel::Warn, "[adb] server stopped"),
            Err(err) => backend::send_log(&tx, LogLevel::Error, err),
        }
        scan_devices(scan_tx);
    });
}

/// Install an APK (`adb install -r`) or push any other file to
/// `/sdcard/Download/`, streaming progress to the log drawer.
pub fn push_or_install(serial: String, path: String, tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let is_apk = path.to_ascii_lowercase().ends_with(".apk");
        let name = std::path::Path::new(&path)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.clone());

        let spec = if is_apk {
            CommandSpec::new(adb_program())
                .arg("-s")
                .arg(&serial)
                .arg("install")
                .arg("-r")
                .arg(&path)
        } else {
            CommandSpec::new(adb_program())
                .arg("-s")
                .arg(&serial)
                .arg("push")
                .arg(&path)
                .arg("/sdcard/Download/")
        };

        match backend::spawn_streaming(&spec, "adb", &tx) {
            Ok(mut child) => {
                let success = child.wait().map(|status| status.success()).unwrap_or(false);
                if success {
                    let action = if is_apk { "installed" } else { "pushed" };
                    backend::send_log(&tx, LogLevel::Success, format!("[adb] {action} {name}"));
                } else {
                    backend::send_log(
                        &tx,
                        LogLevel::Error,
                        format!("[adb] failed to transfer {name}"),
                    );
                }
                let _ = tx.send_blocking(BackendEvent::FileDone {
                    success,
                    apk: is_apk,
                    name,
                });
            }
            Err(err) => {
                backend::send_log(&tx, LogLevel::Error, err);
                let _ = tx.send_blocking(BackendEvent::FileDone {
                    success: false,
                    apk: is_apk,
                    name,
                });
            }
        }
    });
}

fn finish_key_event(tx: &Sender<BackendEvent>, label: String, result: Result<String, String>) {
    match result {
        Ok(output) => {
            let lower = output.to_ascii_lowercase();
            let success = !lower.contains("error") && !lower.contains("exception");
            let _ = tx.send_blocking(BackendEvent::KeyEventDone {
                label,
                success,
                output,
            });
        }
        Err(err) => {
            backend::send_log(tx, LogLevel::Error, err.clone());
            let _ = tx.send_blocking(BackendEvent::KeyEventDone {
                label,
                success: false,
                output: err,
            });
        }
    }
}

/// Send `adb shell input keyevent <code>`.
pub fn key_event(serial: String, code: u32, label: String, tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let code = code.to_string();
        let spec = adb_shell_spec(&serial, &["input", "keyevent", &code]);
        let result = backend::run_logged(&spec, "adb", &tx);
        finish_key_event(&tx, label, result);
    });
}

/// Cycle device rotation with `wm user-rotation lock` (fallback to settings).
pub fn rotate(serial: String, rotation: u32, tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let rotation = rotation.to_string();
        let spec = adb_shell_spec(&serial, &["wm", "user-rotation", "lock", &rotation]);
        let result = backend::run_logged(&spec, "adb", &tx);
        let needs_fallback = match &result {
            Ok(output) => {
                let lower = output.to_ascii_lowercase();
                lower.contains("unknown") || lower.contains("error") || lower.contains("usage")
            }
            Err(_) => true,
        };
        let result = if needs_fallback {
            let _ = backend::run_logged(
                &adb_shell_spec(
                    &serial,
                    &["settings", "put", "system", "accelerometer_rotation", "0"],
                ),
                "adb",
                &tx,
            );
            backend::run_logged(
                &adb_shell_spec(
                    &serial,
                    &["settings", "put", "system", "user_rotation", &rotation],
                ),
                "adb",
                &tx,
            )
        } else {
            result
        };
        finish_key_event(&tx, "Rotate".to_owned(), result);
    });
}

/// Put the device to sleep (`KEYCODE_SLEEP`, 223).
pub fn screen_off(serial: String, tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let spec = adb_shell_spec(&serial, &["input", "keyevent", "223"]);
        let result = backend::run_logged(&spec, "adb", &tx);
        finish_key_event(&tx, "Screen Off".to_owned(), result);
    });
}

/// Ask scrcpy for the device camera list and parse it.
pub fn list_cameras(serial: String, tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let spec = CommandSpec::new(crate::scrcpy_install::program())
            .arg("-s")
            .arg(&serial)
            .arg("--list-cameras");
        match backend::run_collect(&spec) {
            Ok(output) => {
                let cameras = parse_cameras(&output);
                if cameras.is_empty() {
                    backend::send_log(
                        &tx,
                        LogLevel::Warn,
                        "[scrcpy] no cameras reported (keeping the default list)",
                    );
                } else {
                    backend::send_log(
                        &tx,
                        LogLevel::Info,
                        format!("[scrcpy] {} camera(s) detected", cameras.len()),
                    );
                }
                let _ = tx.send_blocking(BackendEvent::Cameras(cameras));
            }
            Err(err) => {
                backend::send_log(&tx, LogLevel::Error, err);
                // Re-enable the refresh button and keep the fallback lens list.
                let _ = tx.send_blocking(BackendEvent::Cameras(Vec::new()));
            }
        }
    });
}

/// Ask scrcpy for launchable applications on a worker thread.
pub fn list_apps(serial: String, request_id: u64, tx: Sender<BackendEvent>) {
    thread::spawn(move || {
        let spec = CommandSpec::new(crate::scrcpy_install::program())
            .arg("-s")
            .arg(&serial)
            .arg("--list-apps");
        backend::send_log(&tx, LogLevel::Command, format!("$ {}", spec.command_line()));

        let result = Command::new(&spec.program)
            .args(&spec.args)
            .output()
            .map_err(|err| backend::spawn_error(&spec.program, err))
            .and_then(|output| {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                let mut text = stdout.into_owned();
                if !stderr.trim().is_empty() {
                    if !text.is_empty() && !text.ends_with('\n') {
                        text.push('\n');
                    }
                    text.push_str(&stderr);
                }

                if output.status.success() {
                    Ok(text)
                } else {
                    let details = text.trim();
                    if details.is_empty() {
                        Err(format!("scrcpy app listing exited with {}", output.status))
                    } else {
                        Err(format!("scrcpy app listing failed: {details}"))
                    }
                }
            })
            .map(|output| parse_apps(&output));

        let _ = tx.send_blocking(BackendEvent::Apps {
            serial,
            request_id,
            result,
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_adb_devices_long_output() {
        let output = "\
List of devices attached
192.168.1.5:5555       device product:husky model:Pixel_8_Pro device:husky transport_id:1
R5CR90X8K2M            device usb:1-1 product:e3q model:SM_S928B device:e3q transport_id:2
2A191FDH20             unauthorized usb:1-2 transport_id:3

";
        let devices = parse_devices(output);
        assert_eq!(devices.len(), 3);
        assert_eq!(devices[0].serial, "192.168.1.5:5555");
        assert_eq!(devices[0].model, "Pixel 8 Pro");
        assert!(devices[0].wireless);
        assert!(devices[0].usable());
        assert_eq!(devices[1].model, "SM S928B");
        assert!(!devices[1].wireless);
        assert_eq!(devices[2].state, "unauthorized");
        assert!(!devices[2].usable());
    }

    #[test]
    fn ignores_daemon_noise() {
        let output = "\
* daemon not running; starting now at tcp:5037
* daemon started successfully
List of devices attached
";
        assert!(parse_devices(output).is_empty());
    }

    #[test]
    fn parses_battery_level() {
        let output = "\
Current Battery Service state:
  AC powered: false
  USB powered: true
  level: 84
  scale: 100
";
        assert_eq!(parse_battery(output), Some(84));
        assert_eq!(parse_battery("level: 250\n"), Some(100));
        assert_eq!(parse_battery("nothing"), None);
    }

    #[test]
    fn selects_battery_icon_buckets() {
        assert_eq!(battery_icon(None), "battery-symbolic");
        assert_eq!(battery_icon(Some(5)), "battery-level-10-symbolic");
        assert_eq!(battery_icon(Some(84)), "battery-level-90-symbolic");
        assert_eq!(battery_icon(Some(100)), "battery-level-100-symbolic");
    }

    #[test]
    fn parses_marker_device_status() {
        let output = "\
MODEL=moto g45 5G
ANDROID=15
SIZE=Physical size: 720x1600
Current Battery Service state:
  AC powered: true
  level: 30
  scale: 100
";
        let status = parse_device_status(output);
        assert_eq!(status.model.as_deref(), Some("moto g45 5G"));
        assert_eq!(status.android.as_deref(), Some("15"));
        assert_eq!(status.resolution.as_deref(), Some("720x1600"));
        assert_eq!(status.battery, Some(30));
    }

    #[test]
    fn parses_memory_storage_battery_temperature_and_chipset() {
        let output = "\
SOC_MANUFACTURER=Qualcomm
SOC_MODEL=SM8550
MemTotal:        8072000 kB
MemAvailable:    2468000 kB
Filesystem       1K-blocks     Used Available Use% Mounted on
/dev/block/dm-1  120000000 64000000  56000000  54% /data
Current Battery Service state:
  level: 84
  temperature: 325
";
        let status = parse_device_status(output);
        assert_eq!(status.ram_total_kb, Some(8_072_000));
        assert_eq!(status.ram_available_kb, Some(2_468_000));
        assert_eq!(status.storage_total_kb, Some(120_000_000));
        assert_eq!(status.storage_available_kb, Some(56_000_000));
        assert_eq!(status.battery_temperature_tenths_c, Some(325));
        assert_eq!(status.chipset.as_deref(), Some("Qualcomm SM8550"));
    }

    #[test]
    fn parses_storage_when_df_reports_the_backing_mountpoint() {
        let status = parse_device_status(
            "Filesystem 1K-blocks Used Available Use% Mounted on\n\
             /dev/block/dm-1 120000000 64000000 56000000 54% /mnt/userdata\n",
        );
        assert_eq!(status.storage_total_kb, Some(120_000_000));
        assert_eq!(status.storage_available_kb, Some(56_000_000));
    }

    #[test]
    fn falls_back_to_memfree_and_soc_board_when_optional_fields_are_missing() {
        let status =
            parse_device_status("MemTotal: 4096000 kB\nMemFree: 512000 kB\nSOC_BOARD=lahaina\n");
        assert_eq!(status.ram_available_kb, Some(512_000));
        assert_eq!(status.chipset.as_deref(), Some("lahaina"));
        assert_eq!(status.storage_total_kb, None);
        assert_eq!(status.battery_temperature_tenths_c, None);
    }

    #[test]
    fn parses_override_size_line() {
        let status = parse_device_status("SIZE=Override size: 1080x2400\n  level: 55\n");
        assert_eq!(status.resolution.as_deref(), Some("1080x2400"));
        assert_eq!(status.battery, Some(55));
        assert_eq!(status.model, None);
    }

    #[test]
    fn falls_back_to_plain_getprop_output() {
        let status =
            parse_device_status("Pixel 8 Pro\nCurrent Battery Service state:\n  level: 84\n");
        assert_eq!(status.model.as_deref(), Some("Pixel 8 Pro"));
        assert_eq!(status.battery, Some(84));
        assert_eq!(status.android, None);
    }

    #[test]
    fn does_not_treat_df_header_as_model_when_model_property_is_empty() {
        let status = parse_device_status(
            "MODEL=\nANDROID=15\nFilesystem 1K-blocks Used Available Use% Mounted on\n",
        );
        assert_eq!(status.model, None);
    }
}
