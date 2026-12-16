//! Application window assembly, signal wiring and backend event handling.

pub mod behavior;
pub mod capture;
pub mod footer;
pub mod header;
pub mod log_view;
pub mod widgets;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use async_channel::Sender;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::adb::{self, Device, WifiMode};
use crate::backend::{BackendEvent, LogLevel};
use crate::config::{Config, WindowConfig};
use crate::recording;
use crate::scrcpy::{build_scrcpy_command_with_program, CameraLens, DeviceApp};
use crate::session::{self, SessionHandle};
use crate::state::{contract_home, AppState, CaptureSource, QualityProfile};

use behavior::{Behavior, BehaviorUi};
use capture::{index_of_fps, index_of_resolution, CaptureUi};
use footer::FooterUi;
use header::HeaderUi;

pub struct AppUi {
    pub window: adw::ApplicationWindow,
    pub toast_overlay: adw::ToastOverlay,
    pub state: Rc<RefCell<AppState>>,
    pub devices: Rc<RefCell<Vec<Device>>>,
    pub cameras: Rc<RefCell<Vec<CameraLens>>>,
    pub desktop_apps_serial: RefCell<Option<String>>,
    pub desktop_apps_request_id: Cell<u64>,
    pub tx: Sender<BackendEvent>,
    pub config_path: PathBuf,
    pub window_geometry: RefCell<WindowConfig>,

    pub header: HeaderUi,
    pub capture: CaptureUi,
    pub behavior: BehaviorUi,
    pub footer: FooterUi,

    pub warning_revealer: gtk::Revealer,
    pub warning_label: gtk::Label,
    pub scrcpy_install_button: gtk::Button,
    pub warning_close: gtk::Button,
    pub scrcpy_installing: Cell<bool>,
    pub tool_progress_scrcpy: gtk::ProgressBar,
    pub tool_progress_adb: gtk::ProgressBar,
    pub tool_manager: adw::Dialog,
    pub tool_status: gtk::Label,
    pub scrcpy_badge: gtk::Label,
    pub adb_badge: gtk::Label,

    pub accent_provider: gtk::CssProvider,
    pub session: RefCell<Option<SessionHandle>>,
    pub stopping: Cell<bool>,
    pub scanning: Cell<bool>,
    pub adb_available: Cell<Option<bool>>,
    pub scrcpy_available: Cell<Option<bool>>,
    pub wifi_mode: Cell<WifiMode>,
    pub pending_select: RefCell<Option<String>>,
    pub rotation_step: Cell<u32>,
    pub updating: Cell<bool>,
    pub save_source: RefCell<Option<glib::SourceId>>,
    pub log_auto_close: RefCell<Option<glib::SourceId>>,
    pub device_filter_wireless: Cell<bool>,
}

impl AppUi {
    pub fn build(
        application: &adw::Application,
        config: &Config,
        tx: Sender<BackendEvent>,
        rx: async_channel::Receiver<BackendEvent>,
    ) -> Rc<Self> {
        install_icon_theme();
        load_stylesheet();

        let state = Rc::new(RefCell::new(config.state.clone()));
        let devices = Rc::new(RefCell::new(Vec::new()));
        let cameras = Rc::new(RefCell::new(CameraLens::fallback()));

        let window = adw::ApplicationWindow::builder()
            .application(application)
            .title("Castdroid")
            .build();
        window.set_icon_name(Some("iconnew"));
        // Never open taller than the monitor work area: otherwise the action
        // bar (and its Cast button) ends up below the screen edge.
        let (monitor_w, monitor_h) = monitor_size();
        let max_height = (monitor_h - 90).max(560);
        let width = config.window.width.clamp(780, monitor_w.max(780));
        let height = config.window.height.clamp(560, max_height);
        if config.state.save_pos {
            window.set_default_size(width, height);
        } else {
            window.set_default_size(width.min(1000), height.min(700));
        }
        window.set_size_request(780, 560);

        let header = HeaderUi::build(&state.borrow());

        let manager = adw::Dialog::builder()
            .title("Castdroid")
            .content_width(420)
            .build();
        let manager_box = widgets::vbox(12);
        manager_box.set_margin_top(16);
        manager_box.set_margin_bottom(16);
        manager_box.set_margin_start(16);
        manager_box.set_margin_end(16);
        let dialog_top = widgets::hbox(6);
        let about_label = widgets::label_with_class("ABOUT", "about-dialog-heading");
        dialog_top.append(&widgets::image("help-about-symbolic", 15));
        dialog_top.append(&about_label);
        let top_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        top_spacer.set_hexpand(true);
        dialog_top.append(&top_spacer);
        let close_button = widgets::icon_only_button("window-close-symbolic", "Close");
        close_button.add_css_class("tool-dialog-close");
        dialog_top.append(&close_button);
        manager_box.append(&dialog_top);
        let about_brand = widgets::hbox(10);
        let brand_icon = widgets::image("iconnew", 40);
        about_brand.append(&brand_icon);
        let brand_text = widgets::vbox(1);
        let brand_title = widgets::hbox(6);
        brand_title.append(&widgets::label_with_class(
            "v0.1.0",
            "tool-version-badge scrcpy-badge",
        ));
        brand_text.append(&brand_title);
        brand_text.append(&widgets::label_with_class(
            "Created by venthereal",
            "dim-label",
        ));
        about_brand.append(&brand_text);
        manager_box.append(&about_brand);

        let engine_group = gtk::Box::new(gtk::Orientation::Vertical, 8);
        engine_group.add_css_class("boxed-list");
        let scrcpy_row = widgets::vbox(4);
        scrcpy_row.add_css_class("tool-manager-row");
        let scrcpy_top = widgets::hbox(8);
        let scrcpy_info = widgets::vbox(1);
        scrcpy_info.set_hexpand(true);
        let scrcpy_title = widgets::hbox(6);
        scrcpy_title.append(&widgets::label_with_class("SCRCPY", "device-status-title"));
        let scrcpy_badge = widgets::label_with_class("Checking", "tool-version-badge scrcpy-badge");
        scrcpy_title.append(&scrcpy_badge);
        scrcpy_info.append(&scrcpy_title);
        scrcpy_info.append(&widgets::label_with_class(
            "Screen mirroring and capture engine",
            "dim-label",
        ));
        let scrcpy_actions = widgets::hbox(4);
        let update_tools =
            widgets::icon_only_button("software-update-available-symbolic", "Update scrcpy");
        let uninstall_tools = widgets::icon_only_button("user-trash-symbolic", "Uninstall scrcpy");
        uninstall_tools.add_css_class("destructive-action");
        scrcpy_actions.append(&update_tools);
        scrcpy_actions.append(&uninstall_tools);
        scrcpy_top.append(&scrcpy_info);
        scrcpy_top.append(&scrcpy_actions);
        scrcpy_row.append(&scrcpy_top);
        let scrcpy_progress = gtk::ProgressBar::new();
        scrcpy_progress.set_size_request(-1, 4);
        scrcpy_row.append(&scrcpy_progress);
        engine_group.append(&scrcpy_row);

        let adb_row = widgets::vbox(4);
        adb_row.add_css_class("tool-manager-row");
        let adb_top = widgets::hbox(8);
        let adb_info = widgets::vbox(1);
        adb_info.set_hexpand(true);
        let adb_title = widgets::hbox(6);
        adb_title.append(&widgets::label_with_class("ADB", "device-status-title"));
        let adb_badge = widgets::label_with_class("Checking", "tool-version-badge adb-badge");
        adb_title.append(&adb_badge);
        adb_info.append(&adb_title);
        adb_info.append(&widgets::label_with_class(
            "Android device bridge and platform tools",
            "dim-label",
        ));
        let adb_actions = widgets::hbox(4);
        let update_adb =
            widgets::icon_only_button("software-update-available-symbolic", "Update ADB");
        let uninstall_adb = widgets::icon_only_button("user-trash-symbolic", "Uninstall ADB");
        uninstall_adb.add_css_class("destructive-action");
        adb_actions.append(&update_adb);
        adb_actions.append(&uninstall_adb);
        adb_top.append(&adb_info);
        adb_top.append(&adb_actions);
        adb_row.append(&adb_top);
        let adb_progress = gtk::ProgressBar::new();
        adb_progress.set_size_request(-1, 4);
        adb_row.append(&adb_progress);
        engine_group.append(&adb_row);
        manager_box.append(&engine_group);

        let scrcpy_browse =
            widgets::icon_only_button("folder-open-symbolic", "Choose scrcpy binary");
        let adb_browse = widgets::icon_only_button("folder-open-symbolic", "Choose adb binary");
        scrcpy_actions.append(&scrcpy_browse);
        adb_actions.append(&adb_browse);
        {
            let manager = manager.clone();
            close_button.connect_clicked(move |_| {
                manager.close();
            });
        }
        manager.set_child(Some(&manager_box));
        let notice = widgets::hbox(8);
        notice.add_css_class("tool-notice");
        notice.append(&widgets::image("dialog-information-symbolic", 15));
        notice.append(&widgets::label_with_class(
            "Free software • Not for sale or commercial redistribution.",
            "tool-notice-label",
        ));
        manager_box.append(&notice);
        let footer = widgets::hbox(8);
        let credit = widgets::label_with_class("© 2026 venthereal", "dim-label");
        credit.set_hexpand(true);
        let tool_status = widgets::label_with_class("Checking tools…", "tool-manager-status");
        footer.append(&credit);
        footer.append(&tool_status);
        manager_box.append(&footer);
        let tool_progress_scrcpy = scrcpy_progress;
        let tool_progress_adb = adb_progress;
        {
            let tx = tx.clone();
            update_tools.connect_clicked(move |_| {
                let _ = tx.send_blocking(BackendEvent::Log {
                    level: LogLevel::Info,
                    text: "[tools] paths updated; downloading latest scrcpy…".to_owned(),
                });
                crate::scrcpy_install::start_install(tx.clone());
            });
        }
        {
            let tx = tx.clone();
            update_adb
                .connect_clicked(move |_| crate::scrcpy_install::start_adb_install(tx.clone()));
        }
        {
            let tx = tx.clone();
            uninstall_tools.connect_clicked(move |_| {
                crate::scrcpy_install::start_uninstall(tx.clone());
            });
        }
        {
            let tx = tx.clone();
            uninstall_adb
                .connect_clicked(move |_| crate::scrcpy_install::start_adb_uninstall(tx.clone()));
        }
        for (button, tool) in [(scrcpy_browse, "scrcpy"), (adb_browse, "adb")] {
            let window = window.clone();
            let state = state.clone();
            button.connect_clicked(move |_| {
                let dialog = gtk::FileDialog::new();
                let state = state.clone();
                let callback = move |result: Result<gio::File, glib::Error>| {
                    if let Ok(file) = result {
                        if let Some(path) = file.path() {
                            let path = path.to_string_lossy().to_string();
                            if tool == "scrcpy" {
                                state.borrow_mut().scrcpy_path = path;
                            } else {
                                state.borrow_mut().adb_path = path;
                            }
                        }
                    }
                };
                dialog.open(Some(&window), None::<&gio::Cancellable>, callback);
            });
        }

        let capture = CaptureUi::build(&state.borrow());
        let shortcuts_popover = gtk::Popover::new();
        shortcuts_popover.set_child(Some(&capture.shortcuts_card));
        shortcuts_popover.set_position(gtk::PositionType::Bottom);
        header.tools_button.set_popover(Some(&shortcuts_popover));
        let behavior = BehaviorUi::build(&state.borrow());
        let footer = FooterUi::build();

        // --- Warning banner ---------------------------------------------
        let warning_row = widgets::hbox(6);
        warning_row.add_css_class("warning-banner");
        let warning_icon = widgets::image("dialog-warning-symbolic", 14);
        warning_icon.add_css_class("status-warning");
        warning_row.append(&warning_icon);
        let warning_label = widgets::label("");
        warning_label.set_hexpand(true);
        warning_label.set_wrap(true);
        warning_row.append(&warning_label);
        let scrcpy_install_button = gtk::Button::with_label("Install Latest");
        scrcpy_install_button.add_css_class("suggested-action");
        scrcpy_install_button.set_tooltip_text(Some(
            "Download the latest official scrcpy release, verify its SHA-256, and install it for this user without sudo.",
        ));
        scrcpy_install_button.set_visible(false);
        warning_row.append(&scrcpy_install_button);
        let warning_close = widgets::icon_only_button("window-close-symbolic", "Dismiss");
        warning_row.append(&warning_close);
        let warning_revealer = gtk::Revealer::new();
        warning_revealer.set_transition_type(gtk::RevealerTransitionType::SlideDown);
        warning_revealer.set_reveal_child(false);
        warning_revealer.set_child(Some(&warning_row));

        // --- Workspace ---------------------------------------------------
        let workspace = widgets::vbox(10);
        workspace.set_margin_top(12);
        workspace.set_margin_bottom(12);
        workspace.set_margin_start(12);
        workspace.set_margin_end(12);
        workspace.set_hexpand(true);
        workspace.set_vexpand(true);
        workspace.append(&warning_revealer);

        let columns = gtk::Grid::new();
        columns.set_column_spacing(10);
        columns.set_row_spacing(0);
        columns.set_column_homogeneous(true);
        columns.set_hexpand(true);
        columns.set_vexpand(true);
        columns.attach(&capture.root, 0, 0, 7, 1);
        columns.attach(&behavior.root, 7, 0, 5, 1);
        workspace.append(&columns);

        // --- Drop overlay ------------------------------------------------
        let drop_content = widgets::vbox(8);
        drop_content.set_halign(gtk::Align::Center);
        drop_content.set_valign(gtk::Align::Center);
        drop_content.append(&widgets::image("document-send-symbolic", 22));
        drop_content.append(&widgets::label_with_class(
            "Drop APK / File to Push",
            "drop-label",
        ));

        let drop_overlay = gtk::Box::new(gtk::Orientation::Vertical, 0);
        drop_overlay.add_css_class("drop-overlay");
        drop_overlay.set_halign(gtk::Align::Fill);
        drop_overlay.set_valign(gtk::Align::Fill);
        drop_overlay.set_can_target(false);
        drop_overlay.set_visible(false);
        drop_overlay.append(&drop_content);

        // The log drawer floats above the workspace (like a terminal panel), so
        // opening it never squeezes or clips the two columns.
        footer.log_revealer.set_halign(gtk::Align::Fill);
        footer.log_revealer.set_valign(gtk::Align::End);

        let content_overlay = gtk::Overlay::new();
        content_overlay.set_child(Some(&workspace));
        content_overlay.set_hexpand(true);
        content_overlay.set_vexpand(true);
        content_overlay.add_overlay(&footer.log_revealer);
        content_overlay.add_overlay(&drop_overlay);

        // --- Window layout ------------------------------------------------
        // HeaderBar (top, fixed) · workspace (fills) · action bar (bottom,
        // fixed).
        let root = widgets::vbox(0);
        root.set_vexpand(true);
        root.append(&content_overlay);
        root.append(&footer.root);

        let toast_overlay = adw::ToastOverlay::new();
        toast_overlay.set_child(Some(&root));

        let toolbar_view = adw::ToolbarView::new();
        toolbar_view.add_top_bar(&header.root);
        toolbar_view.set_content(Some(&toast_overlay));
        window.set_content(Some(&toolbar_view));

        let ui = Rc::new(Self {
            window,
            toast_overlay,
            state,
            devices,
            cameras,
            desktop_apps_serial: RefCell::new(None),
            desktop_apps_request_id: Cell::new(0),
            tx,
            config_path: Config::path(),
            window_geometry: RefCell::new(config.window.clone()),
            header,
            capture,
            behavior,
            footer,
            warning_revealer,
            warning_label,
            scrcpy_install_button,
            warning_close,
            scrcpy_installing: Cell::new(false),
            tool_progress_scrcpy,
            tool_progress_adb,
            tool_manager: manager,
            tool_status,
            scrcpy_badge,
            adb_badge,
            accent_provider: gtk::CssProvider::new(),
            session: RefCell::new(None),
            stopping: Cell::new(false),
            scanning: Cell::new(false),
            adb_available: Cell::new(None),
            scrcpy_available: Cell::new(None),
            wifi_mode: Cell::new(WifiMode::Connect),
            pending_select: RefCell::new(None),
            rotation_step: Cell::new(0),
            updating: Cell::new(false),
            save_source: RefCell::new(None),
            log_auto_close: RefCell::new(None),
            device_filter_wireless: Cell::new(false),
        });

        install_accent_provider(&ui);
        apply_accent(&ui);
        apply_theme(&ui);
        connect(&ui, application);
        start_event_loop(&ui, rx);
        install_drag_and_drop(&ui, &drop_overlay);

        ui
    }

