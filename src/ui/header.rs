//! Header bar: brand, device selector, wireless ADB, quick actions and
//! appearance controls.

use std::cell::{Cell, RefCell};

use gtk::prelude::*;
use libadwaita as adw;

use crate::state::{Accent, AppState};
use crate::ui::widgets;

pub struct HeaderUi {
    pub root: adw::HeaderBar,
    engine_status: gtk::Box,
    engine_dot: gtk::Box,
    engine_label: gtk::Label,
    engine_available: Cell<Option<bool>>,
    engine_running: Cell<bool>,
    engine_version: RefCell<Option<String>>,

    // Device hub
    pub device_button: gtk::MenuButton,
    pub device_icon: gtk::Image,
    pub device_name: gtk::Label,
    pub device_battery_box: gtk::Box,
    pub device_battery_icon: gtk::Image,
    pub device_battery_label: gtk::Label,
    pub device_popover: gtk::Popover,
    pub device_list: gtk::ListBox,
    pub device_stack: gtk::Stack,
    pub device_wireless_button: gtk::Button,
    pub device_usb_filter: gtk::ToggleButton,
    pub device_wifi_filter: gtk::ToggleButton,

    // Quick actions
    pub scan_button: gtk::Button,
    pub kill_button: gtk::Button,
    pub push_button: gtk::Button,

    // Wireless ADB popover
    pub wireless_button: gtk::MenuButton,
    pub wifi_connect_tab: gtk::ToggleButton,
    pub wifi_pair_tab: gtk::ToggleButton,
    pub wifi_ip: gtk::Entry,
    pub wifi_port: gtk::Entry,
    pub wifi_code: gtk::Entry,
    pub wifi_code_row: gtk::Box,
    pub wifi_action: gtk::Button,
    pub wifi_action_label: gtk::Label,
    pub wifi_close: gtk::Button,

    // Appearance / menu
    pub accent_button: gtk::MenuButton,
    pub accent_choices: Vec<(Accent, gtk::ToggleButton)>,
    pub theme_button: gtk::Button,
    pub theme_icon: gtk::Image,
    pub tools_button: gtk::MenuButton,
    pub gamepad_button: gtk::Button,
    pub about_button: gtk::Button,
    pub scrcpy_manage_button: gtk::Button,
    pub quit_button: gtk::Button,
}

