# Castdroid

A compact, icon-centric GTK4 + Libadwaita desktop controller for
[scrcpy](https://github.com/Genymobile/scrcpy) and `adb`, built for
Debian 13 (Trixie) on Wayland and X11.

Castdroid mirrors the supplied HTML prototype: the same compact two-column
workspace that fills the available space without scrolling, with the action
bar pinned in view and shortcut tools available from a header popover,
Adwaita Blue / Rust Orange accents, system-driven dark/light theme, segmented
capture sources, live CLI preview, collapsible log drawer, and one-click
Cast/Stop control.

## Features

- **Device hub** — periodic/manual `adb devices -l`, USB vs TCP/IP icons, and
  a centred header pill showing the model (`getprop ro.product.model`),
  battery level (`dumpsys battery`) and connection state.
- **Device status at the top** — the left column starts with the selected
  device's model, serial, ADB state, Android version, screen resolution, live
  RAM/storage usage, battery temperature and chipset, plus other connected
  devices (no separate "summary" card). Battery percentage remains in the
  header; the engine card follows. Shortcut tools are available from the
  keyboard popover beside the accent control.
- **Wireless ADB** — `adb connect` and `adb pair` popovers with validation.
- **Quick actions** — refresh devices, `adb kill-server`, push any file to
  `/sdcard/Download/`, or install an APK with `adb install -r`. Files can also
  be dragged directly onto the window.
- **Capture sources** — Screen and Desktop share Low/Mid/High/Ultra/Extreme
  quality profiles; Desktop profiles also set virtual display dimensions and
  DPI. Manual resolution, FPS, bitrate, or display-size changes switch the
  profile to Custom. Camera offers front/back lens labels, aspect ratio, torch,
  and zoom.
- **Shared engine** — max resolution, H.264/H.265/AV1, FPS, orientation, SDL
  renderer, VSync, codec unlock, and bitrate.
- **scrcpy readiness and installer** — a compact status light beside the app
  title shows checking, ready, active, or missing. Castdroid can install or
  update the latest official Linux x86_64 release from its main menu, or from
  the warning banner when scrcpy is missing. It verifies the release SHA-256
  and installs under `$XDG_DATA_HOME/castdroid/scrcpy` (normally
  `~/.local/share/castdroid/scrcpy`) without `sudo`.
- **Session behaviour** — stay awake, keep active, screen off, audio cycle
  (SYS → MIC → OFF), always-on-top, fullscreen, borderless, save position,
  no touches, and recording into `~/videos/droidcast` with a unique random
  filename per session (custom paths remain supported).
- **HID input** — the HID Keyboard (`--keyboard=uhid`) and HID Mouse
  (`--mouse=uhid`) toggles sit in the session panel next to the other flags;
  both enabled in Screen mode collapses to `--otg`.
- **Live CLI** — always-synchronised scrcpy command line with copy button.
- **Real-time log drawer** — streamed, colourised stdout/stderr from adb and
  scrcpy, shown as a terminal overlay above the action bar so it never
  squeezes the workspace; this is the single log view in the UI.
- **Quick shortcuts** — open the keyboard-tools popover beside the accent
  control for fullscreen, Home, Back, Recents, Power, Rotate, Paste, and Screen
  Off; the eight shortcuts are also bound to `Alt+…`.
- **System theme** — follows the GNOME/Debian light or dark preference
  (`adw::ColorScheme::Default`); the accent palette includes solid colours
  and gradients.
- **Persistence** — all options and window geometry in
  `~/.config/castdroid/config.toml`.
- **Informative failures** — missing `adb`/`scrcpy` are reported in a warning
  banner. `adb` remains a separate system dependency; scrcpy can be installed
  directly from Castdroid.

## Requirements

Debian 13 (Trixie) packages:

```bash
sudo apt install build-essential pkg-config libgtk-4-dev libadwaita-1-dev adb
```

- GTK 4.14+ / Libadwaita 1.5+ (tested with GTK 4.18.6 and Libadwaita 1.7.6)
- Rust 1.85+
- Wayland or X11
- The in-app scrcpy installer supports Linux x86_64; `adb` must still be
  installed separately.

## Build and run

```bash
cargo build --release
./target/release/castdroid
```

For development:

```bash
cargo check
cargo test
cargo run
```

Optional system-wide install:

```bash
sudo install -Dm755 target/release/castdroid /usr/local/bin/castdroid
sudo install -Dm644 resources/castdroid.desktop \
  /usr/share/applications/io.github.castdroid.Castdroid.desktop
sudo install -Dm644 resources/hicolor/scalable/apps/iconnew.svg \
  /usr/share/icons/hicolor/scalable/apps/iconnew.svg
sudo gtk4-update-icon-cache -f -t /usr/share/icons/hicolor
sudo update-desktop-database
```

The desktop file is installed under the application id so GNOME Shell can
associate the window with its icon in the dock; the icon itself is named
`iconnew` and is also found from the source tree at runtime.

## Configuration

```toml
# ~/.config/castdroid/config.toml
[state]
source = "screen"
max_resolution = 1920
bitrate = 8
accent = "blue"
# ...

[window]
width = 900
height = 693
x = 0
y = 0
```

Values are clamped on load: width ≥ 780 px and height between 560 px and the
monitor work area, so the action bar is never pushed off-screen.

## CLI compatibility notes

The HTML prototype contains two scrcpy flags that do not exist in current
scrcpy releases. Castdroid uses the working equivalents:

| Prototype | Castdroid / scrcpy |
| --- | --- |
| `--window-bg=#hex` | `--background-color=#hex` |
| `--power-on` | scrcpy powers on by default; disabling **Keep Active** adds `--no-power-on` |

Everything else follows the prototype's `updateCli()` ordering and defaults.

### Window sizing

The window opens no taller than the monitor work area (`monitor height − 90`),
and the minimum height is 560 px, so the bottom action bar with the Cast/Stop
button is always reachable. If a saved geometry is taller than the current
screen it is clamped on startup.

### Wayland and window position

Wayland deliberately does not expose global window coordinates. **Save Pos**
always persists the window size; on X11 it also persists the real `x`/`y`
coordinates. GTK4 does not provide a cross-backend window-move API, so only the
size is restored at startup.

## Keyboard shortcuts

| Shortcut | Action | Effect |
| --- | --- | --- |
| `Alt+F` | Fullscreen | toggles the Castdroid window |
| `Alt+H` | Home | `input keyevent 3` |
| `Alt+B` | Back | `input keyevent 4` |
| `Alt+S` | Recents | `input keyevent 187` |
| `Alt+P` | Power | `input keyevent 26` |
| `Alt+R` | Rotate | `wm user-rotation lock 0..3` |
| `Alt+V` | Paste | `input keyevent 279` |
| `Alt+O` | Screen Off | `input keyevent 223` |
| `Alt+L` | Log drawer | toggles the terminal overlay |
| `Alt+Return` | Cast / Stop | starts or stops scrcpy |

`Alt+F` toggles the Castdroid window because scrcpy runs as a separate
process — its own `MOD+f` shortcut cannot be forwarded from this app.
## Project layout

```
src/
  main.rs        Application entry point
  adb.rs         Device status parsing and async adb commands
  backend.rs     Process spawning, streaming, backend events
  scrcpy.rs      CLI/env builder, HID flags, camera and version parsing
  session.rs     scrcpy child lifecycle (SIGTERM/SIGKILL)
  config.rs      TOML persistence
  state.rs       Persistent UI state and defaults
  ui/
    mod.rs       Window assembly, wiring, event handling, activity tail
    header.rs    Header bar, device hub, wireless ADB, appearance
    capture.rs   Source switcher, mode panels, device status, engine params
    behavior.rs  Session behaviour incl. HID input, audio cycle, record path
    footer.rs    Live CLI, log toggle, Cast/Stop
    log_view.rs  Colourised terminal drawer
    widgets.rs   Shared widget builders
resources/
  style.css                          Libadwaita-compatible compact styling
  castdroid.desktop                  Launcher entry (Icon=iconnew)
  hicolor/scalable/apps/iconnew.svg   Scalable app icon for the GNOME dock
```

## Tests

The test suite covers device status parsing, scrcpy CLI
generation for all three capture modes (including HID/OTG behaviour per mode),
camera/version parsing, TOML round-tripping, tilde expansion, and real
child-process streaming/SIGTERM handling.

```bash
cargo test
```