    pub fn toast(&self, text: &str) {
        let toast = adw::Toast::new(text);
        toast.set_timeout(2);
        self.toast_overlay.add_toast(toast);
    }

    pub fn log(&self, level: LogLevel, text: &str) {
        self.footer.log_view.append(level, text);
        if level != LogLevel::Stat {
            self.footer.mark_unseen();
        }
    }

    pub fn current_device(&self) -> Option<Device> {
        let serial = self.state.borrow().selected_device.clone()?;
        self.devices
            .borrow()
            .iter()
            .find(|device| device.serial == serial)
            .cloned()
    }
}

fn load_stylesheet() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("../../resources/style.css"));
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Primary monitor size in logical pixels, with a safe fallback.
fn monitor_size() -> (i32, i32) {
    gdk::Display::default()
        .and_then(|display| display.monitors().item(0))
        .and_then(|monitor| monitor.downcast::<gdk::Monitor>().ok())
        .map(|monitor| {
            let geometry = monitor.geometry();
            (geometry.width(), geometry.height())
        })
        .unwrap_or((1280, 800))
}

/// Make the bundled `castdroid` icon resolvable from the source tree and the
/// system icon theme.
fn install_icon_theme() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let theme = gtk::IconTheme::for_display(&display);
    let bundled_icons =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/hicolor/scalable/apps");
    if bundled_icons.exists() {
        theme.add_search_path(&bundled_icons);
    }
    theme.add_search_path("/usr/share/icons");
}

fn install_accent_provider(ui: &AppUi) {
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &ui.accent_provider,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
}

fn apply_accent(ui: &AppUi) {
    let accent = ui.state.borrow().accent;
    let (start, end, hover) = accent.colors();
    let css = format!(
        "@define-color castdroid_accent {start};\n\
         @define-color castdroid_accent_hover {hover};\n\
         @define-color castdroid_accent_start {start};\n\
         @define-color castdroid_accent_end {end};\n\
         @define-color castdroid_accent_soft alpha({start}, 0.16);\n\
         @define-color castdroid_accent_fg #ffffff;\n\
         @define-color accent_bg_color {start};\n\
         @define-color accent_color {start};\n\
         @define-color accent_fg_color #ffffff;\n"
    );
    ui.accent_provider.load_from_string(&css);
}

fn apply_theme(ui: &AppUi) {
    let scheme = if ui.state.borrow().dark_mode {
        adw::ColorScheme::ForceDark
    } else {
        adw::ColorScheme::ForceLight
    };
    adw::StyleManager::default().set_color_scheme(scheme);
}

fn save_now(ui: &AppUi) {
    let state = ui.state.borrow().clone();
    if state.save_pos && !ui.window.is_maximized() {
        let mut geometry = ui.window_geometry.borrow_mut();
        geometry.width = ui.window.width().max(760);
        geometry.height = ui.window.height().max(600);
        if let Some((x, y)) = x11_window_position(&ui.window) {
            geometry.x = x;
            geometry.y = y;
        }
    }
    let config = Config {
        state,
        window: ui.window_geometry.borrow().clone(),
    };
    if let Err(err) = config.save_to(&ui.config_path) {
        ui.log(
            LogLevel::Error,
            &format!("[castdroid] could not save config: {err}"),
        );
    }
}

fn schedule_save(ui: &Rc<AppUi>) {
    if let Some(id) = ui.save_source.borrow_mut().take() {
        id.remove();
    }
    let weak = Rc::downgrade(ui);
    let id = glib::timeout_add_local_once(Duration::from_millis(350), move || {
        if let Some(ui) = weak.upgrade() {
            // The source is firing now; forget it so a later schedule_save()
            // never tries to remove an already-fired SourceId.
            *ui.save_source.borrow_mut() = None;
            save_now(&ui);
        }
    });
    *ui.save_source.borrow_mut() = Some(id);
}

/// Read the toplevel position on X11. Returns `None` on Wayland (or if the
/// surface has not been realized yet), where global window coordinates do not
/// exist by design.
fn x11_window_position(window: &adw::ApplicationWindow) -> Option<(i32, i32)> {
    let surface = window.surface()?;
    let display = surface.display().downcast::<gdk4_x11::X11Display>().ok()?;
    let surface = surface.downcast::<gdk4_x11::X11Surface>().ok()?;
    let xdisplay = unsafe { display.xdisplay() };
    if xdisplay.is_null() {
        return None;
    }
    let xid = surface.xid();
    let root = display.xrootwindow();
    let mut x = 0;
    let mut y = 0;
    let mut child = 0;
    let translated = unsafe {
        x11::xlib::XTranslateCoordinates(xdisplay, xid, root, 0, 0, &mut x, &mut y, &mut child)
    };
    if translated != 0 {
        Some((x, y))
    } else {
        None
    }
}

fn show_warning(ui: &AppUi, text: &str) {
    ui.warning_label.set_text(text);
    ui.warning_revealer.set_reveal_child(true);
}

fn hide_warning(ui: &AppUi) {
    ui.warning_revealer.set_reveal_child(false);
}

fn connect(ui: &Rc<AppUi>, application: &adw::Application) {
    wire_header(ui);
    wire_capture(ui);
    wire_behavior(ui);
    wire_footer(ui);
    wire_shortcuts(ui, application);
    wire_window(ui);
    startup(ui);
}

fn wire_header(ui: &Rc<AppUi>) {
    {
        let ui = ui.clone();
        let theme_button = ui.header.theme_button.clone();
        theme_button.connect_clicked(move |_| {
            let dark_mode = {
                let mut state = ui.state.borrow_mut();
                state.dark_mode = !state.dark_mode;
                state.dark_mode
            };
            ui.header.theme_icon.set_icon_name(Some(if dark_mode {
                "weather-clear-night-symbolic"
            } else {
                "weather-clear-symbolic"
            }));
            ui.header.theme_button.set_tooltip_text(Some(if dark_mode {
                "Switch to light theme"
            } else {
                "Switch to dark theme"
            }));
            apply_theme(&ui);
            schedule_save(&ui);
        });
    }

    {
        let ui = ui.clone();
        ui.header
            .device_list
            .clone()
            .connect_row_activated(move |_, row| {
                let index = row.index().max(0) as usize;
                let serial = ui
                    .devices
                    .borrow()
                    .get(index)
                    .map(|device| device.serial.clone());
                if let Some(serial) = serial {
                    select_device(&ui, &serial);
                }
                ui.header.device_popover.popdown();
            });
    }

    {
        let ui = ui.clone();
        ui.header
            .device_wireless_button
            .clone()
            .connect_clicked(move |_| {
                ui.header.device_popover.popdown();
                ui.header.wireless_button.popup();
            });
    }

    for (filter, wireless) in [
        (ui.header.device_usb_filter.clone(), false),
        (ui.header.device_wifi_filter.clone(), true),
    ] {
        let ui = ui.clone();
        filter.connect_toggled(move |button| {
            if button.is_active() {
                ui.device_filter_wireless.set(wireless);
                render_device_list(&ui);
            }
        });
    }

    {
        let ui = ui.clone();
        ui.header.scan_button.clone().connect_clicked(move |_| {
            start_scan(&ui, true);
        });
    }

    {
        let ui = ui.clone();
        ui.header.kill_button.clone().connect_clicked(move |_| {
            ui.log(LogLevel::Warn, "[adb] killing ADB server…");
            ui.toast("Killing ADB server");
            adb::kill_server(ui.tx.clone());
        });
    }

    {
        let ui = ui.clone();
        ui.header.push_button.clone().connect_clicked(move |_| {
            open_push_dialog(&ui);
        });
    }

    {
        let ui = ui.clone();
        ui.header.wifi_close.clone().connect_clicked(move |_| {
            ui.header.wireless_button.popdown();
        });
    }

    {
        let ui = ui.clone();
        ui.header
            .wifi_connect_tab
            .clone()
            .connect_toggled(move |button| {
                if button.is_active() {
                    set_wifi_mode(&ui, WifiMode::Connect);
                }
            });
    }

    {
        let ui = ui.clone();
        ui.header
            .wifi_pair_tab
            .clone()
            .connect_toggled(move |button| {
                if button.is_active() {
                    set_wifi_mode(&ui, WifiMode::Pair);
                }
            });
    }

    {
        let ui = ui.clone();
        ui.header.wifi_action.clone().connect_clicked(move |_| {
            execute_wifi(&ui);
        });
    }

    {
        let ui = ui.clone();
        ui.header
            .wifi_ip
            .clone()
            .connect_activate(move |_| execute_wifi(&ui));
    }
    {
        let ui = ui.clone();
        ui.header
            .wifi_port
            .clone()
            .connect_activate(move |_| execute_wifi(&ui));
    }
    {
        let ui = ui.clone();
        ui.header
            .wifi_code
            .clone()
            .connect_activate(move |_| execute_wifi(&ui));
    }

    for (accent, button) in &ui.header.accent_choices {
        let ui = ui.clone();
        let accent = *accent;
        button.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            let changed = {
                let mut state = ui.state.borrow_mut();
                if state.accent == accent {
                    false
                } else {
                    state.accent = accent;
                    true
                }
            };
            if changed {
                apply_accent(&ui);
                ui.header.accent_button.popdown();
                ui.toast(&format!("{} accent", accent.label()));
                schedule_save(&ui);
            }
        });
    }

    {
        let ui = ui.clone();
        ui.header
            .about_button
            .clone()
            .connect_clicked(move |_| show_about(&ui));
    }

    {
        let ui = ui.clone();
        ui.header.quit_button.clone().connect_clicked(move |_| {
            let dialog = adw::AlertDialog::new(
                Some("Are you sure you want to quit?"),
                Some("Any active scrcpy session will be stopped."),
            );
            dialog.add_response("cancel", "No");
            dialog.add_response("quit", "Yes");
            dialog.set_response_appearance("quit", adw::ResponseAppearance::Destructive);
            dialog.set_default_response(Some("cancel"));
            dialog.set_close_response("cancel");
            let window = ui.window.clone();
            dialog.choose(
                Some(&ui.window),
                None::<&gio::Cancellable>,
                move |response| {
                    if response == "quit" {
                        window.close();
                    }
                },
            );
        });
    }

    {
        let ui = ui.clone();
        ui.warning_close
            .clone()
            .connect_clicked(move |_| hide_warning(&ui));
    }

    {
        let ui = ui.clone();
        ui.scrcpy_install_button
            .clone()
            .connect_clicked(move |_| start_scrcpy_install(&ui));
    }

    {
        let ui = ui.clone();
        ui.header
            .scrcpy_manage_button
            .clone()
            .connect_clicked(move |_| ui.tool_manager.present(Some(&ui.window)));
    }
}