impl HeaderUi {
    pub fn build(state: &AppState) -> Self {
        let root = adw::HeaderBar::new();
        // Keep the default title visible: AdwHeaderBar hides the whole title
        // area (including a custom title widget) when `show-title` is false.
        root.set_show_title(true);

        // --- Brand ------------------------------------------------------
        let brand = widgets::hbox(6);
        let logo = widgets::image("iconnew", 28);
        logo.set_halign(gtk::Align::Center);
        logo.set_valign(gtk::Align::Center);
        logo.set_tooltip_text(Some("Castdroid • Rust + GTK4 (Debian 13 Trixie)"));
        brand.append(&logo);
        brand.append(&widgets::label_with_class("Castdroid", "brand-title"));

        let engine_status = widgets::hbox(5);
        engine_status.add_css_class("engine-status");
        engine_status.set_valign(gtk::Align::Center);
        engine_status.set_tooltip_text(Some("Checking scrcpy engine availability"));
        let engine_dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        engine_dot.add_css_class("engine-status-dot");
        engine_dot.add_css_class("checking");
        engine_dot.set_size_request(8, 8);
        engine_dot.set_halign(gtk::Align::Center);
        engine_dot.set_valign(gtk::Align::Center);
        engine_dot.set_hexpand(false);
        engine_dot.set_vexpand(false);
        let engine_label = widgets::label_with_class("Engine Checking", "engine-status-label");
        engine_status.append(&engine_dot);
        engine_status.append(&engine_label);
        brand.append(&engine_status);
        root.pack_start(&brand);

        // --- Device selector -------------------------------------------
        let device_icon = widgets::image("computer-fail-symbolic", 15);
        let device_name = widgets::label_with_class("No Device", "device-name");
        device_name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        device_name.set_max_width_chars(18);
        let battery_icon = widgets::image("battery-symbolic", 13);
        battery_icon.add_css_class("status-success");
        let battery_label = widgets::label_with_class("", "battery-label");
        let battery_box = widgets::hbox(2);
        battery_box.append(&battery_icon);
        battery_box.append(&battery_label);
        battery_box.set_visible(false);
        let arrow = widgets::image("pan-down-symbolic", 10);
        arrow.add_css_class("dim-label");

        let device_row = widgets::hbox(6);
        device_row.append(&device_icon);
        device_row.append(&device_name);
        device_row.append(&battery_box);
        device_row.append(&arrow);

        let device_popover = build_device_popover();
        let device_list = device_popover.1;
        let device_stack = device_popover.2;
        let device_wireless_button = device_popover.3;
        let device_usb_filter = device_popover.4;
        let device_wifi_filter = device_popover.5;

        let device_button = gtk::MenuButton::new();
        device_button.set_child(Some(&device_row));
        device_button.set_popover(Some(&device_popover.0));
        device_button.set_always_show_arrow(false);
        device_button.add_css_class("device-pill");
        device_button.set_tooltip_text(Some("Target Device"));

        // --- Wireless ADB popover --------------------------------------
        let wireless = build_wireless_popover(state);
        let wireless_button = gtk::MenuButton::new();
        wireless_button.set_child(Some(&widgets::image("network-wireless-symbolic", 14)));
        wireless_button.set_popover(Some(&wireless.0));
        wireless_button.set_always_show_arrow(false);
        wireless_button.add_css_class("icon-button");
        wireless_button.set_tooltip_text(Some("Wireless ADB (TCP/IP & Pair)"));

        // --- Quick actions ---------------------------------------------
        let scan_button = widgets::icon_only_button("view-refresh-symbolic", "Refresh ADB");
        let kill_button = widgets::icon_only_button("process-stop-symbolic", "Kill ADB Server");
        kill_button.add_css_class("danger");
        let push_button =
            widgets::icon_only_button("document-send-symbolic", "Push File / Install APK");

        let tool_pill = widgets::hbox(0);
        tool_pill.add_css_class("tool-pill");
        tool_pill.append(&wireless_button);
        tool_pill.append(&scan_button);
        tool_pill.append(&kill_button);
        tool_pill.append(&push_button);

        let center = widgets::hbox(4);
        center.append(&device_button);
        center.append(&tool_pill);
        root.set_title_widget(Some(&center));

        // --- Appearance and app menu -----------------------------------
        let (accent_button, accent_choices) = build_accent_menu(state.accent);

        let theme_icon = widgets::image(
            if state.dark_mode {
                "weather-clear-night-symbolic"
            } else {
                "weather-clear-symbolic"
            },
            15,
        );
        let theme_button = gtk::Button::new();
        theme_button.set_child(Some(&theme_icon));
        theme_button.add_css_class("icon-button");
        theme_button.set_tooltip_text(Some(if state.dark_mode {
            "Switch to light theme"
        } else {
            "Switch to dark theme"
        }));

        let tools_button = gtk::MenuButton::new();
        tools_button.set_child(Some(&widgets::image("input-keyboard-symbolic", 14)));
        tools_button.set_always_show_arrow(false);
        tools_button.add_css_class("icon-button");
        tools_button.set_tooltip_text(Some("Show keyboard shortcuts"));

        let gamepad_button = widgets::icon_only_button("input-gaming-symbolic", "Gamepad settings");
        gamepad_button.add_css_class("icon-button");

        let (about_button, _, _) = widgets::icon_button("help-about-symbolic", "About Castdroid");
        about_button.add_css_class("flat");
        about_button.set_halign(gtk::Align::Fill);
        let (quit_button, _, _) = widgets::icon_button("application-exit-symbolic", "Quit");
        quit_button.add_css_class("flat");
        quit_button.set_halign(gtk::Align::Fill);

        let scrcpy_manage_button = gtk::Button::with_label("Install / Update scrcpy");
        scrcpy_manage_button.add_css_class("flat");
        scrcpy_manage_button.set_halign(gtk::Align::Fill);
        scrcpy_manage_button.set_tooltip_text(Some(
            "Download the latest official scrcpy release, verify its SHA-256, and install it for this user without sudo.",
        ));
        // The manager is revealed only after the initial tool probe completes.
        // This prevents the installer popover/action from appearing before the
        // engine status has been resolved.
        scrcpy_manage_button.set_visible(false);

        let menu_box = widgets::vbox(2);
        menu_box.set_margin_top(6);
        menu_box.set_margin_bottom(6);
        menu_box.set_margin_start(6);
        menu_box.set_margin_end(6);
        menu_box.append(&about_button);
        menu_box.append(&quit_button);
        let menu_popover = gtk::Popover::new();
        menu_popover.set_child(Some(&menu_box));
        menu_popover.set_has_arrow(true);

        let menu_button = gtk::MenuButton::new();
        menu_button.set_child(Some(&widgets::image("open-menu-symbolic", 14)));
        menu_button.set_popover(Some(&menu_popover));
        menu_button.set_always_show_arrow(false);
        menu_button.add_css_class("icon-button");
        menu_button.set_tooltip_text(Some("Main Menu"));

        let right = widgets::hbox(2);
        right.set_valign(gtk::Align::Center);
        right.append(&accent_button);
        right.append(&theme_button);
        right.append(&gamepad_button);
        right.append(&tools_button);
        right.append(&menu_button);
        root.pack_end(&right);

        Self {
            root,
            engine_status,
            engine_dot,
            engine_label,
            engine_available: Cell::new(None),
            engine_running: Cell::new(false),
            engine_version: RefCell::new(None),
            device_button,
            device_icon,
            device_name,
            device_battery_box: battery_box,
            device_battery_icon: battery_icon,
            device_battery_label: battery_label,
            device_popover: device_popover.0,
            device_list,
            device_stack,
            device_wireless_button,
            device_usb_filter,
            device_wifi_filter,
            scan_button,
            kill_button,
            push_button,
            wireless_button,
            wifi_connect_tab: wireless.1,
            wifi_pair_tab: wireless.2,
            wifi_ip: wireless.3,
            wifi_port: wireless.4,
            wifi_code: wireless.5,
            wifi_code_row: wireless.6,
            wifi_action: wireless.7,
            wifi_action_label: wireless.8,
            wifi_close: wireless.9,
            accent_button,
            accent_choices,
            theme_button,
            theme_icon,
            tools_button,
            gamepad_button,
            about_button,
            scrcpy_manage_button,
            quit_button,
        }
    }
}

