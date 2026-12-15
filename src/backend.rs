//! Non-blocking process execution and the event channel consumed by the GTK
//! main context.
//!
//! `adb` and `scrcpy` are spawned on worker threads; their stdout/stderr are
//! streamed into `BackendEvent`s through an `async-channel`. The UI receives
//! those events from a `glib::spawn_future_local` future, so no GTK call ever
//! blocks on a child process.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::thread;

use async_channel::Sender;

use crate::adb::Device;
use crate::scrcpy::{CameraLens, CommandSpec, DeviceApp};

/// Severity used to colour a log line in the terminal drawer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Command,
    Success,
    Warn,
    Error,
    Stat,
}

/// Messages produced by worker threads and applied on the GTK main thread.
#[derive(Clone, Debug)]
pub enum BackendEvent {
    Log {
        level: LogLevel,
        text: String,
    },
    Devices(Vec<Device>),
    /// Device identity, resource usage and battery information, fetched with
    /// a single `adb shell` call.
    DeviceInfo {
        serial: String,
        model: Option<String>,
        android: Option<String>,
        resolution: Option<String>,
        battery: Option<u32>,
        battery_temperature_tenths_c: Option<i32>,
        ram_total_kb: Option<u64>,
        ram_available_kb: Option<u64>,
        storage_total_kb: Option<u64>,
        storage_available_kb: Option<u64>,
        chipset: Option<String>,
    },
    Cameras(Vec<CameraLens>),
    Apps {
        serial: String,
        request_id: u64,
        result: Result<Vec<DeviceApp>, String>,
    },
    Tools {
        adb_version: Option<String>,
        scrcpy_version: Option<String>,
    },
    ScrcpyInstallComplete(Result<String, String>),
    ScrcpyUninstallComplete(Result<(), String>),
    AdbInstallComplete(Result<String, String>),
    AdbUninstallComplete(Result<(), String>),
    ToolProgress {
        tool: String,
        fraction: f64,
    },
    WifiDone {
        mode: crate::adb::WifiMode,
        success: bool,
        output: String,
    },
    FileDone {
        success: bool,
        apk: bool,
        name: String,
    },
    KeyEventDone {
        label: String,
        success: bool,
        output: String,
    },
    SessionExited {
        code: Option<i32>,
        signal: Option<i32>,
    },
}

pub fn send_log(tx: &Sender<BackendEvent>, level: LogLevel, text: impl Into<String>) {
    let _ = tx.send_blocking(BackendEvent::Log {
        level,
        text: text.into(),
    });
}

/// Classify a line of child-process output for colouring.
fn classify_line(line: &str) -> LogLevel {
    let lower = line.to_ascii_lowercase();
    if lower.contains("error") || lower.contains("failed") || lower.contains("exception") {
        LogLevel::Error
    } else if lower.contains("warn") {
        LogLevel::Warn
    } else if lower.contains("success") || lower.contains("installed") {
        LogLevel::Success
    } else {
        LogLevel::Info
    }
}

/// Spawn a process and stream both stdout and stderr into the event channel.
///
/// The returned child still owns the process lifetime; callers can `wait()` on
/// it from a worker thread. stdout/stderr have already been taken.
pub fn spawn_streaming(
    spec: &CommandSpec,
    tag: &str,
    tx: &Sender<BackendEvent>,
) -> Result<Child, String> {
    send_log(tx, LogLevel::Command, format!("$ {}", spec.command_line()));

    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in &spec.env {
        command.env(key, value);
    }

    let mut child = command
        .spawn()
        .map_err(|err| spawn_error(&spec.program, err))?;

    if let Some(stdout) = child.stdout.take() {
        let tx = tx.clone();
        let tag = tag.to_owned();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let level = classify_line(&line);
                send_log(&tx, level, format!("[{tag}] {line}"));
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        let tx = tx.clone();
        let tag = tag.to_owned();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let level = classify_line(&line);
                send_log(&tx, level, format!("[{tag}] {line}"));
            }
        });
    }

    Ok(child)
}

/// Run a short-lived command and collect its combined stdout/stderr.
pub fn run_collect(spec: &CommandSpec) -> Result<String, String> {
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in &spec.env {
        command.env(key, value);
    }

    let output = command
        .output()
        .map_err(|err| spawn_error(&spec.program, err))?;

    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.trim().is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&stderr);
    }
    Ok(text)
}

/// Run a command and log every line (used for one-shot adb actions).
pub fn run_logged(
    spec: &CommandSpec,
    tag: &str,
    tx: &Sender<BackendEvent>,
) -> Result<String, String> {
    send_log(tx, LogLevel::Command, format!("$ {}", spec.command_line()));
    let text = run_collect(spec)?;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        send_log(tx, classify_line(line), format!("[{tag}] {line}"));
    }
    Ok(text)
}

/// Friendly message when a required executable is missing.
pub fn spawn_error(program: &str, err: std::io::Error) -> String {
    if err.kind() == std::io::ErrorKind::NotFound {
        let install = match program {
            "scrcpy" => "use Castdroid's Install Latest action",
            "adb" => "sudo apt install adb",
            _ => "check that the executable is installed and available",
        };
        format!("`{program}` was not found in PATH. Install it with: {install}")
    } else {
        format!("could not start `{program}`: {err}")
    }
}