fn start_scrcpy_install(ui: &Rc<AppUi>) {
    if ui.scrcpy_installing.replace(true) {
        return;
    }
    if !crate::scrcpy_install::supports_install() {
        ui.scrcpy_installing.set(false);
        show_warning(
            ui,
            "Automatic scrcpy installation is supported on Linux x86_64 only.",
        );
        return;
    }
    // Keep the existing menu action non-blocking and explicit: tool probing
    // must complete before this action becomes visible (see handle_tools).
    ui.scrcpy_install_button.set_sensitive(false);
    ui.scrcpy_install_button.set_label("Installing…");
    ui.header.scrcpy_manage_button.set_sensitive(false);
    ui.header.scrcpy_manage_button.set_label("Installing…");
    ui.log(
        LogLevel::Info,
        "[scrcpy] downloading the latest verified release from Genymobile/scrcpy",
    );
    crate::scrcpy_install::start_install(ui.tx.clone());
}

fn set_wifi_mode(ui: &AppUi, mode: WifiMode) {
    ui.wifi_mode.set(mode);
    let pair = mode == WifiMode::Pair;
    ui.header.wifi_code_row.set_visible(pair);
    ui.header
        .wifi_port
        .set_text(if pair { "37129" } else { "5555" });
    ui.header.wifi_action_label.set_text(if pair {
        "Pair Device"
    } else {
        "Connect TCP/IP"
    });
    if pair {
        ui.header.wifi_code.grab_focus();
    } else {
        ui.header.wifi_ip.grab_focus();
    }
}

fn execute_wifi(ui: &AppUi) {
    let ip = ui.header.wifi_ip.text().trim().to_owned();
    if ip.is_empty() {
        ui.toast("Enter the device IP address");
        ui.header.wifi_ip.grab_focus();
        return;
    }

    let mode = ui.wifi_mode.get();
    let default_port = if mode == WifiMode::Pair {
        "37129"
    } else {
        "5555"
    };
    let port = {
        let text = ui.header.wifi_port.text().trim().to_owned();
        if text.is_empty() {
            default_port.to_owned()
        } else {
            text
        }
    };
    if port.parse::<u16>().is_err() {
        ui.toast("Enter a valid TCP port");
        return;
    }

    match mode {
        WifiMode::Connect => {
            ui.log(LogLevel::Info, &format!("[adb] connecting to {ip}:{port}…"));
            adb::connect(ip, port, ui.tx.clone());
        }
        WifiMode::Pair => {
            let code = ui.header.wifi_code.text().trim().to_owned();
            if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
                ui.toast("Enter the 6-digit pairing code");
                ui.header.wifi_code.grab_focus();
                return;
            }
            ui.log(LogLevel::Info, &format!("[adb] pairing with {ip}:{port}…"));
            adb::pair(ip, port, code, ui.tx.clone());
        }
    }

    ui.header.wireless_button.popdown();
}

fn show_about(ui: &AppUi) {
    ui.tool_manager.present(Some(&ui.window));
}

fn open_push_dialog(ui: &Rc<AppUi>) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title("Push File / Install APK");

    let filter = gtk::FileFilter::new();
    filter.set_name(Some("APK & all files"));
    filter.add_pattern("*");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));

    let ui = ui.clone();
    let window = ui.window.clone();
    dialog.open(Some(&window), None::<&gio::Cancellable>, move |result| {
        if let Ok(file) = result {
            if let Some(path) = file.path() {
                push_path(&ui, path);
            }
        }
    });
}

fn open_record_dialog(ui: &Rc<AppUi>) {
    let directory = match default_recording_directory() {
        Ok(directory) => directory,
        Err(error) => {
            ui.log(
                LogLevel::Error,
                &format!("[record] Could not open recording folder: {error}"),
            );
            ui.toast("Could not open recording folder");
            return;
        }
    };
    let initial_path = match recording::unique_recording_path(&directory) {
        Ok(path) => path,
        Err(error) => {
            ui.log(
                LogLevel::Error,
                &format!("[record] Could not prepare recording folder: {error:#}"),
            );
            ui.toast("Could not prepare recording folder");
            return;
        }
    };
    let Some(initial_name) = initial_path.file_name() else {
        ui.log(
            LogLevel::Error,
            "[record] Could not generate a recording filename",
        );
        ui.toast("Could not generate recording filename");
        return;
    };

    let dialog = gtk::FileDialog::new();
    dialog.set_title("Recording output");
    dialog.set_initial_name(Some(&initial_name.to_string_lossy()));
    dialog.set_initial_folder(Some(&gio::File::for_path(directory)));

    let ui = ui.clone();
    let window = ui.window.clone();
    dialog.save(Some(&window), None::<&gio::Cancellable>, move |result| {
        if let Ok(file) = result {
            if let Some(path) = file.path() {
                let path = contract_home(&path.to_string_lossy());
                {
                    let mut state = ui.state.borrow_mut();
                    state.record_path = path.clone();
                    state.record_auto_name = false;
                }
                let was_updating = ui.updating.replace(true);
                ui.behavior.record_entry.set_text(&path);
                ui.updating.set(was_updating);
                refresh_cli(&ui);
            }
        }
    });
}

fn wire_capture(ui: &Rc<AppUi>) {
    // Capture-source segmented buttons.
    for (index, button) in ui.capture.source_buttons.iter().enumerate() {
        let ui = ui.clone();
        let source = CaptureSource::ALL[index];
        button.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            let changed = {
                let mut state = ui.state.borrow_mut();
                if state.source == source {
                    false
                } else {
                    state.source = source;
                    true
                }
            };
            if changed {
                sync_source(&ui);
                refresh_cli(&ui);
                if source == CaptureSource::Desktop {
                    ensure_desktop_apps(&ui, false);
                }
            }
        });
    }

    connect_quality_profile(ui, &ui.capture.screen_quality);
    connect_quality_profile(ui, &ui.capture.desktop_quality);

    // Camera: lens list.
    {
        let ui = ui.clone();
        ui.capture
            .camera_dropdown
            .clone()
            .connect_selected_notify(move |dropdown| {
                if ui.updating.get() {
                    return;
                }
                let index = dropdown.selected() as usize;
                let id = {
                    let cameras = ui.cameras.borrow();
                    cameras.get(index).map(|lens| lens.id.clone())
                };
                if let Some(id) = id {
                    {
                        let mut state = ui.state.borrow_mut();
                        state.camera_id = id;
                    }
                    refresh_cli(&ui);
                }
            });
    }
    {
        let ui = ui.clone();
        ui.capture
            .camera_refresh
            .clone()
            .connect_clicked(move |button| {
                let Some(device) = ui.current_device() else {
                    ui.toast("Select a device first");
                    return;
                };
                if !device.usable() {
                    ui.toast(&format!("Device is {}", device.state));
                    return;
                }
                button.set_sensitive(false);
                ui.log(
                    LogLevel::Info,
                    &format!("[scrcpy] listing cameras on {}…", device.display_name()),
                );
                adb::list_cameras(device.serial, ui.tx.clone());
            });
    }
    {
        let ui = ui.clone();
        ui.capture
            .camera_aspect
            .clone()
            .connect_selected_notify(move |dropdown| {
                let aspect = match dropdown.selected() {
                    1 => "16:9",
                    2 => "4:3",
                    3 => "1:1",
                    _ => "default",
                };
                ui.state.borrow_mut().camera_aspect = aspect.to_owned();
                refresh_cli(&ui);
            });
    }
    {
        let ui = ui.clone();
        ui.capture
            .camera_torch
            .clone()
            .connect_toggled(move |button| {
                ui.state.borrow_mut().camera_torch = button.is_active();
                refresh_cli(&ui);
            });
    }
    {
        let ui = ui.clone();
        ui.capture
            .camera_zoom
            .clone()
            .connect_value_changed(move |scale| {
                if ui.updating.get() {
                    return;
                }
                let zoom = scale.value();
                ui.state.borrow_mut().camera_zoom = zoom;
                ui.capture
                    .camera_zoom_label
                    .set_text(&format!("{zoom:.1}x"));
                refresh_cli(&ui);
            });
    }

    wire_desktop(ui);
    wire_shared_params(ui);
}