fn build_accent_menu(selected: Accent) -> (gtk::MenuButton, Vec<(Accent, gtk::ToggleButton)>) {
    let accent_button = gtk::MenuButton::new();
    accent_button.add_css_class("accent-button");
    accent_button.set_size_request(24, 24);
    accent_button.set_halign(gtk::Align::Center);
    accent_button.set_valign(gtk::Align::Center);
    accent_button.set_always_show_arrow(false);
    accent_button.set_tooltip_text(Some("Choose an accent color palette"));

    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("accent-dot");
    accent_button.set_child(Some(&dot));

    let content = widgets::vbox(3);
    content.set_margin_top(6);
    content.set_margin_bottom(6);
    content.set_margin_start(6);
    content.set_margin_end(6);
    content.append(&widgets::label_with_class(
        "Accent palette",
        "section-title",
    ));

    let mut group: Option<gtk::ToggleButton> = None;
    let mut choices = Vec::new();
    for accent in Accent::ALL {
        let button = gtk::ToggleButton::new();
        if let Some(first) = &group {
            button.set_group(Some(first));
        } else {
            group = Some(button.clone());
        }
        button.add_css_class("accent-choice");
        button.set_hexpand(true);
        button.set_tooltip_text(Some(accent.label()));

        let row = widgets::hbox(8);
        let swatch = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        swatch.add_css_class("accent-choice-swatch");
        swatch.add_css_class(accent.css_class());
        row.append(&swatch);

        let label = widgets::label(accent.label());
        label.set_hexpand(true);
        row.append(&label);
        button.set_child(Some(&row));
        button.set_active(accent == selected);
        content.append(&button);
        choices.push((accent, button));
    }

    let popover = gtk::Popover::new();
    popover.set_child(Some(&content));
    popover.set_position(gtk::PositionType::Bottom);
    accent_button.set_popover(Some(&popover));

    (accent_button, choices)
}