fn wire_desktop(ui: &Rc<AppUi>) {
    {
        let ui = ui.clone();
        ui.capture
            .desktop_app_dropdown
            .clone()
            .connect_selected_notify(move |dropdown| {
                if ui.updating.get() {
                    return;
                }
                let selected = dropdown.selected();
                let package = if selected == 0 {
                    String::new()
                } else {
                    ui.capture
                        .desktop_apps
                        .borrow()
                        .get(selected.saturating_sub(1) as usize)
                        .map(|app| app.package.clone())
                        .unwrap_or_default()
                };
                let changed = {
                    let mut state = ui.state.borrow_mut();
                    if state.desktop_app == package {
                        false
                    } else {
                        state.desktop_app = package;
                        true
                    }
                };
                if changed {
                    refresh_cli(&ui);
                }
            });
    }

    {
        let ui = ui.clone();
        ui.capture
            .desktop_app_refresh
            .clone()
            .connect_clicked(move |_| {
                let Some(device) = ui.current_device() else {
                    ui.toast("Select a device first");
                    return;
                };
                if !device.usable() {
                    ui.toast(&format!("Device is {}", device.state));
                    return;
                }
                ensure_desktop_apps(&ui, true);
            });
    }

    {
        let ui = ui.clone();
        ui.capture.vd_ratio.clone().connect_toggled(move |button| {
            ui.state.borrow_mut().ratio_lock = button.is_active();
            schedule_save(&ui);
        });
    }

    {
        let ui = ui.clone();
        ui.capture.vd_w.clone().connect_value_changed(move |scale| {
            if ui.updating.get() {
                return;
            }
            let width = scale.value().round() as u32;
            let mut height = ui.state.borrow().vd_h;
            if ui.state.borrow().ratio_lock {
                height = ((width as f64 * 9.0 / 16.0).round() as u32).clamp(480, 2560);
                ui.updating.set(true);
                ui.capture.vd_h.set_value(height as f64);
                ui.updating.set(false);
                ui.capture.vd_h_label.set_text(&height.to_string());
            }
            {
                let mut state = ui.state.borrow_mut();
                state.vd_w = width;
                state.vd_h = height;
            }
            ui.capture.vd_w_label.set_text(&width.to_string());
            mark_quality_profile_custom(&ui);
            refresh_cli(&ui);
        });
    }

    {
        let ui = ui.clone();
        ui.capture.vd_h.clone().connect_value_changed(move |scale| {
            if ui.updating.get() {
                return;
            }
            let requested = scale.value().round() as u32;
            let mut width = ui.state.borrow().vd_w;
            let mut height = requested;
            if ui.state.borrow().ratio_lock {
                width = ((requested as f64 * 16.0 / 9.0).round() as u32).clamp(640, 3840);
                height = ((width as f64 * 9.0 / 16.0).round() as u32).clamp(480, 2560);
                ui.updating.set(true);
                ui.capture.vd_w.set_value(width as f64);
                if height != requested {
                    ui.capture.vd_h.set_value(height as f64);
                }
                ui.updating.set(false);
                ui.capture.vd_w_label.set_text(&width.to_string());
                ui.capture.vd_h_label.set_text(&height.to_string());
            }
            {
                let mut state = ui.state.borrow_mut();
                state.vd_w = width;
                state.vd_h = height;
            }
            ui.capture.vd_h_label.set_text(&height.to_string());
            mark_quality_profile_custom(&ui);
            refresh_cli(&ui);
        });
    }

    {
        let ui = ui.clone();
        ui.capture
            .vd_dpi
            .clone()
            .connect_value_changed(move |scale| {
                if ui.updating.get() {
                    return;
                }
                let dpi = scale.value().round() as u32;
                ui.state.borrow_mut().vd_dpi = dpi;
                ui.capture.vd_dpi_label.set_text(&dpi.to_string());
                mark_quality_profile_custom(&ui);
                refresh_cli(&ui);
            });
    }

    {
        let ui = ui.clone();
        ui.capture
            .vd_bg
            .clone()
            .connect_notify_local(Some("rgba"), move |button, _| {
                let hex = rgba_to_hex(&button.rgba());
                ui.state.borrow_mut().vd_bg = hex.clone();
                ui.capture.vd_bg_label.set_text(&hex);
                refresh_cli(&ui);
            });
    }
}

fn wire_shared_params(ui: &Rc<AppUi>) {
    {
        let ui = ui.clone();
        ui.capture
            .res_dropdown
            .clone()
            .connect_selected_notify(move |dropdown| {
                if ui.updating.get() {
                    return;
                }
                let resolution = match dropdown.selected() {
                    1 => 1280,
                    2 => 1920,
                    3 => 2560,
                    4 => 3840,
                    5 => 1024,
                    _ => 0,
                };
                ui.state.borrow_mut().max_resolution = resolution;
                mark_quality_profile_custom(&ui);
                refresh_cli(&ui);
            });
    }
    {
        let ui = ui.clone();
        ui.capture
            .codec_dropdown
            .clone()
            .connect_selected_notify(move |dropdown| {
                let codec = match dropdown.selected() {
                    1 => crate::state::Codec::H265,
                    2 => crate::state::Codec::Av1,
                    _ => crate::state::Codec::H264,
                };
                ui.state.borrow_mut().codec = codec;
                refresh_cli(&ui);
            });
    }
    {
        let ui = ui.clone();
        ui.capture
            .fps_dropdown
            .clone()
            .connect_selected_notify(move |dropdown| {
                if ui.updating.get() {
                    return;
                }
                let fps = match dropdown.selected() {
                    1 => Some(120),
                    2 => Some(90),
                    3 => Some(60),
                    4 => Some(30),
                    _ => None,
                };
                ui.state.borrow_mut().max_fps = fps;
                mark_quality_profile_custom(&ui);
                refresh_cli(&ui);
            });
    }
    {
        let ui = ui.clone();
        ui.capture
            .rot_dropdown
            .clone()
            .connect_selected_notify(move |dropdown| {
                let rotation = match dropdown.selected() {
                    1 => Some(0),
                    2 => Some(90),
                    3 => Some(180),
                    4 => Some(270),
                    _ => None,
                };
                ui.state.borrow_mut().orientation = rotation;
                refresh_cli(&ui);
            });
    }
    {
        let ui = ui.clone();
        ui.capture
            .renderer_dropdown
            .clone()
            .connect_selected_notify(move |dropdown| {
                let renderer = match dropdown.selected() {
                    1 => crate::state::Renderer::OpenGl,
                    2 => crate::state::Renderer::Vulkan,
                    3 => crate::state::Renderer::Software,
                    _ => crate::state::Renderer::OpenGles2,
                };
                ui.state.borrow_mut().renderer = renderer;
                refresh_cli(&ui);
            });
    }
    {
        let ui = ui.clone();
        ui.capture.vsync.clone().connect_toggled(move |button| {
            ui.state.borrow_mut().vsync = button.is_active();
            refresh_cli(&ui);
        });
    }
    {
        let ui = ui.clone();
        ui.capture.unlock.clone().connect_toggled(move |button| {
            ui.state.borrow_mut().unlock_codec = button.is_active();
            refresh_cli(&ui);
        });
    }
    {
        let ui = ui.clone();
        ui.capture
            .bitrate
            .clone()
            .connect_value_changed(move |scale| {
                if ui.updating.get() {
                    return;
                }
                let bitrate = scale.value().round() as u32;
                ui.state.borrow_mut().bitrate = bitrate;
                ui.capture.bitrate_label.set_text(&format!("{bitrate}M"));
                mark_quality_profile_custom(&ui);
                refresh_cli(&ui);
            });
    }
}

fn connect_quality_profile(ui: &Rc<AppUi>, dropdown: &gtk::DropDown) {
    let ui = ui.clone();
    dropdown.clone().connect_selected_notify(move |dropdown| {
        if ui.updating.get() {
            return;
        }
        let profile = QualityProfile::from_index(dropdown.selected());
        ui.state.borrow_mut().apply_quality_profile(profile);
        sync_quality_profile_controls(&ui);
        refresh_cli(&ui);
    });
}

fn sync_quality_profile_controls(ui: &Rc<AppUi>) {
    let state = ui.state.borrow();
    let was_updating = ui.updating.replace(true);
    let profile = state.quality_profile.index();
    ui.capture.screen_quality.set_selected(profile);
    ui.capture.desktop_quality.set_selected(profile);
    ui.capture
        .res_dropdown
        .set_selected(index_of_resolution(state.max_resolution));
    ui.capture
        .fps_dropdown
        .set_selected(index_of_fps(state.max_fps));
    ui.capture.bitrate.set_value(state.bitrate as f64);
    ui.capture
        .bitrate_label
        .set_text(&format!("{}M", state.bitrate));
    ui.capture.vd_w.set_value(state.vd_w as f64);
    ui.capture.vd_h.set_value(state.vd_h as f64);
    ui.capture.vd_dpi.set_value(state.vd_dpi as f64);
    ui.capture.vd_w_label.set_text(&state.vd_w.to_string());
    ui.capture.vd_h_label.set_text(&state.vd_h.to_string());
    ui.capture.vd_dpi_label.set_text(&state.vd_dpi.to_string());
    ui.updating.set(was_updating);
}

fn mark_quality_profile_custom(ui: &Rc<AppUi>) {
    let changed = {
        let mut state = ui.state.borrow_mut();
        if state.quality_profile == QualityProfile::Custom {
            false
        } else {
            state.quality_profile = QualityProfile::Custom;
            true
        }
    };
    if changed {
        let was_updating = ui.updating.replace(true);
        let custom = QualityProfile::Custom.index();
        ui.capture.screen_quality.set_selected(custom);
        ui.capture.desktop_quality.set_selected(custom);
        ui.updating.set(was_updating);
    }
}

fn wire_behavior(ui: &Rc<AppUi>) {
    for (behavior, button) in &ui.behavior.buttons {
        let ui = ui.clone();
        let behavior = *behavior;
        let button = button.clone();
        button.connect_clicked(move |_| {
            let active = !behavior.value(&ui.state.borrow());
            behavior.set(&mut ui.state.borrow_mut(), active);
            ui.behavior.sync_behavior(behavior, active);
            if behavior == Behavior::NoControl {
                sync_control_flags(&ui);
            }
            if behavior == Behavior::SavePos && active {
                save_now(&ui);
            }
            if behavior == Behavior::Record && active {
                let needs_auto_path = {
                    let state = ui.state.borrow();
                    state.record_auto_name || state.record_path.trim().is_empty()
                };
                if needs_auto_path {
                    ui.state.borrow_mut().record_auto_name = true;
                    if let Err(error) = set_default_record_path(&ui) {
                        Behavior::Record.set(&mut ui.state.borrow_mut(), false);
                        ui.behavior.sync_behavior(Behavior::Record, false);
                        ui.log(
                            LogLevel::Error,
                            &format!("[record] Could not prepare recording path: {error}"),
                        );
                        ui.toast("Could not prepare recording path");
                        refresh_cli(&ui);
                        return;
                    }
                }
            }
            refresh_cli(&ui);
        });
    }

    // HID keyboard / mouse (same panel as the other session flags).
    {
        let ui = ui.clone();
        ui.capture
            .hid_keyboard
            .clone()
            .connect_toggled(move |button| {
                if ui.updating.get() {
                    return;
                }
                ui.state.borrow_mut().set_hid_keyboard(button.is_active());
                sync_control_flags(&ui);
                ui.log(
                    LogLevel::Info,
                    if button.is_active() {
                        "[hid] keyboard enabled"
                    } else {
                        "[hid] keyboard disabled"
                    },
                );
                refresh_cli(&ui);
            });
    }
    {
        let ui = ui.clone();
        ui.capture.hid_mouse.clone().connect_toggled(move |button| {
            if ui.updating.get() {
                return;
            }
            ui.state.borrow_mut().set_hid_mouse(button.is_active());
            sync_control_flags(&ui);
            ui.log(
                LogLevel::Info,
                if button.is_active() {
                    "[hid] mouse enabled"
                } else {
                    "[hid] mouse disabled"
                },
            );
            refresh_cli(&ui);
        });
    }

    {
        let ui = ui.clone();
        ui.header.gamepad_button.clone().connect_clicked(move |_| {
            show_gamepad_config(&ui);
        });
    }

    {
        let ui = ui.clone();
        ui.behavior.audio_button.clone().connect_clicked(move |_| {
            let mode = {
                let mut state = ui.state.borrow_mut();
                state.audio = state.audio.next();
                state.audio
            };
            ui.behavior.sync_audio(mode);
            ui.toast(&format!("Audio: {}", mode.badge()));
            refresh_cli(&ui);
        });
    }

    {
        let ui = ui.clone();
        ui.behavior
            .record_entry
            .clone()
            .connect_changed(move |entry| {
                if ui.updating.get() {
                    return;
                }
                let mut state = ui.state.borrow_mut();
                state.record_path = entry.text().to_string();
                state.record_auto_name = false;
                drop(state);
                refresh_cli(&ui);
            });
    }

    {
        let ui = ui.clone();
        ui.behavior.record_browse.clone().connect_clicked(move |_| {
            open_record_dialog(&ui);
        });
    }
}

fn sync_control_flags(ui: &Rc<AppUi>) {
    let state = ui.state.borrow();
    let was_updating = ui.updating.replace(true);
    ui.capture.hid_keyboard.set_active(state.hid_keyboard);
    ui.capture.hid_mouse.set_active(state.hid_mouse);
    ui.behavior
        .sync_behavior(Behavior::NoControl, state.no_control);
    ui.updating.set(was_updating);
}

fn show_gamepad_config(ui: &Rc<AppUi>) {
    let device = ui.current_device();
    let usb_connected = device.as_ref().is_some_and(|device| !device.wireless);
    let host_gamepads = detect_gamepads();
    let selected_gamepad = ui.state.borrow().gamepad_id.clone();
    let current_gamepad = host_gamepads
        .iter()
        .find(|gamepad| gamepad.id == selected_gamepad)
        .or_else(|| host_gamepads.first());
    let selected_gamepad_id = Rc::new(RefCell::new(
        current_gamepad
            .map(|gamepad| gamepad.id.clone())
            .unwrap_or_default(),
    ));
    let popover = gtk::Popover::new();
    popover.set_has_arrow(true);
    popover.set_position(gtk::PositionType::Bottom);
    popover.set_parent(&ui.header.gamepad_button);
    let content = widgets::vbox(6);
    content.set_margin_top(8);
    content.set_margin_bottom(8);
    content.set_margin_start(8);
    content.set_margin_end(8);
    content.set_size_request(300, -1);
    let popover_header = widgets::hbox(6);
    let title = widgets::label_with_class("Gamepad", "section-title");
    popover_header.append(&title);
    let badge = widgets::label_with_class(
        if host_gamepads.is_empty() {
            "Off"
        } else {
            "Active"
        },
        "gamepad-status-badge",
    );
    popover_header.append(&badge);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    popover_header.append(&spacer);
    let scan_button = widgets::icon_only_button("view-refresh-symbolic", "Scan controllers");
    popover_header.append(&scan_button);
    content.append(&popover_header);
    let gamepad_list = gtk::ListBox::new();
    gamepad_list.set_selection_mode(gtk::SelectionMode::Single);
    gamepad_list.add_css_class("gamepad-list");
    for (index, gamepad) in host_gamepads.iter().enumerate() {
        let row = gtk::ListBoxRow::new();
        row.add_css_class("device-row");
        row.set_activatable(true);
        let content = widgets::hbox(7);
        content.set_margin_top(3);
        content.set_margin_bottom(3);
        content.set_margin_start(7);
        content.set_margin_end(7);
        content.append(&widgets::image("input-gaming-symbolic", 16));
        let labels = widgets::vbox(1);
        labels.set_hexpand(true);
        labels.append(&widgets::label_with_class(
            &gamepad.name,
            "device-status-row-name",
        ));
        labels.append(&widgets::label_with_class(
            &gamepad.connection,
            "mono-small dim-label",
        ));
        content.append(&labels);
        content.append(&widgets::label_with_class(
            &format!("#{}", index),
            "gamepad-index",
        ));
        row.set_child(Some(&content));
        gamepad_list.append(&row);
    }
    if host_gamepads.is_empty() {
        let empty =
            widgets::label_with_class("No gamepads detected by the system", "mono-small dim-label");
        empty.set_margin_top(8);
        empty.set_margin_bottom(8);
        gamepad_list.append(&empty);
    }
    let selected_id = selected_gamepad_id.clone();
    let gamepads_for_row = host_gamepads.clone();
    gamepad_list.connect_row_selected(move |_, row| {
        if let Some(gamepad) = row.and_then(|row| gamepads_for_row.get(row.index() as usize)) {
            *selected_id.borrow_mut() = gamepad.id.clone();
        }
    });
    if let Some(index) = host_gamepads
        .iter()
        .position(|gamepad| gamepad.id == *selected_gamepad_id.borrow())
    {
        gamepad_list.select_row(gamepad_list.row_at_index(index as i32).as_ref());
    }
    content.append(&gamepad_list);
    let mode = widgets::hbox(4);
    let uhid = gtk::ToggleButton::with_label("UHID");
    let aoa = gtk::ToggleButton::with_label("AOA");
    uhid.set_group(Some(&aoa));
    uhid.set_active(ui.state.borrow().gamepad_mode != "aoa");
    aoa.set_active(ui.state.borrow().gamepad_mode == "aoa");
    aoa.set_sensitive(usb_connected);
    mode.append(&uhid);
    mode.append(&aoa);
    content.append(&mode);
    let action_row = widgets::hbox(6);
    let mapping = gtk::Button::new();
    mapping.add_css_class("gamepad-mapping-button");
    mapping.set_sensitive(false);
    let mapping_content = widgets::hbox(5);
    mapping_content.append(&widgets::label("Keymapper"));
    mapping_content.append(&widgets::label_with_class("SOON", "gamepad-soon-badge"));
    mapping.set_child(Some(&mapping_content));
    let apply = gtk::Button::with_label("Apply");
    apply.add_css_class("suggested-action");
    apply.set_hexpand(true);
    action_row.append(&mapping);
    action_row.append(&apply);
    content.append(&action_row);
    popover.set_child(Some(&content));
    let popover_to_refresh = popover.clone();
    scan_button.connect_clicked(move |_| {
        popover_to_refresh.popdown();
        popover_to_refresh.popup();
    });
    let state = ui.state.clone();
    let ui = ui.clone();
    let popover_to_close = popover.clone();
    apply.connect_clicked(move |_| {
        let selected_mode = if aoa.is_active() { "aoa" } else { "uhid" };
        let mut state = state.borrow_mut();
        state.gamepad = true;
        state.gamepad_mode = selected_mode.to_owned();
        state.gamepad_id = selected_gamepad_id.borrow().clone();
        drop(state);
        refresh_cli(&ui);
        schedule_save(&ui);
        popover_to_close.popdown();
    });
    popover.popup();
}

fn wire_footer(ui: &Rc<AppUi>) {
    {
        let ui = ui.clone();
        ui.footer.cast_button.clone().connect_clicked(move |_| {
            toggle_session(&ui);
        });
    }

    {
        let ui = ui.clone();
        ui.footer.copy_button.clone().connect_clicked(move |_| {
            copy_cli(&ui);
        });
    }

    {
        let ui = ui.clone();
        ui.footer.log_toggle.clone().connect_clicked(move |_| {
            let visible = !ui.footer.log_visible();
            ui.footer.set_log_visible(visible);
            if visible {
                ui.footer.log_view.scroll_to_end();
                if let Some(id) = ui.log_auto_close.borrow_mut().take() {
                    id.remove();
                }
                let weak = Rc::downgrade(&ui);
                let id = glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
                    let Some(ui) = weak.upgrade() else {
                        return glib::ControlFlow::Break;
                    };
                    let remaining = ui
                        .footer
                        .log_view
                        .auto_close_label
                        .text()
                        .strip_prefix("Auto-close in ")
                        .and_then(|text| text.strip_suffix('s'))
                        .and_then(|text| text.parse::<u32>().ok())
                        .unwrap_or(10);
                    if remaining <= 1 {
                        ui.footer.set_auto_close_text("", false);
                        ui.footer.set_log_visible(false);
                        *ui.log_auto_close.borrow_mut() = None;
                        glib::ControlFlow::Break
                    } else {
                        ui.footer.set_auto_close_text(
                            &format!("Auto-close in {}s", remaining - 1),
                            true,
                        );
                        glib::ControlFlow::Continue
                    }
                });
                *ui.log_auto_close.borrow_mut() = Some(id);
                ui.footer.set_auto_close_text("Auto-close in 10s", true);
            } else {
                if let Some(id) = ui.log_auto_close.borrow_mut().take() {
                    id.remove();
                }
                ui.footer.set_auto_close_text("", false);
            }
        });
    }

    {
        let ui = ui.clone();
        ui.footer
            .log_view
            .clear_button
            .clone()
            .connect_clicked(move |_| {
                ui.footer.log_view.clear();
                ui.footer.set_auto_close_text("", false);
            });
    }

    {
        let ui = ui.clone();
        ui.footer
            .log_view
            .close_button
            .clone()
            .connect_clicked(move |_| {
                if let Some(id) = ui.log_auto_close.borrow_mut().take() {
                    id.remove();
                }
                ui.footer.set_auto_close_text("", false);
                ui.footer.set_log_visible(false);
            });
    }
}

fn add_shortcut_action<F>(
    ui: &Rc<AppUi>,
    application: &adw::Application,
    name: &str,
    accel: &str,
    action: F,
) where
    F: Fn(&Rc<AppUi>) + 'static,
{
    let simple = gio::SimpleAction::new(name, None);
    let ui_clone = ui.clone();
    simple.connect_activate(move |_, _| action(&ui_clone));
    ui.window.add_action(&simple);
    application.set_accels_for_action(&format!("win.{name}"), &[accel]);
}

fn wire_shortcuts(ui: &Rc<AppUi>, application: &adw::Application) {
    // Shortcut order: F · H · B · S · P · R · V · O.
    connect_tool_button(ui, 0, toggle_window_fullscreen);
    connect_tool_button(ui, 1, |ui| send_key(ui, 3, "Home"));
    connect_tool_button(ui, 2, |ui| send_key(ui, 4, "Back"));
    connect_tool_button(ui, 3, |ui| send_key(ui, 187, "Recents"));
    connect_tool_button(ui, 4, |ui| send_key(ui, 26, "Power"));
    connect_tool_button(ui, 5, send_rotate);
    connect_tool_button(ui, 6, |ui| send_key(ui, 279, "Paste"));
    connect_tool_button(ui, 7, send_screen_off);
    add_shortcut_action(ui, application, "fullscreen", "<Alt>f", |ui| {
        toggle_window_fullscreen(ui)
    });
    add_shortcut_action(ui, application, "home", "<Alt>h", |ui| {
        send_key(ui, 3, "Home")
    });
    add_shortcut_action(ui, application, "back", "<Alt>b", |ui| {
        send_key(ui, 4, "Back")
    });
    add_shortcut_action(ui, application, "recents", "<Alt>s", |ui| {
        send_key(ui, 187, "Recents")
    });
    add_shortcut_action(ui, application, "power", "<Alt>p", |ui| {
        send_key(ui, 26, "Power")
    });
    add_shortcut_action(ui, application, "rotate", "<Alt>r", send_rotate);
    add_shortcut_action(ui, application, "paste", "<Alt>v", |ui| {
        send_key(ui, 279, "Paste")
    });
    add_shortcut_action(ui, application, "screen-off", "<Alt>o", send_screen_off);
    add_shortcut_action(ui, application, "cast", "<Alt>Return", |ui| {
        toggle_session(ui)
    });
    add_shortcut_action(ui, application, "toggle-log", "<Alt>l", |ui| {
        let visible = !ui.footer.log_visible();
        ui.footer.set_log_visible(visible);
    });
}

fn connect_tool_button<F>(ui: &Rc<AppUi>, index: usize, action: F)
where
    F: Fn(&Rc<AppUi>) + 'static,
{
    if let Some(button) = ui.capture.shortcut_buttons.get(index) {
        let ui = ui.clone();
        button.connect_clicked(move |_| {
            action(&ui);
            ui.header.tools_button.popdown();
        });
    }
}

/// Toggle fullscreen for the Castdroid window itself (the scrcpy window is a
/// separate process, so its MOD+f shortcut cannot be forwarded from here).
fn toggle_window_fullscreen(ui: &Rc<AppUi>) {
    if ui.window.is_fullscreen() {
        ui.window.unfullscreen();
    } else {
        ui.window.fullscreen();
    }
}

fn wire_window(ui: &Rc<AppUi>) {
    {
        let ui = ui.clone();
        ui.window.clone().connect_close_request(move |_| {
            if let Some(session) = ui.session.borrow().as_ref() {
                session.stop(ui.tx.clone());
            }
            save_now(&ui);
            glib::Propagation::Proceed
        });
    }

    let ui = ui.clone();
    glib::timeout_add_seconds_local(15, move || {
        if ui.window.is_visible() && !ui.scanning.get() {
            start_scan(&ui, false);
        }
        glib::ControlFlow::Continue
    });
}

fn start_event_loop(ui: &Rc<AppUi>, rx: async_channel::Receiver<BackendEvent>) {
    let ui = ui.clone();
    glib::spawn_future_local(async move {
        while let Ok(event) = rx.recv().await {
            handle_event(&ui, event);
        }
    });
}

fn startup(ui: &Rc<AppUi>) {
    let session_type = std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".to_owned());
    ui.log(
        LogLevel::Info,
        &format!("[castdroid] ready • Debian 13 Trixie ({session_type})"),
    );
    ui.log(
        LogLevel::Stat,
        &format!("[castdroid] config: {}", ui.config_path.display()),
    );
    ui.log(
        LogLevel::Stat,
        "[castdroid] shortcuts: Alt+F/H/B/S/P/R/V/O · theme follows system",
    );
    detect_gamepad(ui);

    let (adb_path, scrcpy_path) = {
        let paths = ui.state.borrow();
        (paths.adb_path.clone(), paths.scrcpy_path.clone())
    };
    std::env::set_var("CASTDROID_ADB_PATH", adb_path.trim());
    std::env::set_var("CASTDROID_SCRCPY_PATH", scrcpy_path.trim());
    adb::probe_tools_with_paths(adb_path, scrcpy_path, ui.tx.clone());
    start_scan(ui, true);
    update_camera_model(ui);
    refresh_cli(ui);
    sync_shortcuts(ui);
}