impl HeaderUi {
    pub fn set_engine_available(&self, available: bool, version: Option<&str>) {
        self.engine_available.set(Some(available));
        *self.engine_version.borrow_mut() = version.map(str::to_owned);
        self.sync_engine_status();
    }

    pub fn set_engine_running(&self, running: bool) {
        self.engine_running.set(running);
        self.sync_engine_status();
    }

    fn sync_engine_status(&self) {
        for class in ["checking", "ready", "missing", "running"] {
            self.engine_dot.remove_css_class(class);
        }
        self.engine_status.remove_css_class("missing");

        if self.engine_running.get() {
            self.engine_dot.add_css_class("running");
            self.engine_label.set_text("Engine Active");
            self.engine_status
                .set_tooltip_text(Some("scrcpy session is running"));
            return;
        }

        match self.engine_available.get() {
            None => {
                self.engine_dot.add_css_class("checking");
                self.engine_label.set_text("Engine Checking");
                self.engine_status
                    .set_tooltip_text(Some("Checking scrcpy engine availability"));
            }
            Some(true) => {
                self.engine_dot.add_css_class("ready");
                self.engine_label.set_text("Engine Ready");
                let version = self
                    .engine_version
                    .borrow()
                    .as_ref()
                    .map(|version| format!("scrcpy is available ({version})"))
                    .unwrap_or_else(|| "scrcpy is available".to_owned());
                self.engine_status.set_tooltip_text(Some(&version));
            }
            Some(false) => {
                self.engine_dot.add_css_class("missing");
                self.engine_status.add_css_class("missing");
                self.engine_label.set_text("Engine Not Available");
                let tooltip = if crate::scrcpy_install::supports_install() {
                    "scrcpy is not installed. Use Castdroid's Install Latest action to download a verified official build."
                } else {
                    "scrcpy is not installed. Install a build compatible with this system."
                };
                self.engine_status.set_tooltip_text(Some(tooltip));
            }
        }
    }
}

fn build_device_popover() -> (
    gtk::Popover,
    gtk::ListBox,
    gtk::Stack,
    gtk::Button,
    gtk::ToggleButton,
    gtk::ToggleButton,
    gtk::ScrolledWindow,
) {
    let popover = gtk::Popover::new();
    popover.set_has_arrow(true);
    popover.set_position(gtk::PositionType::Bottom);

    let content = widgets::vbox(4);
    content.set_margin_top(8);
    content.set_margin_bottom(8);
    content.set_margin_start(8);
    content.set_margin_end(8);
    content.set_size_request(300, -1);

    let header = widgets::hbox(6);
    header.append(&widgets::label_with_class("Devices", "section-title"));
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    header.append(&spacer);
    content.append(&header);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("device-list");

    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scrolled.set_min_content_height(44);
    scrolled.set_max_content_height(280);
    scrolled.set_propagate_natural_height(false);
    scrolled.set_vexpand(true);
    scrolled.set_child(Some(&list));

    let empty = widgets::vbox(4);
    empty.set_margin_top(14);
    empty.set_margin_bottom(14);
    empty.set_halign(gtk::Align::Center);
    let empty_icon = widgets::image("computer-fail-symbolic", 26);
    empty_icon.add_css_class("status-warning");
    empty.append(&empty_icon);
    empty.append(&widgets::label_with_class("No ADB devices", "device-name"));
    let hint = widgets::label_with_class(
        "Enable USB debugging or use Wireless ADB",
        "mono-small dim-label",
    );
    hint.set_halign(gtk::Align::Center);
    empty.append(&hint);

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.add_named(&scrolled, Some("list"));
    stack.add_named(&empty, Some("empty"));
    stack.set_visible_child_name("empty");
    content.append(&stack);

    content.append(&widgets::separator());

    let connection_filters = widgets::hbox(4);
    connection_filters.add_css_class("device-connection-filters");
    let usb_filter = gtk::ToggleButton::with_label("USB");
    usb_filter.add_css_class("device-filter-button");
    let wifi_filter = gtk::ToggleButton::with_label("Wi-Fi");
    wifi_filter.add_css_class("device-filter-button");
    wifi_filter.set_group(Some(&usb_filter));
    usb_filter.set_active(true);
    usb_filter.set_hexpand(true);
    wifi_filter.set_hexpand(true);
    connection_filters.append(&usb_filter);
    connection_filters.append(&wifi_filter);

    let (wireless_button, _, _) = widgets::icon_button("network-wireless-symbolic", "Wireless ADB");
    wireless_button.add_css_class("flat");
    wireless_button.set_halign(gtk::Align::Fill);
    let connection_actions = widgets::hbox(6);
    connection_actions.append(&connection_filters);
    connection_actions.append(&wireless_button);
    content.append(&connection_actions);

    popover.set_child(Some(&content));
    (
        popover,
        list,
        stack,
        wireless_button,
        usb_filter,
        wifi_filter,
        scrolled,
    )
}