fn detect_gamepad(ui: &AppUi) {
    if let Some(gamepad) = detect_gamepads().first() {
        let name = &gamepad.name;
        ui.header.gamepad_button.set_tooltip_text(Some(&format!(
            "Gamepad: {name} ({}) — click to configure",
            gamepad.connection
        )));
        ui.header.gamepad_button.add_css_class("gamepad-detected");
    } else {
        ui.header
            .gamepad_button
            .set_tooltip_text(Some("No gamepad detected — click to configure"));
        ui.header
            .gamepad_button
            .remove_css_class("gamepad-detected");
    }
}

#[derive(Clone, Debug)]
struct HostGamepad {
    id: String,
    name: String,
    connection: String,
}

fn detect_gamepads() -> Vec<HostGamepad> {
    let Ok(devices) = std::fs::read_to_string("/proc/bus/input/devices") else {
        return Vec::new();
    };
    devices
        .split("\n\n")
        .filter_map(|block| {
            let lower = block.to_ascii_lowercase();
            if ![
                "gamepad",
                "controller",
                "joystick",
                "xbox",
                "playstation",
                "dualshock",
                "dualsense",
                "8bitdo",
            ]
            .iter()
            .any(|needle| lower.contains(needle))
            {
                return None;
            }
            let name = block
                .lines()
                .find(|line| line.starts_with("N: Name="))
                .and_then(|line| line.split_once('"'))
                .and_then(|(_, tail)| tail.split_once('"').map(|(name, _)| name.to_owned()))?;
            let id = block
                .lines()
                .find(|line| line.contains("Handlers=") && line.contains("js"))
                .and_then(|line| line.split("js").nth(1))
                .and_then(|suffix| suffix.split_whitespace().next())
                .map(|number| format!("{name}#js{number}"))
                .or_else(|| {
                    block
                        .lines()
                        .find(|line| line.contains("Handlers="))
                        .and_then(|line| line.split("event").nth(1))
                        .and_then(|suffix| suffix.split_whitespace().next())
                        .map(|number| format!("{name}#event{number}"))
                })
                .unwrap_or_else(|| name.clone());
            Some(HostGamepad {
                id,
                connection: gamepad_connection_type(&name).to_owned(),
                name,
            })
        })
        .collect()
}

fn gamepad_connection_type(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("wireless")
        || lower.contains("bluetooth")
        || lower.contains("dualshock")
        || lower.contains("dualsense")
        || lower.contains("8bitdo")
    {
        "Bluetooth/Wireless"
    } else {
        "Wired"
    }
}

fn start_scan(ui: &Rc<AppUi>, announce: bool) {
    if ui.scanning.replace(true) {
        return;
    }
    ui.header.scan_button.set_sensitive(false);
    if announce {
        ui.log(LogLevel::Info, "[adb] scanning devices…");
    }
    adb::scan_devices(ui.tx.clone());
}

fn toggle_session(ui: &Rc<AppUi>) {
    if ui.session.borrow().is_some() {
        if ui.stopping.replace(true) {
            return;
        }
        ui.footer.cast_button.set_sensitive(false);
        ui.footer.cast_label.set_text("Stopping…");
        if let Some(session) = ui.session.borrow().as_ref() {
            session.stop(ui.tx.clone());
        }
        return;
    }

    ui.footer.set_log_visible(true);
    ui.footer.log_view.scroll_to_end();

    let Some(device) = ui.current_device() else {
        ui.toast("Select a device first");
        ui.log(LogLevel::Error, "[castdroid] no ADB device selected");
        return;
    };
    if !device.usable() {
        ui.toast(&format!("Device is {}", device.state));
        return;
    }
    if ui.scrcpy_available.get() == Some(false) {
        ui.toast("scrcpy is not installed");
        ui.log(
            LogLevel::Error,
            "[castdroid] scrcpy not found — use Install Latest in the warning banner",
        );
        return;
    }

    let needs_auto_path = {
        let state = ui.state.borrow();
        state.record && state.record_auto_name
    };
    if needs_auto_path {
        if let Err(error) = set_default_record_path(ui) {
            ui.log(
                LogLevel::Error,
                &format!("[record] Could not prepare recording path: {error}"),
            );
            ui.toast("Could not prepare recording path");
            return;
        }
    }

    let spec = {
        let state = ui.state.borrow();
        build_scrcpy_command_with_program(
            &state,
            Some(&device.serial),
            crate::scrcpy_install::program_for(&state.scrcpy_path),
        )
    };

    match session::start_session(spec, ui.tx.clone()) {
        Ok(handle) => {
            ui.log(
                LogLevel::Success,
                &format!("[castdroid] scrcpy started (pid {})", handle.pid()),
            );
            *ui.session.borrow_mut() = Some(handle);
            ui.footer.set_running(true);
            ui.header.set_engine_running(true);
            ui.footer.cast_button.set_sensitive(true);
            ui.toast(&format!(
                "{} mode · casting to {}",
                ui.state.borrow().source.label(),
                device.display_name()
            ));
        }
        Err(err) => {
            ui.log(LogLevel::Error, &err);
            ui.toast("Could not start scrcpy");
        }
    }
}

fn default_recording_directory() -> Result<PathBuf, String> {
    let home =
        std::env::var_os("HOME").ok_or_else(|| "HOME directory is unavailable".to_owned())?;
    Ok(PathBuf::from(home).join("videos").join("droidcast"))
}

fn set_default_record_path(ui: &Rc<AppUi>) -> Result<(), String> {
    let directory = default_recording_directory()?;
    let path =
        recording::unique_recording_path(&directory).map_err(|error| format!("{error:#}"))?;
    let path = contract_home(&path.to_string_lossy());
    {
        let mut state = ui.state.borrow_mut();
        state.record_path = path.clone();
        state.record_auto_name = true;
    }
    let was_updating = ui.updating.replace(true);
    ui.behavior.record_entry.set_text(&path);
    ui.updating.set(was_updating);
    refresh_cli(ui);
    Ok(())
}

fn send_key(ui: &Rc<AppUi>, code: u32, label: &str) {
    let Some(device) = usable_device(ui) else {
        return;
    };
    adb::key_event(device.serial, code, label.to_owned(), ui.tx.clone());
}

fn send_rotate(ui: &Rc<AppUi>) {
    let Some(device) = usable_device(ui) else {
        return;
    };
    let next = (ui.rotation_step.get() + 1) % 4;
    ui.rotation_step.set(next);
    adb::rotate(device.serial, next, ui.tx.clone());
}

fn send_screen_off(ui: &Rc<AppUi>) {
    let Some(device) = usable_device(ui) else {
        return;
    };
    adb::screen_off(device.serial, ui.tx.clone());
}

fn usable_device(ui: &Rc<AppUi>) -> Option<Device> {
    match ui.current_device() {
        Some(device) if device.usable() => Some(device),
        Some(device) => {
            ui.toast(&format!("Device is {}", device.state));
            None
        }
        None => {
            ui.toast("Select a device first");
            None
        }
    }
}

fn copy_cli(ui: &Rc<AppUi>) {
    let text = ui.footer.cli_label.text().to_string();
    if let Some(display) = gdk::Display::default() {
        display.clipboard().set_text(&text);
        ui.toast("CLI copied");
    }
}

fn push_path(ui: &Rc<AppUi>, path: PathBuf) {
    let Some(device) = usable_device(ui) else {
        return;
    };
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    ui.log(LogLevel::Info, &format!("[castdroid] transferring {name}…"));
    adb::push_or_install(
        device.serial,
        path.to_string_lossy().into_owned(),
        ui.tx.clone(),
    );
}

fn sync_source(ui: &AppUi) {
    let source = ui.state.borrow().source;
    for (mode, widget) in &ui.capture.mode_boxes {
        widget.set_visible(*mode == source);
    }
    ui.capture
        .res_pill
        .set_sensitive(source != CaptureSource::Desktop);
}

fn refresh_cli(ui: &Rc<AppUi>) {
    let (cli, source) = {
        let state = ui.state.borrow();
        (
            build_scrcpy_command_with_program(
                &state,
                state.selected_device.as_deref(),
                crate::scrcpy_install::program_for(&state.scrcpy_path),
            )
            .command_line(),
            state.source,
        )
    };
    ui.footer.set_cli(&cli);
    ui.capture
        .res_pill
        .set_sensitive(source != CaptureSource::Desktop);
    schedule_save(ui);
}

fn sync_shortcuts(ui: &AppUi) {
    let enabled = ui
        .current_device()
        .map(|device| device.usable())
        .unwrap_or(false);
    for button in &ui.capture.shortcut_buttons {
        button.set_sensitive(enabled);
    }
}

fn select_device(ui: &Rc<AppUi>, serial: &str) {
    let Some(device) = ui
        .devices
        .borrow()
        .iter()
        .find(|device| device.serial == serial)
        .cloned()
    else {
        return;
    };

    ui.state.borrow_mut().selected_device = Some(serial.to_owned());
    update_device_button(ui);
    render_device_list(ui);
    refresh_cli(ui);
    sync_shortcuts(ui);
    schedule_save(ui);
    ensure_desktop_apps(ui, false);

    if device.usable() && device.battery.is_none() {
        adb::fetch_device_info(device.serial.clone(), ui.tx.clone());
    }
    if !device.usable() {
        ui.toast(&format!("Device is {}", device.state));
    }
}

fn sync_device_selection(ui: &AppUi) {
    let devices = ui.devices.borrow();
    let mut state = ui.state.borrow_mut();
    let selected_exists = state
        .selected_device
        .as_ref()
        .map(|serial| devices.iter().any(|device| &device.serial == serial))
        .unwrap_or(false);
    if !selected_exists {
        state.selected_device = devices
            .iter()
            .find(|device| device.usable())
            .or_else(|| devices.first())
            .map(|device| device.serial.clone());
    }
}

fn update_device_button(ui: &AppUi) {
    let selected = ui.current_device();
    match selected {
        Some(device) => {
            ui.header.device_name.set_text(&device.display_name());
            ui.header
                .device_icon
                .set_icon_name(Some(if device.wireless {
                    "network-wireless-symbolic"
                } else {
                    "drive-harddisk-usb-symbolic"
                }));
            ui.header.device_icon.remove_css_class("status-error");
            ui.header.device_icon.remove_css_class("status-warning");
            if !device.usable() {
                ui.header.device_icon.add_css_class("status-warning");
            }

            if let Some(level) = device.battery {
                ui.header.device_battery_box.set_visible(true);
                ui.header
                    .device_battery_icon
                    .set_icon_name(Some(adb::battery_icon(Some(level))));
                ui.header
                    .device_battery_label
                    .set_text(&format!("{level}%"));
            } else {
                ui.header.device_battery_box.set_visible(false);
            }

            ui.header.device_button.set_tooltip_text(Some(&format!(
                "{} • {} • {}",
                device.serial,
                device.state,
                if device.wireless { "TCP/IP" } else { "USB" }
            )));
        }
        None => {
            ui.header.device_name.set_text("No Device");
            ui.header
                .device_icon
                .set_icon_name(Some("computer-fail-symbolic"));
            ui.header.device_icon.add_css_class("status-error");
            ui.header.device_icon.remove_css_class("status-warning");
            ui.header.device_battery_box.set_visible(false);
            ui.header
                .device_button
                .set_tooltip_text(Some("No ADB device connected"));
        }
    }

    update_device_status(ui);
}

fn set_resource_usage(
    bar: &gtk::LevelBar,
    label: &gtk::Label,
    total_kb: Option<u64>,
    available_kb: Option<u64>,
) {
    let Some((total, available)) = total_kb
        .zip(available_kb)
        .filter(|(total, available)| *total > 0 && available <= total)
    else {
        bar.set_value(0.0);
        label.set_text("—");
        return;
    };

    let used = total - available;
    bar.set_value(used as f64 / total as f64 * 100.0);
    label.set_text(&format!("{} / {}", format_kib(used), format_kib(total)));
}

fn format_kib(kib: u64) -> String {
    const KIB_PER_GIB: u64 = 1024 * 1024;
    if kib >= KIB_PER_GIB {
        format!("{:.1} GB", kib as f64 / KIB_PER_GIB as f64)
    } else {
        format!("{:.0} MB", kib as f64 / 1024.0)
    }
}

/// Fill the left-column status card with device resources and hardware details.
fn update_device_status(ui: &AppUi) {
    let selected = ui.current_device();
    let devices = ui.devices.borrow().clone();

    match selected {
        Some(device) => {
            ui.capture
                .status_icon
                .set_icon_name(Some(if device.wireless {
                    "network-wireless-symbolic"
                } else {
                    "drive-harddisk-usb-symbolic"
                }));
            ui.capture.status_icon.remove_css_class("status-error");
            ui.capture.status_icon.remove_css_class("status-warning");
            if !device.usable() {
                ui.capture.status_icon.add_css_class("status-warning");
            }

            ui.capture.status_title.set_text(&device.display_name());
            ui.capture.status_serial.set_text(&device.serial);
            set_resource_usage(
                &ui.capture.status_ram_bar,
                &ui.capture.status_ram_label,
                device.ram_total_kb,
                device.ram_available_kb,
            );
            set_resource_usage(
                &ui.capture.status_storage_bar,
                &ui.capture.status_storage_label,
                device.storage_total_kb,
                device.storage_available_kb,
            );

            ui.capture.update_hardware_status(
                device.chipset.as_deref(),
                device.resolution.as_deref(),
                device.battery_temperature_tenths_c,
                device.android.as_deref(),
            );
        }
        None => {
            ui.capture
                .status_icon
                .set_icon_name(Some("computer-fail-symbolic"));
            ui.capture.status_icon.add_css_class("status-warning");
            ui.capture.status_title.set_text("No ADB device");
            ui.capture
                .status_serial
                .set_text("Enable USB debugging or connect over Wireless ADB");
            ui.capture.status_ram_bar.set_value(0.0);
            ui.capture.status_ram_label.set_text("—");
            ui.capture.status_storage_bar.set_value(0.0);
            ui.capture.status_storage_label.set_text("—");
            ui.capture.update_hardware_status(None, None, None, None);
        }
    }

    // Compact multi-device list under the status block.
    while let Some(child) = ui.capture.status_devices.first_child() {
        ui.capture.status_devices.remove(&child);
    }
    if devices.len() > 1 {
        let selected_serial = ui.state.borrow().selected_device.clone();
        for device in &devices {
            let row = widgets::hbox(6);
            row.add_css_class("device-status-row");
            if selected_serial.as_deref() == Some(device.serial.as_str()) {
                row.add_css_class("selected");
            }
            row.append(&widgets::image(
                if device.wireless {
                    "network-wireless-symbolic"
                } else {
                    "drive-harddisk-usb-symbolic"
                },
                12,
            ));
            let name = widgets::label_with_class(&device.display_name(), "device-status-row-name");
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name.set_hexpand(true);
            row.append(&name);
            row.append(&widgets::label_with_class(
                &device
                    .battery
                    .map(|level| format!("{level}%"))
                    .unwrap_or_else(|| device.state.clone()),
                "mono-small dim-label",
            ));
            ui.capture.status_devices.append(&row);
        }
    }
}

fn render_device_list(ui: &AppUi) {
    ui.header.device_list.remove_all();
    let devices = ui.devices.borrow().clone();
    let selected = ui.state.borrow().selected_device.clone();

    for device in devices
        .iter()
        .filter(|device| device.wireless == ui.device_filter_wireless.get())
    {
        let row = gtk::ListBoxRow::new();
        row.set_activatable(device.usable());
        row.set_sensitive(device.usable());
        row.add_css_class("device-row");
        if selected.as_deref() == Some(device.serial.as_str()) {
            row.add_css_class("selected");
        }

        let content = widgets::hbox(8);
        content.set_margin_top(2);
        content.set_margin_bottom(2);

        let icon = widgets::image(
            if device.wireless {
                "network-wireless-symbolic"
            } else {
                "drive-harddisk-usb-symbolic"
            },
            15,
        );
        if !device.usable() {
            icon.add_css_class("status-warning");
        }
        content.append(&icon);

        let text = widgets::vbox(0);
        text.set_hexpand(true);
        text.append(&widgets::label_with_class(
            &device.display_name(),
            "device-name",
        ));
        text.append(&widgets::label_with_class(&device.serial, "device-serial"));
        content.append(&text);

        if let Some(level) = device.battery {
            let battery = widgets::hbox(2);
            battery.append(&widgets::image(adb::battery_icon(Some(level)), 13));
            battery.append(&widgets::label_with_class(
                &format!("{level}%"),
                "battery-label",
            ));
            content.append(&battery);
        } else if !device.usable() {
            content.append(&widgets::label_with_class(
                &device.state,
                "mono-small status-warning",
            ));
        }

        if selected.as_deref() == Some(device.serial.as_str()) {
            let check = widgets::image("object-select-symbolic", 14);
            check.add_css_class("accent-fg");
            content.append(&check);
        }

        row.set_child(Some(&content));
        ui.header.device_list.append(&row);
    }

    ui.header
        .device_stack
        .set_visible_child_name(if devices.is_empty() { "empty" } else { "list" });
}

fn update_camera_model(ui: &AppUi) {
    let (labels, ids) = {
        let cameras = ui.cameras.borrow();
        (
            cameras
                .iter()
                .map(|lens| lens.label.clone())
                .collect::<Vec<_>>(),
            cameras
                .iter()
                .map(|lens| lens.id.clone())
                .collect::<Vec<_>>(),
        )
    };
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let model = gtk::StringList::new(&labels);
    ui.capture.camera_dropdown.set_model(Some(&model));
    let camera_id = ui.state.borrow().camera_id.clone();
    let selected = ids.iter().position(|id| id == &camera_id).unwrap_or(0) as u32;
    let was_updating = ui.updating.replace(true);
    ui.capture.camera_dropdown.set_selected(selected);
    ui.updating.set(was_updating);
}

fn set_desktop_app_model(ui: &AppUi, labels: &[String], selected: u32) {
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let model = gtk::StringList::new(&labels);
    ui.updating.set(true);
    ui.capture.desktop_app_dropdown.set_model(Some(&model));
    ui.capture.desktop_app_dropdown.set_selected(selected);
    ui.updating.set(false);
}

fn ensure_desktop_apps(ui: &Rc<AppUi>, force: bool) {
    if ui.state.borrow().source != CaptureSource::Desktop {
        return;
    }

    let Some(device) = ui.current_device() else {
        ui.desktop_apps_request_id
            .set(ui.desktop_apps_request_id.get().wrapping_add(1));
        *ui.desktop_apps_serial.borrow_mut() = None;
        ui.capture.desktop_apps.borrow_mut().clear();
        set_desktop_app_model(ui, &["Desktop Home".to_owned()], 0);
        ui.capture.desktop_app_dropdown.set_sensitive(false);
        ui.capture.desktop_app_refresh.set_sensitive(true);
        return;
    };

    if !device.usable() {
        ui.desktop_apps_request_id
            .set(ui.desktop_apps_request_id.get().wrapping_add(1));
        *ui.desktop_apps_serial.borrow_mut() = None;
        ui.capture.desktop_apps.borrow_mut().clear();
        set_desktop_app_model(ui, &["Desktop Home".to_owned()], 0);
        ui.capture.desktop_app_dropdown.set_sensitive(false);
        ui.capture.desktop_app_refresh.set_sensitive(true);
        return;
    }

    if !force && ui.desktop_apps_serial.borrow().as_deref() == Some(device.serial.as_str()) {
        return;
    }

    let request_id = ui.desktop_apps_request_id.get().wrapping_add(1);
    ui.desktop_apps_request_id.set(request_id);
    *ui.desktop_apps_serial.borrow_mut() = Some(device.serial.clone());
    ui.capture.desktop_apps.borrow_mut().clear();
    set_desktop_app_model(ui, &["Loading apps…".to_owned()], 0);
    ui.capture.desktop_app_dropdown.set_sensitive(false);
    ui.capture.desktop_app_refresh.set_sensitive(false);
    adb::list_apps(device.serial, request_id, ui.tx.clone());
}

fn handle_desktop_apps(
    ui: &Rc<AppUi>,
    serial: String,
    request_id: u64,
    result: Result<Vec<DeviceApp>, String>,
) {
    if request_id != ui.desktop_apps_request_id.get()
        || ui
            .current_device()
            .as_ref()
            .map(|device| device.serial.as_str())
            != Some(serial.as_str())
    {
        return;
    }

    ui.capture.desktop_app_refresh.set_sensitive(true);
    match result {
        Ok(mut apps) => {
            apps.sort_by(|left, right| {
                left.system
                    .cmp(&right.system)
                    .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                    .then_with(|| left.package.cmp(&right.package))
            });
            let selected_package = ui.state.borrow().desktop_app.clone();
            let selected = apps
                .iter()
                .position(|app| app.package == selected_package)
                .map(|index| index as u32 + 1)
                .unwrap_or(0);
            let selection_changed = !selected_package.is_empty() && selected == 0;
            if selection_changed {
                ui.state.borrow_mut().desktop_app.clear();
            }

            let mut labels = vec!["Desktop Home".to_owned()];
            labels.extend(apps.iter().map(|app| app.name.clone()));
            set_desktop_app_model(ui, &labels, selected);
            let app_count = apps.len();
            *ui.capture.desktop_apps.borrow_mut() = apps;
            ui.capture.desktop_app_dropdown.set_sensitive(true);

            if app_count == 0 {
                ui.log(LogLevel::Warn, "[scrcpy] no launchable apps found");
                ui.toast("No launchable apps found");
            } else {
                ui.log(
                    LogLevel::Info,
                    &format!("[scrcpy] {app_count} launchable app(s) found"),
                );
            }
            if selection_changed {
                refresh_cli(ui);
            }
        }
        Err(error) => {
            ui.capture.desktop_apps.borrow_mut().clear();
            ui.state.borrow_mut().desktop_app.clear();
            set_desktop_app_model(ui, &["Desktop Home".to_owned()], 0);
            ui.capture.desktop_app_dropdown.set_sensitive(false);
            ui.log(LogLevel::Error, &format!("[scrcpy] {error}"));
            ui.toast("Could not load installed apps");
            refresh_cli(ui);
        }
    }
}