#[allow(clippy::type_complexity)]
fn build_wireless_popover(
    _state: &AppState,
) -> (
    gtk::Popover,
    gtk::ToggleButton,
    gtk::ToggleButton,
    gtk::Entry,
    gtk::Entry,
    gtk::Entry,
    gtk::Box,
    gtk::Button,
    gtk::Label,
    gtk::Button,
) {
    let popover = gtk::Popover::new();
    popover.set_has_arrow(true);
    popover.set_position(gtk::PositionType::Bottom);

    let content = widgets::vbox(8);
    content.set_margin_top(10);
    content.set_margin_bottom(10);
    content.set_margin_start(10);
    content.set_margin_end(10);
    content.set_size_request(284, -1);

    let header = widgets::hbox(6);
    let tabs = widgets::hbox(2);
    tabs.add_css_class("segmented");
    tabs.set_size_request(150, -1);

    let connect_tab = gtk::ToggleButton::with_label("Connect");
    connect_tab.add_css_class("source-btn");
    connect_tab.set_active(true);
    connect_tab.set_hexpand(true);
    let pair_tab = gtk::ToggleButton::with_label("Pair");
    pair_tab.add_css_class("source-btn");
    pair_tab.set_group(Some(&connect_tab));
    pair_tab.set_hexpand(true);
    tabs.append(&connect_tab);
    tabs.append(&pair_tab);
    header.append(&tabs);

    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    header.append(&spacer);

    let close = widgets::icon_only_button("window-close-symbolic", "Close");
    header.append(&close);
    content.append(&header);

    let address_row = widgets::hbox(6);
    let ip = gtk::Entry::new();
    ip.set_placeholder_text(Some("192.168.1.42"));
    ip.set_hexpand(true);
    ip.set_width_chars(12);
    ip.add_css_class("mono");
    let port = gtk::Entry::new();
    port.set_placeholder_text(Some("5555"));
    port.set_text("5555");
    port.set_width_chars(5);
    port.set_max_width_chars(6);
    port.set_input_purpose(gtk::InputPurpose::Digits);
    port.add_css_class("mono");
    address_row.append(&ip);
    address_row.append(&port);
    content.append(&address_row);

    let code_row = widgets::hbox(0);
    let code = gtk::Entry::new();
    code.set_placeholder_text(Some("6-digit pairing code"));
    code.set_max_length(6);
    code.set_input_purpose(gtk::InputPurpose::Digits);
    code.set_hexpand(true);
    code.add_css_class("mono");
    code_row.append(&code);
    code_row.set_visible(false);
    content.append(&code_row);

    let action_label = widgets::label("Connect TCP/IP");
    let action_row = widgets::hbox(6);
    action_row.append(&widgets::image("go-next-symbolic", 13));
    action_row.append(&action_label);
    let action = gtk::Button::new();
    action.set_child(Some(&action_row));
    action.add_css_class("suggested-action");
    action.set_hexpand(true);
    content.append(&action);

    popover.set_child(Some(&content));

    (
        popover,
        connect_tab,
        pair_tab,
        ip,
        port,
        code,
        code_row,
        action,
        action_label,
        close,
    )
}