fn handle_event(ui: &Rc<AppUi>, event: BackendEvent) {
    match event {
        BackendEvent::Log { level, text } => ui.log(level, &text),
        BackendEvent::Devices(devices) => handle_devices(ui, devices),
        BackendEvent::DeviceInfo {
            serial,
            model,
            android,
            resolution,
            battery,
            battery_temperature_tenths_c,
            ram_total_kb,
            ram_available_kb,
            storage_total_kb,
            storage_available_kb,
            chipset,
        } => {
            let mut renamed = false;
            if let Some(device) = ui
                .devices
                .borrow_mut()
                .iter_mut()
                .find(|device| device.serial == serial)
            {
                if let Some(model) = model.filter(|model| !model.trim().is_empty()) {
                    if device.model != model {
                        device.model = model;
                        renamed = true;
                    }
                }
                if android.is_some() {
                    device.android = android;
                }
                if resolution.is_some() {
                    device.resolution = resolution;
                }
                if battery.is_some() {
                    device.battery = battery;
                }
                device.battery_temperature_tenths_c = battery_temperature_tenths_c;
                device.ram_total_kb = ram_total_kb;
                device.ram_available_kb = ram_available_kb;
                device.storage_total_kb = storage_total_kb;
                device.storage_available_kb = storage_available_kb;
                device.chipset = chipset;
            }
            if renamed {
                if let Some(device) = ui.current_device() {
                    ui.log(
                        LogLevel::Stat,
                        &format!(
                            "[device] {} • {}",
                            device.display_name(),
                            if device.wireless { "TCP/IP" } else { "USB" }
                        ),
                    );
                }
            }
            update_device_button(ui);
            render_device_list(ui);
        }
        BackendEvent::Cameras(cameras) => {
            ui.capture.camera_refresh.set_sensitive(true);
            if cameras.is_empty() {
                ui.toast("No cameras reported");
            } else {
                ui.toast(&format!("{} camera(s) found", cameras.len()));
                *ui.cameras.borrow_mut() = cameras;
                update_camera_model(ui);
            }
        }
        BackendEvent::Apps {
            serial,
            request_id,
            result,
        } => handle_desktop_apps(ui, serial, request_id, result),
        BackendEvent::Tools {
            adb_version,
            scrcpy_version,
        } => handle_tools(ui, adb_version, scrcpy_version),
        BackendEvent::ScrcpyInstallComplete(result) => {
            ui.scrcpy_installing.set(false);
            ui.scrcpy_install_button.set_sensitive(true);
            ui.scrcpy_install_button.set_label("Install Latest");
            ui.header.scrcpy_manage_button.set_sensitive(true);
            ui.header
                .scrcpy_manage_button
                .set_label("Install / Update scrcpy");
            match result {
                Ok(version) => {
                    ui.log(
                        LogLevel::Success,
                        &format!("[scrcpy] {version} installed for this user"),
                    );
                    ui.toast(&format!("scrcpy {version} installed"));
                    let paths = ui.state.borrow();
                    adb::probe_tools_with_paths(
                        paths.adb_path.clone(),
                        paths.scrcpy_path.clone(),
                        ui.tx.clone(),
                    );
                }
                Err(error) => {
                    ui.log(
                        LogLevel::Error,
                        &format!("[scrcpy] installation failed: {error}"),
                    );
                    ui.toast("scrcpy installation failed");
                    show_warning(ui, &format!("scrcpy installation failed: {error}"));
                }
            }
        }
        BackendEvent::ScrcpyUninstallComplete(result) => match result {
            Ok(()) => {
                ui.toast("Managed scrcpy uninstalled");
                let paths = ui.state.borrow();
                adb::probe_tools_with_paths(
                    paths.adb_path.clone(),
                    paths.scrcpy_path.clone(),
                    ui.tx.clone(),
                );
            }
            Err(error) => {
                ui.log(
                    LogLevel::Error,
                    &format!("[scrcpy] uninstall failed: {error}"),
                );
                ui.toast("scrcpy uninstall failed");
            }
        },
        BackendEvent::AdbInstallComplete(result) => match result {
            Ok(path) => {
                ui.state.borrow_mut().adb_path = path;
                schedule_save(ui);
                ui.toast("ADB Platform-Tools installed");
                let paths = ui.state.borrow();
                adb::probe_tools_with_paths(
                    paths.adb_path.clone(),
                    paths.scrcpy_path.clone(),
                    ui.tx.clone(),
                );
            }
            Err(error) => {
                ui.log(
                    LogLevel::Error,
                    &format!("[adb] installation failed: {error}"),
                );
                ui.toast("ADB installation failed");
            }
        },
        BackendEvent::AdbUninstallComplete(result) => match result {
            Ok(()) => {
                ui.toast("Managed ADB uninstalled");
                let paths = ui.state.borrow();
                adb::probe_tools_with_paths(
                    paths.adb_path.clone(),
                    paths.scrcpy_path.clone(),
                    ui.tx.clone(),
                );
            }
            Err(error) => {
                ui.log(LogLevel::Error, &format!("[adb] uninstall failed: {error}"));
                ui.toast("ADB uninstall failed");
            }
        },
        BackendEvent::ToolProgress { tool, fraction } => {
            if tool == "scrcpy" {
                ui.tool_progress_scrcpy
                    .set_fraction(fraction.clamp(0.0, 1.0));
            } else if tool == "adb" {
                ui.tool_progress_adb.set_fraction(fraction.clamp(0.0, 1.0));
            }
        }
        BackendEvent::WifiDone {
            mode,
            success,
            output,
        } => handle_wifi_done(ui, mode, success, &output),
        BackendEvent::FileDone { success, apk, name } => {
            if success {
                ui.toast(&format!(
                    "{} {name}",
                    if apk { "Installed" } else { "Pushed" }
                ));
            } else {
                ui.toast(if apk {
                    "APK install failed"
                } else {
                    "File push failed"
                });
            }
        }
        BackendEvent::KeyEventDone {
            label,
            success,
            output,
        } => {
            if success {
                ui.log(LogLevel::Success, &format!("[adb] {label} sent"));
            } else {
                ui.log(
                    LogLevel::Error,
                    &format!("[adb] {label} failed: {}", output.trim()),
                );
                ui.toast(&format!("{label} failed"));
            }
        }
        BackendEvent::SessionExited { code, signal } => {
            handle_session_exited(ui, code, signal);
        }
    }
}

fn handle_devices(ui: &Rc<AppUi>, mut devices: Vec<Device>) {
    ui.scanning.set(false);
    ui.header.scan_button.set_sensitive(true);

    let previous = ui.devices.borrow().clone();
    let count_changed = previous.len() != devices.len();
    for device in &mut devices {
        if let Some(old) = previous.iter().find(|old| old.serial == device.serial) {
            if device.battery.is_none() {
                device.battery = old.battery;
            }
            if device.battery_temperature_tenths_c.is_none() {
                device.battery_temperature_tenths_c = old.battery_temperature_tenths_c;
            }
            if device.android.is_none() {
                device.android.clone_from(&old.android);
            }
            if device.resolution.is_none() {
                device.resolution.clone_from(&old.resolution);
            }
            if device.ram_total_kb.is_none() {
                device.ram_total_kb = old.ram_total_kb;
            }
            if device.ram_available_kb.is_none() {
                device.ram_available_kb = old.ram_available_kb;
            }
            if device.storage_total_kb.is_none() {
                device.storage_total_kb = old.storage_total_kb;
            }
            if device.storage_available_kb.is_none() {
                device.storage_available_kb = old.storage_available_kb;
            }
            if device.chipset.is_none() {
                device.chipset.clone_from(&old.chipset);
            }
        }
    }

    if let Some(pending) = ui.pending_select.borrow_mut().take() {
        if devices.iter().any(|device| device.serial == pending) {
            ui.state.borrow_mut().selected_device = Some(pending);
        }
    }

    *ui.devices.borrow_mut() = devices.clone();
    sync_device_selection(ui);
    update_device_button(ui);
    render_device_list(ui);
    sync_shortcuts(ui);
    refresh_cli(ui);
    ensure_desktop_apps(ui, false);

    if count_changed {
        if devices.is_empty() {
            ui.log(LogLevel::Warn, "[adb] no devices found");
        } else {
            ui.log(
                LogLevel::Info,
                &format!("[adb] {} device(s) found", devices.len()),
            );
        }
    }

    for device in devices.iter().filter(|device| device.usable()) {
        adb::fetch_device_info(device.serial.clone(), ui.tx.clone());
    }
}

fn handle_tools(ui: &Rc<AppUi>, adb_version: Option<String>, scrcpy_version: Option<String>) {
    let adb_ok = adb_version.is_some();
    let scrcpy_ok = scrcpy_version.is_some();
    ui.adb_available.set(Some(adb_ok));
    ui.scrcpy_available.set(Some(scrcpy_ok));
    ui.scrcpy_install_button
        .set_visible(!scrcpy_ok && crate::scrcpy_install::supports_install());
    ui.header.scrcpy_manage_button.set_visible(false);
    ui.header
        .scrcpy_manage_button
        .set_sensitive(!ui.scrcpy_installing.get());
    ui.header
        .set_engine_available(scrcpy_ok, scrcpy_version.as_deref());
    ui.tool_status.set_text(if adb_ok && scrcpy_ok {
        "All tools ready"
    } else {
        "Tools need attention"
    });
    ui.scrcpy_badge
        .set_text(&format_version_badge(scrcpy_version.as_deref()));
    ui.adb_badge
        .set_text(&format_version_badge(adb_version.as_deref()));
    // Keep the About/manager status tied to the actual probe result rather
    // than the download button state.

    if let Some(version) = &adb_version {
        ui.log(LogLevel::Stat, &format!("[tools] {version}"));
    }
    if let Some(version) = &scrcpy_version {
        ui.log(LogLevel::Stat, &format!("[tools] {version}"));
        if let Some(major) = crate::scrcpy::parse_scrcpy_version(version) {
            ui.log(LogLevel::Stat, &format!("[tools] scrcpy major {major}"));
        }
    }

    let mut missing = Vec::new();
    if !adb_ok {
        missing.push("adb is not installed (sudo apt install adb)");
    }
    if !scrcpy_ok {
        missing.push(if crate::scrcpy_install::supports_install() {
            "scrcpy is not installed. Install the latest verified official build for this user."
        } else {
            "scrcpy is not installed. Automatic installation is supported on Linux x86_64 only."
        });
    }
    if !adb_ok && !ui.scrcpy_installing.get() {
        ui.tool_manager.present(Some(&ui.window));
    }

    if missing.is_empty() {
        hide_warning(ui);
    } else {
        let message = missing.join(" • ");
        ui.log(LogLevel::Error, &format!("[castdroid] {message}"));
        show_warning(ui, &message);
    }
}

fn format_version_badge(version: Option<&str>) -> String {
    let Some(version) = version else {
        return "Not installed".to_owned();
    };
    let token = version
        .split_whitespace()
        .find(|part| part.chars().next().is_some_and(|ch| ch.is_ascii_digit()))
        .unwrap_or(version)
        .trim_start_matches('v');
    format!("ver. {token}")
}

fn handle_wifi_done(ui: &Rc<AppUi>, mode: WifiMode, success: bool, output: &str) {
    match mode {
        WifiMode::Connect => {
            if success {
                ui.toast("Connected");
                if let Some(address) = parse_connected_address(output) {
                    *ui.pending_select.borrow_mut() = Some(address);
                }
                start_scan(ui, false);
            } else {
                ui.toast("Connection failed");
            }
        }
        WifiMode::Pair => {
            if success {
                ui.toast("Paired — now connect");
                ui.header.wifi_connect_tab.set_active(true);
                set_wifi_mode(ui, WifiMode::Connect);
            } else {
                ui.toast("Pairing failed");
            }
        }
    }
}

fn handle_session_exited(ui: &Rc<AppUi>, code: Option<i32>, signal: Option<i32>) {
    ui.session.borrow_mut().take();
    ui.stopping.set(false);
    ui.footer.set_running(false);
    ui.header.set_engine_running(false);
    ui.footer.cast_button.set_sensitive(true);

    let (level, detail) = match (code, signal) {
        (Some(0), _) => (LogLevel::Success, "session ended".to_owned()),
        (_, Some(libc::SIGTERM)) => (LogLevel::Info, "scrcpy stopped".to_owned()),
        (Some(code), _) => (LogLevel::Warn, format!("scrcpy exited (code {code})")),
        (_, Some(signal)) => (
            LogLevel::Warn,
            format!("scrcpy terminated by signal {signal}"),
        ),
        _ => (LogLevel::Warn, "scrcpy exited".to_owned()),
    };
    ui.log(level, &format!("[castdroid] {detail}"));
    ui.toast("Session ended");
}

fn parse_connected_address(output: &str) -> Option<String> {
    for line in output.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(position) = lower.find("connected to ") {
            let rest = &line[position + "connected to ".len()..];
            let address = rest.split_whitespace().next()?.trim_end_matches('.');
            if !address.is_empty() {
                return Some(address.to_owned());
            }
        }
    }
    None
}

fn rgba_to_hex(rgba: &gdk::RGBA) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (rgba.red() * 255.0).round() as u8,
        (rgba.green() * 255.0).round() as u8,
        (rgba.blue() * 255.0).round() as u8
    )
}

fn install_drag_and_drop(ui: &Rc<AppUi>, overlay: &gtk::Box) {
    let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);

    let overlay_enter = overlay.clone();
    target.connect_enter(move |_, _, _| {
        overlay_enter.set_visible(true);
        gdk::DragAction::COPY
    });

    let overlay_leave = overlay.clone();
    target.connect_leave(move |_| {
        overlay_leave.set_visible(false);
    });

    let window = ui.window.clone();
    let ui = ui.clone();
    let overlay_drop = overlay.clone();
    target.connect_drop(move |_, value, _, _| {
        overlay_drop.set_visible(false);
        let Ok(files) = value.get::<gdk::FileList>() else {
            return false;
        };
        let paths: Vec<PathBuf> = files
            .files()
            .into_iter()
            .filter_map(|file| file.path())
            .collect();
        if paths.is_empty() {
            return false;
        }
        for path in paths {
            push_path(&ui, path);
        }
        true
    });

    window.add_controller(target);
}
