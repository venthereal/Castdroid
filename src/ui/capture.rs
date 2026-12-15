//! Left column: capture-source switcher, mode panels, shared video options and
//! keyboard shortcuts.

use std::cell::RefCell;

use gtk::prelude::*;

use crate::scrcpy::DeviceApp;
use crate::state::{AppState, CaptureSource, Codec, QualityProfile, Renderer};
use crate::ui::widgets;

pub struct CaptureUi {
    pub root: gtk::Box,
    pub source_buttons: Vec<gtk::ToggleButton>,
    pub mode_boxes: Vec<(CaptureSource, gtk::Box)>,
    pub shortcuts_card: gtk::Box,
    pub screen_quality: gtk::DropDown,
    pub hid_keyboard: gtk::ToggleButton,
    pub hid_mouse: gtk::ToggleButton,

    // Camera
    pub camera_dropdown: gtk::DropDown,
    pub camera_refresh: gtk::Button,
    pub camera_aspect: gtk::DropDown,
    pub camera_torch: gtk::ToggleButton,
    pub camera_zoom: gtk::Scale,
    pub camera_zoom_label: gtk::Label,

    // Desktop
    pub desktop_quality: gtk::DropDown,
    pub vd_ratio: gtk::ToggleButton,
    pub vd_w: gtk::Scale,
    pub vd_h: gtk::Scale,
    pub vd_dpi: gtk::Scale,
    pub vd_w_label: gtk::Label,
    pub vd_h_label: gtk::Label,
    pub vd_dpi_label: gtk::Label,
    pub vd_bg: gtk::ColorDialogButton,
    pub vd_bg_label: gtk::Label,
    pub desktop_app_dropdown: gtk::DropDown,
    pub desktop_app_refresh: gtk::Button,
    pub desktop_apps: RefCell<Vec<DeviceApp>>,

    // Shared engine
    pub res_pill: gtk::Box,
    pub res_dropdown: gtk::DropDown,
    pub codec_dropdown: gtk::DropDown,
    pub fps_dropdown: gtk::DropDown,
    pub rot_dropdown: gtk::DropDown,
    pub renderer_dropdown: gtk::DropDown,
    pub vsync: gtk::ToggleButton,
    pub unlock: gtk::ToggleButton,
    pub bitrate: gtk::Scale,
    pub bitrate_label: gtk::Label,

    // Device status
    pub status_icon: gtk::Image,
    pub status_title: gtk::Label,
    pub status_serial: gtk::Label,
    pub status_ram_bar: gtk::LevelBar,
    pub status_ram_label: gtk::Label,
    pub status_storage_bar: gtk::LevelBar,
    pub status_storage_label: gtk::Label,
    pub status_devices: gtk::Box,

    pub shortcut_buttons: Vec<gtk::Button>,
    hardware_status: DeviceHardwareStatus,
}

impl CaptureUi {
    pub fn build(state: &AppState) -> Self {
        let root = widgets::vbox(10);
        root.set_hexpand(true);
        root.set_vexpand(true);
        root.set_valign(gtk::Align::Fill);

        // --- Capture-source segmented control ---------------------------
        let segmented = widgets::hbox(4);
        segmented.add_css_class("segmented");
        segmented.set_homogeneous(true);

        let mut source_buttons = Vec::new();
        let source_specs = [
            (
                CaptureSource::Screen,
                "video-display-symbolic",
                "Screen",
                "Mirror the device display",
            ),
            (
                CaptureSource::Camera,
                "camera-photo-symbolic",
                "Camera",
                "Use the device camera as the video source",
            ),
            (
                CaptureSource::Desktop,
                "view-grid-symbolic",
                "Desktop",
                "Create a virtual Android display for casting",
            ),
        ];

        for (source, icon, text, tip) in source_specs {
            let (button, _, _) = widgets::icon_toggle(icon, text);
            button.add_css_class("source-btn");
            button.set_hexpand(true);
            button.set_active(state.source == source);
            button.set_tooltip_text(Some(tip));
            segmented.append(&button);
            source_buttons.push(button);
        }
        if let Some((first, rest)) = source_buttons.split_first() {
            for button in rest {
                button.set_group(Some(first));
            }
        }
        root.append(&segmented);

        // --- Device status (top of the column) ---------------------------
        let status = build_device_status();
        root.append(&status.root);

        // --- Engine card ------------------------------------------------
        let engine = widgets::card();
        engine.set_vexpand(false);
        engine.set_valign(gtk::Align::Start);

        // Each mode gets its own container that is simply hidden when unused.
        // (GtkStack sizes every page to the tallest one, which left a large
        // empty gap under the compact Screen panel.)
        let screen_panel = build_screen_panel(state);
        let camera_panel = build_camera_panel(state);
        let desktop_panel = build_desktop_panel(state);

        let mode_boxes = vec![
            (CaptureSource::Screen, screen_panel.root.clone()),
            (CaptureSource::Camera, camera_panel.root.clone()),
            (CaptureSource::Desktop, desktop_panel.root.clone()),
        ];
        for (source, widget) in &mode_boxes {
            widget.set_visible(*source == state.source);
            engine.append(widget);
        }
        engine.append(&widgets::separator());

        let shared = build_shared_params(state);
        engine.append(&shared.root);
        root.append(&engine);

        // --- Keyboard shortcuts ----------------------------------------
        let (shortcuts_card, shortcut_buttons) = build_shortcuts();

        Self {
            root,
            source_buttons,
            mode_boxes,
            shortcuts_card,
            screen_quality: screen_panel.quality,
            hid_keyboard: shared.hid_keyboard,
            hid_mouse: shared.hid_mouse,
            camera_dropdown: camera_panel.dropdown,
            camera_refresh: camera_panel.refresh,
            camera_aspect: camera_panel.aspect,
            camera_torch: camera_panel.torch,
            camera_zoom: camera_panel.zoom,
            camera_zoom_label: camera_panel.zoom_label,
            desktop_quality: desktop_panel.quality,
            vd_ratio: desktop_panel.ratio,
            vd_w: desktop_panel.w,
            vd_h: desktop_panel.h,
            vd_dpi: desktop_panel.dpi,
            vd_w_label: desktop_panel.w_label,
            vd_h_label: desktop_panel.h_label,
            vd_dpi_label: desktop_panel.dpi_label,
            vd_bg: desktop_panel.bg,
            vd_bg_label: desktop_panel.bg_label,
            desktop_app_dropdown: desktop_panel.app_dropdown,
            desktop_app_refresh: desktop_panel.app_refresh,
            desktop_apps: RefCell::new(Vec::new()),
            res_pill: shared.res_pill,
            res_dropdown: shared.res,
            codec_dropdown: shared.codec,
            fps_dropdown: shared.fps,
            rot_dropdown: shared.rot,
            renderer_dropdown: shared.renderer,
            vsync: shared.vsync,
            unlock: shared.unlock,
            bitrate: shared.bitrate,
            bitrate_label: shared.bitrate_label,
            status_icon: status.icon,
            status_title: status.title,
            status_serial: status.serial,
            status_ram_bar: status.ram_bar,
            status_ram_label: status.ram_label,
            status_storage_bar: status.storage_bar,
            status_storage_label: status.storage_label,
            status_devices: status.devices,
            shortcut_buttons,
            hardware_status: status.hardware,
        }
    }

    pub fn update_hardware_status(
        &self,
        chipset: Option<&str>,
        resolution: Option<&str>,
        battery_temperature_tenths_c: Option<i32>,
        android: Option<&str>,
    ) {
        self.hardware_status
            .update(chipset, resolution, battery_temperature_tenths_c, android);
    }
}

struct DeviceStatusUi {
    root: gtk::Box,
    icon: gtk::Image,
    title: gtk::Label,
    serial: gtk::Label,
    ram_bar: gtk::LevelBar,
    ram_label: gtk::Label,
    storage_bar: gtk::LevelBar,
    storage_label: gtk::Label,
    hardware: DeviceHardwareStatus,
    devices: gtk::Box,
}

struct DeviceHardwareStatus {
    root: gtk::Box,
    soc_chip: gtk::Box,
    soc_label: gtk::Label,
    temperature_chip: gtk::Box,
    temperature_dot: gtk::Box,
    temperature_label: gtk::Label,
    resolution_label: gtk::Label,
    android_label: gtk::Label,
}

impl DeviceHardwareStatus {
    fn update(
        &self,
        chipset: Option<&str>,
        resolution: Option<&str>,
        battery_temperature_tenths_c: Option<i32>,
        android: Option<&str>,
    ) {
        let chipset = chipset.map(str::trim).filter(|value| !value.is_empty());
        if let Some(chipset) = chipset {
            self.soc_label.set_text(&format_soc_label(chipset));
            self.soc_chip.set_tooltip_text(Some(&format!(
                "System-on-chip reported by Android: {chipset}"
            )));
            self.soc_chip.set_visible(true);
        } else {
            self.soc_chip.set_visible(false);
            self.soc_chip.set_tooltip_text(None);
        }

        self.resolution_label.set_text(resolution.unwrap_or("—"));
        self.android_label.set_text(
            android
                .map(|value| format!("Android {value}"))
                .as_deref()
                .unwrap_or("Android —"),
        );

        if let Some(temperature) = battery_temperature_tenths_c {
            let (level, description) = battery_temperature_level(temperature);
            let degrees = temperature as f64 / 10.0;
            self.temperature_label
                .set_text(&format!("Battery {degrees:.1}°C"));
            self.temperature_chip
                .set_tooltip_text(Some(&format!(
                    "Battery sensor: {degrees:.1}°C — {description}. This is battery temperature, not SoC die temperature."
                )));
            for class in ["normal", "warm", "hot"] {
                self.temperature_chip.remove_css_class(class);
                self.temperature_dot.remove_css_class(class);
            }
            self.temperature_chip.add_css_class(level);
            self.temperature_dot.add_css_class(level);
            self.temperature_chip.set_visible(true);
        } else {
            self.temperature_chip.set_visible(false);
            self.temperature_chip.set_tooltip_text(None);
        }

        self.root.set_visible(
            chipset.is_some()
                || resolution.is_some()
                || battery_temperature_tenths_c.is_some()
                || android.is_some(),
        );
    }
}

fn format_soc_label(chipset: &str) -> String {
    let value = chipset.trim();
    let upper = value.to_ascii_uppercase();
    // Android exposes these values in different properties on different
    // vendors, so match both model codes and codenames. Model-code entries
    // come first to avoid a codename being confused with another vendor.
    let mappings = [
        ("SM8850", "Snapdragon 8 Elite Gen 5"),
        ("SM8845", "Snapdragon 8 Gen 5"),
        ("SM8750", "Snapdragon 8 Elite"),
        ("SM8735", "Snapdragon 8s Gen 4"),
        ("SM8650", "Snapdragon 8 Gen 3"),
        ("SM8635", "Snapdragon 8s Gen 3"),
        ("SM8550", "Snapdragon 8 Gen 2"),
        ("SM8475", "Snapdragon 8+ Gen 1"),
        ("SM8450", "Snapdragon 8 Gen 1"),
        ("SM8350", "Snapdragon 888 / 888+"),
        ("SM8250", "Snapdragon 865 / 865+ / 870"),
        ("SM8150", "Snapdragon 855 / 855+ / 860"),
        ("SDM845", "Snapdragon 845"),
        ("SM7675", "Snapdragon 7+ Gen 3"),
        ("SM7635", "Snapdragon 7s Gen 3"),
        ("SM6650", "Snapdragon 6 Gen 4"),
        ("SM7550", "Snapdragon 7 Gen 3"),
        ("SM7475", "Snapdragon 7+ Gen 2"),
        ("SM7450", "Snapdragon 7 Gen 1"),
        ("SM7435", "Snapdragon 7s Gen 2"),
        ("SM6450", "Snapdragon 6 Gen 1"),
        ("SM6475", "Snapdragon 6 Gen 3"),
        ("SM7325", "Snapdragon 778G / 778G+ / 782G"),
        ("SM7350", "Snapdragon 780G"),
        ("SM7250", "Snapdragon 765 / 765G / 768G"),
        ("SM7125", "Snapdragon 720G / 730 / 730G / 732G"),
        ("SM6375", "Snapdragon 695 5G / 480 5G / 480+"),
        ("SM4350", "Snapdragon 480 5G / 480+"),
        ("SM4375", "Snapdragon 4 Gen 1"),
        ("SM4450", "Snapdragon 4 Gen 2 / 4s Gen 2"),
        ("SM6225", "Snapdragon 680 / 685"),
        ("SM6115", "Snapdragon 662 / 460"),
        ("SM4250", "Snapdragon 460"),
        ("SM6125", "Snapdragon 665"),
        ("MT6993", "MediaTek Dimensity 9500"),
        ("MT6991", "MediaTek Dimensity 9400 / 9400+"),
        ("MT6989", "MediaTek Dimensity 9300 / 9300+"),
        ("MT6985", "MediaTek Dimensity 9200 / 9200+"),
        ("MT6983", "MediaTek Dimensity 9000 / 9000+"),
        ("MT6899", "MediaTek Dimensity 8400 / 8400-Ultra"),
        ("MT6897", "MediaTek Dimensity 8300 / 8300-Ultra"),
        ("MT6896", "MediaTek Dimensity 8200 / 8200-Ultra"),
        ("MT6895", "MediaTek Dimensity 8100 / 8000"),
        ("MT6893", "MediaTek Dimensity 1200 / 1300 / 8050"),
        ("MT6891", "MediaTek Dimensity 1100 / 8020"),
        ("MT6886", "MediaTek Dimensity 7200 / 7200-Pro / 7200-Ultra"),
        ("MT6878", "MediaTek Dimensity 7300 / 7300X / 7300-Energy"),
        ("MT6877", "MediaTek Dimensity 900 / 920 / 1080 / 7050"),
        ("MT6855", "MediaTek Dimensity 930 / 7020 / 7025"),
        ("MT6853", "MediaTek Dimensity 720 / 800U"),
        ("MT6835", "MediaTek Dimensity 6080 / 6100+ / 6300"),
        ("MT6833", "MediaTek Dimensity 700 / 810 / 6020"),
        ("MT6789", "MediaTek Helio G99 / G100 / G99-Ultra"),
        ("MT6781", "MediaTek Helio G96"),
        ("MT6785", "MediaTek Helio G90T / G95"),
        ("MT6769", "MediaTek Helio G70 / G80 / G85 / G88 / G91"),
        ("MT6768", "MediaTek Helio P65 / G70 / G85"),
        ("MT6765", "MediaTek Helio P35 / G35 / G36 / G37"),
        ("MT6762", "MediaTek Helio P22 / G25"),
        ("T820", "UNISOC Tangula T820 5G"),
        ("T770", "UNISOC Tangula T770 5G"),
        ("T760", "UNISOC Tangula T760 5G"),
        ("T619", "UNISOC Tiger T619"),
        ("T616", "UNISOC Tiger T616"),
        ("T612", "UNISOC Tiger T612"),
        ("T606", "UNISOC Tiger T606"),
        ("T618", "UNISOC Tiger T618"),
        ("T610", "UNISOC Tiger T610"),
        ("T700", "UNISOC Tiger T700"),
        ("T310", "UNISOC Tiger T310"),
        ("SC9863A", "UNISOC SC9863A / SC9863A1"),
        ("SC9832E", "UNISOC SC9832E"),
        ("SC7731E", "Spreadtrum SC7731E"),
        ("KIRIN 9010", "HiSilicon Kirin 9010"),
        ("KIRIN 9000S", "HiSilicon Kirin 9000S / 9000SL"),
        ("KIRIN 9000", "HiSilicon Kirin 9000 / 9000E"),
        ("KIRIN 990", "HiSilicon Kirin 990 / 990 5G"),
        ("KIRIN 980", "HiSilicon Kirin 980"),
        ("KIRIN 985", "HiSilicon Kirin 985 5G"),
        ("KIRIN 820", "HiSilicon Kirin 820 5G"),
        ("KIRIN 810", "HiSilicon Kirin 810"),
        ("KIRIN 710", "HiSilicon Kirin 710 / 710A / 710F"),
        ("KIRIN 970", "HiSilicon Kirin 970"),
        ("EXYNOS 2500", "Samsung Exynos 2500"),
        ("EXYNOS 2400", "Samsung Exynos 2400 / 2400e"),
        ("EXYNOS 2200", "Samsung Exynos 2200"),
        ("EXYNOS 2100", "Samsung Exynos 2100"),
        ("EXYNOS 1480", "Samsung Exynos 1480"),
        ("EXYNOS 1380", "Samsung Exynos 1380"),
        ("EXYNOS 1280", "Samsung Exynos 1280"),
        ("EXYNOS 1330", "Samsung Exynos 1330"),
        ("EXYNOS 850", "Samsung Exynos 850"),
        ("H17G", "Apple A18"),
        ("H17P", "Apple A18 Pro"),
        ("H16", "Apple A17 Pro"),
        ("H15", "Apple A16 Bionic"),
        ("H14", "Apple A15 Bionic"),
        ("H13", "Apple A14 Bionic"),
        ("H12", "Apple A13 Bionic"),
        ("H11", "Apple A12 Bionic"),
        ("H10", "Apple A11 Bionic"),
        ("M4", "Apple M4"),
        ("M3", "Apple M3"),
        ("M2", "Apple M2"),
        ("M1", "Apple M1"),
        // Common Android SoC codenames when no model code is exposed.
        ("CANOE", "Snapdragon 8 Elite Gen 5"),
        ("KAANAPALI", "Snapdragon 8 Gen 5"),
        ("PINEAPPLE", "Snapdragon 8 Gen 3"),
        ("KALAMA", "Snapdragon 8 Gen 2"),
        ("TARO", "Snapdragon 8 Gen 1"),
        ("LAHAINA", "Snapdragon 888 / 888+"),
        ("KONA", "Snapdragon 865 / 865+ / 870"),
        ("MSMNILE", "Snapdragon 855 / 855+ / 860"),
        ("SUN", "Snapdragon 8 Elite"),
        ("TUNA", "Snapdragon 8s Gen 4"),
        ("CLIFFS", "Snapdragon 8s Gen 3"),
        ("CROW", "Snapdragon 7 Gen 3"),
        ("VOLCANO", "Snapdragon 7s Gen 3"),
        ("NETRANI", "Snapdragon 6 Gen 1"),
        ("YUPIK", "Snapdragon 778G / 778G+ / 782G"),
        ("HOLI", "Snapdragon 695 5G / 480 5G / 480+"),
        ("MT6993", "MediaTek Dimensity 9500"),
        ("UMS9620", "UNISOC Tangula"),
        ("UMS9230", "UNISOC Tiger"),
        ("SP9863A", "UNISOC SC9863A / SC9863A1"),
        ("CHARLOTTE", "HiSilicon Kirin 9010"),
        ("BALTIMORE", "HiSilicon Kirin 9000 / 9000E"),
        ("PHOENIX", "HiSilicon Kirin 990 / 990 5G"),
        ("S5E9955", "Samsung Exynos 2500"),
        ("S5E9945", "Samsung Exynos 2400 / 2400e"),
    ];
    let name = mappings
        .iter()
        .find(|(code, _)| upper.contains(code))
        .map(|(_, name)| *name)
        .unwrap_or_else(|| value.strip_prefix("QTI ").unwrap_or(value));
    name.to_owned()
}

fn battery_temperature_level(temperature_tenths_c: i32) -> (&'static str, &'static str) {
    match temperature_tenths_c {
        450.. => ("hot", "high"),
        400..=449 => ("warm", "elevated"),
        _ => ("normal", "normal"),
    }
}

/// Compact device overview showing the selected device and connection status.
fn build_device_status() -> DeviceStatusUi {
    let root = widgets::vbox(6);
    root.add_css_class("device-status");
    root.set_valign(gtk::Align::Start);

    let header = widgets::hbox(8);
    let icon = widgets::image("computer-fail-symbolic", 22);
    header.append(&icon);

    let titles = widgets::vbox(0);
    titles.set_hexpand(true);
    let title = widgets::label_with_class("No ADB device", "device-status-title");
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let serial = widgets::label_with_class("Connect a device to get started", "device-serial");
    serial.set_ellipsize(gtk::pango::EllipsizeMode::End);
    titles.append(&title);
    titles.append(&serial);
    header.append(&titles);

    root.append(&header);

    let resource_row = widgets::hbox(12);
    resource_row.set_homogeneous(true);
    let (ram, ram_bar, ram_label) = resource_meter("RAM");
    let (storage, storage_bar, storage_label) = resource_meter("Storage");
    resource_row.append(&ram);
    resource_row.append(&storage);
    let hardware = build_hardware_status();
    root.append(&hardware.root);
    root.append(&resource_row);

    let devices = widgets::vbox(2);
    root.append(&devices);

    DeviceStatusUi {
        root,
        icon,
        title,
        serial,
        ram_bar,
        ram_label,
        storage_bar,
        storage_label,
        hardware,
        devices,
    }
}

fn build_hardware_status() -> DeviceHardwareStatus {
    let root = widgets::vbox(4);
    root.add_css_class("device-hardware-row");
    root.set_visible(false);

    let chips = widgets::hbox(6);

    let soc_chip = widgets::hbox(4);
    soc_chip.add_css_class("device-hardware-chip");
    soc_chip.add_css_class("soc-chip");
    let soc_label = widgets::label_with_class("", "device-hardware-label");
    soc_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    soc_label.set_max_width_chars(36);
    soc_chip.append(&soc_label);
    chips.append(&soc_chip);

    let temperature_chip = widgets::hbox(5);
    temperature_chip.add_css_class("device-hardware-chip");
    temperature_chip.add_css_class("temperature-chip");
    let temperature_dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    temperature_dot.add_css_class("temperature-dot");
    temperature_dot.add_css_class("normal");
    temperature_dot.set_size_request(8, 8);
    temperature_dot.set_halign(gtk::Align::Center);
    temperature_dot.set_valign(gtk::Align::Center);
    temperature_dot.set_hexpand(false);
    temperature_dot.set_vexpand(false);
    temperature_chip.append(&temperature_dot);
    let temperature_label = widgets::label_with_class("", "device-hardware-label");
    temperature_chip.append(&temperature_label);
    chips.append(&temperature_chip);

    let resolution_chip = widgets::hbox(4);
    resolution_chip.add_css_class("device-hardware-chip");
    let resolution_label = widgets::label_with_class("—", "device-hardware-label");
    resolution_chip.append(&resolution_label);
    chips.append(&resolution_chip);

    let android_chip = widgets::hbox(4);
    android_chip.add_css_class("device-hardware-chip");
    let android_label = widgets::label_with_class("Android —", "device-hardware-label");
    android_chip.append(&android_label);
    chips.append(&android_chip);
    root.append(&chips);

    DeviceHardwareStatus {
        root,
        soc_chip,
        soc_label,
        temperature_chip,
        temperature_dot,
        temperature_label,
        resolution_label,
        android_label,
    }
}

fn resource_meter(title: &str) -> (gtk::Box, gtk::LevelBar, gtk::Label) {
    let root = widgets::vbox(3);
    root.set_hexpand(true);

    let header = widgets::hbox(6);
    let title = widgets::label_with_class(title, "mono-small dim-label");
    title.set_hexpand(true);
    let value = widgets::label_with_class("—", "mono-small dim-label");
    value.set_xalign(1.0);
    header.append(&title);
    header.append(&value);

    let bar = gtk::LevelBar::new();
    bar.set_mode(gtk::LevelBarMode::Continuous);
    bar.set_min_value(0.0);
    bar.set_max_value(100.0);
    bar.set_value(0.0);
    bar.set_hexpand(true);
    bar.add_css_class("device-resource");

    root.append(&header);
    root.append(&bar);
    (root, bar, value)
}

struct ScreenPanel {
    root: gtk::Box,
    quality: gtk::DropDown,
}

fn build_screen_panel(state: &AppState) -> ScreenPanel {
    let root = widgets::hbox(8);
    root.set_valign(gtk::Align::Start);
    root.set_vexpand(false);
    root.set_homogeneous(false);

    let icon = widgets::image("video-display-symbolic", 18);
    icon.add_css_class("accent-fg");
    icon.set_valign(gtk::Align::Center);
    root.append(&icon);

    let text = widgets::vbox(0);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    text.append(&widgets::label_with_class(
        "Mirror the device display",
        "device-status-title",
    ));
    root.append(&text);

    let quality = quality_profile_dropdown(state.quality_profile);
    quality.set_hexpand(false);
    quality.set_size_request(112, -1);
    quality.set_tooltip_text(Some(
        "Apply a quality profile to Screen and Desktop capture",
    ));
    root.append(&quality);

    ScreenPanel { root, quality }
}

struct CameraPanel {
    root: gtk::Box,
    dropdown: gtk::DropDown,
    refresh: gtk::Button,
    aspect: gtk::DropDown,
    torch: gtk::ToggleButton,
    zoom: gtk::Scale,
    zoom_label: gtk::Label,
}

fn build_camera_panel(state: &AppState) -> CameraPanel {
    let root = widgets::vbox(8);

    let top = widgets::hbox(6);
    let dropdown = widgets::dropdown(&["Back Camera", "Front Camera"], 0);
    dropdown.set_hexpand(true);
    dropdown.set_tooltip_text(Some("Select a camera lens"));

    let refresh = widgets::icon_only_button(
        "view-refresh-symbolic",
        "Refresh the available camera lenses",
    );
    refresh.add_css_class("option-pill");
    refresh.set_size_request(32, -1);

    let aspect = widgets::dropdown(
        &["Default Ratio", "16:9 Wide", "4:3 Photo", "1:1 Square"],
        index_of_aspect(&state.camera_aspect),
    );
    aspect.set_hexpand(false);
    aspect.set_size_request(124, -1);
    aspect.set_tooltip_text(Some("Choose the camera aspect ratio"));

    top.append(&dropdown);
    top.append(&refresh);
    top.append(&aspect);

    let bottom = widgets::hbox(6);

    let (torch, _, _) = widgets::icon_toggle("display-brightness-symbolic", "Torch");
    torch.add_css_class("option-pill");
    torch.set_active(state.camera_torch);
    torch.set_tooltip_text(Some("Enable the camera flash when casting starts"));

    let zoom_box = widgets::hbox(4);
    zoom_box.add_css_class("slider-box");
    zoom_box.set_hexpand(true);
    zoom_box.append(&widgets::image("edit-find-symbolic", 13));
    let zoom = widgets::scale(1.0, 10.0, 0.5, state.camera_zoom);
    zoom.set_tooltip_text(Some("Adjust the camera zoom level"));
    let zoom_label = widgets::value_label(&format!("{:.1}x", state.camera_zoom));
    zoom_label.set_width_chars(4);
    zoom_box.append(&zoom);
    zoom_box.append(&zoom_label);

    bottom.append(&torch);
    bottom.append(&zoom_box);

    root.append(&top);
    root.append(&bottom);

    CameraPanel {
        root,
        dropdown,
        refresh,
        aspect,
        torch,
        zoom,
        zoom_label,
    }
}

struct DesktopPanel {
    root: gtk::Box,
    quality: gtk::DropDown,
    ratio: gtk::ToggleButton,
    w: gtk::Scale,
    h: gtk::Scale,
    dpi: gtk::Scale,
    w_label: gtk::Label,
    h_label: gtk::Label,
    dpi_label: gtk::Label,
    bg: gtk::ColorDialogButton,
    bg_label: gtk::Label,
    app_dropdown: gtk::DropDown,
    app_refresh: gtk::Button,
}

fn build_desktop_panel(state: &AppState) -> DesktopPanel {
    let root = widgets::vbox(8);

    let app_row = widgets::hbox(6);
    let app_dropdown = widgets::dropdown(&["Desktop Home"], 0);
    app_dropdown.set_hexpand(true);
    app_dropdown.set_enable_search(true);
    app_dropdown.set_tooltip_text(Some(
        "Choose an installed app to launch on the virtual display",
    ));
    let app_refresh = widgets::icon_only_button("view-refresh-symbolic", "Refresh installed apps");
    app_refresh.add_css_class("option-pill");
    app_refresh.set_size_request(32, -1);
    app_row.append(&app_dropdown);
    app_row.append(&app_refresh);

    let top = widgets::hbox(6);
    let quality = quality_profile_dropdown(state.quality_profile);
    quality.set_tooltip_text(Some(
        "Apply a quality profile to Screen and Desktop capture",
    ));

    let ratio = gtk::ToggleButton::new();
    ratio.set_child(Some(&widgets::image("system-lock-screen-symbolic", 14)));
    ratio.add_css_class("option-pill");
    ratio.set_size_request(34, -1);
    ratio.set_active(state.ratio_lock);
    ratio.set_tooltip_text(Some("Lock 16:9 Aspect Ratio"));

    let bg = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::new()));
    bg.set_rgba(&rgba_from_hex(&state.vd_bg));
    bg.set_size_request(26, 26);
    bg.set_tooltip_text(Some("Choose the virtual display background color"));

    let bg_box = widgets::hbox(4);
    bg_box.add_css_class("param-pill");
    let bg_label = widgets::label_with_class(&state.vd_bg, "mono-small");
    bg_label.set_width_chars(8);
    bg_label.set_xalign(0.0);
    bg_box.append(&bg);
    bg_box.append(&bg_label);

    top.append(&quality);
    top.append(&ratio);
    top.append(&bg_box);

    let sliders = widgets::hbox(6);
    sliders.set_homogeneous(true);

    let (w_box, w, w_label) = dimension_slider("W", 640.0, 3840.0, 16.0, state.vd_w as f64);
    let (h_box, h, h_label) = dimension_slider("H", 480.0, 2560.0, 16.0, state.vd_h as f64);
    let (dpi_box, dpi, dpi_label) =
        dimension_slider("DPI", 120.0, 560.0, 10.0, state.vd_dpi as f64);

    sliders.append(&w_box);
    sliders.append(&h_box);
    sliders.append(&dpi_box);

    root.append(&app_row);
    root.append(&top);
    root.append(&sliders);

    DesktopPanel {
        root,
        quality,
        ratio,
        w,
        h,
        dpi,
        w_label,
        h_label,
        dpi_label,
        bg,
        bg_label,
        app_dropdown,
        app_refresh,
    }
}

fn dimension_slider(
    name: &str,
    min: f64,
    max: f64,
    step: f64,
    value: f64,
) -> (gtk::Box, gtk::Scale, gtk::Label) {
    let wrapper = widgets::vbox(2);
    wrapper.add_css_class("slider-box");

    let header = widgets::hbox(4);
    header.append(&widgets::label_with_class(name, "mono-small dim-label"));
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    header.append(&spacer);
    let value_label = widgets::value_label(&format!("{value:.0}"));
    header.append(&value_label);

    let scale = widgets::scale(min, max, step, value);
    wrapper.append(&header);
    wrapper.append(&scale);

    (wrapper, scale, value_label)
}

struct SharedParams {
    root: gtk::Box,
    res_pill: gtk::Box,
    res: gtk::DropDown,
    codec: gtk::DropDown,
    fps: gtk::DropDown,
    rot: gtk::DropDown,
    renderer: gtk::DropDown,
    vsync: gtk::ToggleButton,
    unlock: gtk::ToggleButton,
    bitrate: gtk::Scale,
    bitrate_label: gtk::Label,
    hid_keyboard: gtk::ToggleButton,
    hid_mouse: gtk::ToggleButton,
}

fn build_shared_params(state: &AppState) -> SharedParams {
    let root = widgets::vbox(8);
    let actions = widgets::hbox(6);
    let (hid_keyboard, _, _) = widgets::icon_toggle("input-keyboard-symbolic", "HID Keyboard");
    hid_keyboard.add_css_class("option-pill");
    hid_keyboard.set_active(state.hid_keyboard);
    hid_keyboard.set_tooltip_text(Some("Send keyboard input using HID"));
    actions.append(&hid_keyboard);
    let (hid_mouse, _, _) = widgets::icon_toggle("input-mouse-symbolic", "HID Mouse");
    hid_mouse.add_css_class("option-pill");
    hid_mouse.set_active(state.hid_mouse);
    hid_mouse.set_tooltip_text(Some("Send mouse input using HID"));
    actions.append(&hid_mouse);

    let grid = gtk::Grid::new();
    grid.set_column_spacing(6);
    grid.set_row_spacing(6);
    grid.set_column_homogeneous(true);

    let res = widgets::dropdown(
        &["Original", "720p", "1080p", "1440p", "4K", "1024px"],
        index_of_resolution(state.max_resolution),
    );
    res.set_tooltip_text(Some(
        "Set the maximum video resolution; unavailable in Desktop mode",
    ));
    let res_pill = widgets::param_pill("view-fullscreen-symbolic", &res);
    grid.attach(&res_pill, 0, 0, 1, 1);

    let codec = widgets::dropdown(&["H.264", "H.265", "AV1"], index_of_codec(state.codec));
    codec.set_tooltip_text(Some("Choose the video encoding format"));
    grid.attach(
        &widgets::param_pill("camera-video-symbolic", &codec),
        1,
        0,
        1,
        1,
    );

    let fps = widgets::dropdown(
        &["Auto", "120 FPS", "90 FPS", "60 FPS", "30 FPS"],
        index_of_fps(state.max_fps),
    );
    fps.set_tooltip_text(Some("Set the maximum frame rate"));
    grid.attach(
        &widgets::param_pill("media-playback-start-symbolic", &fps),
        2,
        0,
        1,
        1,
    );

    let rot = widgets::dropdown(
        &["Auto", "0°", "90°", "180°", "270°"],
        index_of_rotation(state.orientation),
    );
    rot.set_tooltip_text(Some("Choose the video orientation"));
    grid.attach(
        &widgets::param_pill("object-rotate-right-symbolic", &rot),
        0,
        1,
        1,
        1,
    );

    let renderer = widgets::dropdown(
        &["OpenGL ES 2", "OpenGL", "Vulkan (Wayland)", "Software"],
        index_of_renderer(state.renderer),
    );
    renderer.set_tooltip_text(Some("Choose the video rendering backend"));
    grid.attach(
        &widgets::param_pill("applications-graphics-symbolic", &renderer),
        1,
        1,
        2,
        1,
    );

    let (vsync, _, _) = widgets::icon_toggle("view-refresh-symbolic", "VSync");
    vsync.add_css_class("option-pill");
    vsync.set_active(state.vsync);
    vsync.set_tooltip_text(Some("Synchronize rendering with the display refresh rate"));
    actions.append(&vsync);

    let (unlock, _, _) = widgets::icon_toggle("preferences-system-symbolic", "Unlock");
    unlock.add_css_class("option-pill");
    unlock.set_active(state.unlock_codec);
    unlock.set_tooltip_text(Some("Request more frequent keyframes during streaming"));
    actions.append(&unlock);

    let bitrate_box = widgets::hbox(4);
    bitrate_box.add_css_class("slider-box");
    bitrate_box.set_hexpand(true);
    bitrate_box.append(&widgets::image("network-transmit-receive-symbolic", 13));
    let bitrate = widgets::scale(1.0, 50.0, 1.0, state.bitrate as f64);
    bitrate.set_tooltip_text(Some("Adjust video quality and bandwidth usage"));
    let bitrate_label = widgets::value_label(&format!("{}M", state.bitrate));
    bitrate_label.set_width_chars(4);
    bitrate_box.append(&bitrate);
    bitrate_box.append(&bitrate_label);
    actions.append(&bitrate_box);

    root.append(&grid);
    root.append(&actions);

    SharedParams {
        root,
        res_pill,
        res,
        codec,
        fps,
        rot,
        renderer,
        vsync,
        unlock,
        bitrate,
        bitrate_label,
        hid_keyboard,
        hid_mouse,
    }
}

fn quality_profile_dropdown(profile: QualityProfile) -> gtk::DropDown {
    widgets::dropdown(
        &["Custom", "Low", "Mid", "High", "Ultra", "Extreme"],
        profile.index(),
    )
}

fn build_shortcuts() -> (gtk::Box, Vec<gtk::Button>) {
    let card = widgets::hbox(6);
    card.add_css_class("card");
    card.add_css_class("shortcuts-card");
    card.append(&widgets::label_with_class("ALT+", "alt-label"));

    let grid = gtk::Grid::new();
    grid.set_column_spacing(4);
    grid.set_row_spacing(4);
    grid.set_column_homogeneous(true);
    grid.set_hexpand(true);

    let specs = [
        (
            "view-fullscreen-symbolic",
            "F",
            "Alt+F • Toggle Castdroid window fullscreen",
        ),
        ("go-home-symbolic", "H", "Alt+H • Home (keyevent 3)"),
        ("go-previous-symbolic", "B", "Alt+B • Back (keyevent 4)"),
        (
            "view-app-grid-symbolic",
            "S",
            "Alt+S • Recents (keyevent 187)",
        ),
        (
            "system-shutdown-symbolic",
            "P",
            "Alt+P • Power (keyevent 26)",
        ),
        (
            "object-rotate-right-symbolic",
            "R",
            "Alt+R • Rotate (wm user-rotation)",
        ),
        ("edit-paste-symbolic", "V", "Alt+V • Paste (keyevent 279)"),
        (
            "weather-clear-night-symbolic",
            "O",
            "Alt+O • Screen Off (keyevent 223)",
        ),
    ];

    let mut buttons = Vec::new();
    for (index, (icon, key, tip)) in specs.iter().enumerate() {
        // Compact icon + key glyph for each shortcut.
        let row = widgets::hbox(3);
        row.set_halign(gtk::Align::Center);
        row.append(&widgets::image(icon, 12));
        row.append(&widgets::label_with_class(key, "shortcut-key"));

        let button = gtk::Button::new();
        button.set_child(Some(&row));
        button.add_css_class("shortcut-btn");
        button.set_hexpand(true);
        button.set_tooltip_text(Some(tip));
        grid.attach(&button, index as i32, 0, 1, 1);
        buttons.push(button);
    }

    card.append(&grid);
    (card, buttons)
}

fn rgba_from_hex(hex: &str) -> gtk::gdk::RGBA {
    gtk::gdk::RGBA::parse(hex).unwrap_or_else(|_| gtk::gdk::RGBA::new(0.102, 0.102, 0.102, 1.0))
}

pub(super) fn index_of_resolution(value: u32) -> u32 {
    match value {
        1280 => 1,
        1920 => 2,
        2560 => 3,
        3840 => 4,
        1024 => 5,
        _ => 0,
    }
}

fn index_of_codec(codec: Codec) -> u32 {
    match codec {
        Codec::H264 => 0,
        Codec::H265 => 1,
        Codec::Av1 => 2,
    }
}

pub(super) fn index_of_fps(fps: Option<u32>) -> u32 {
    match fps {
        None => 0,
        Some(120) => 1,
        Some(90) => 2,
        Some(60) => 3,
        Some(30) => 4,
        _ => 0,
    }
}

fn index_of_rotation(rotation: Option<u32>) -> u32 {
    match rotation {
        None => 0,
        Some(0) => 1,
        Some(90) => 2,
        Some(180) => 3,
        Some(270) => 4,
        _ => 0,
    }
}

fn index_of_renderer(renderer: Renderer) -> u32 {
    match renderer {
        Renderer::OpenGles2 => 0,
        Renderer::OpenGl => 1,
        Renderer::Vulkan => 2,
        Renderer::Software => 3,
    }
}

fn index_of_aspect(aspect: &str) -> u32 {
    match aspect {
        "16:9" => 1,
        "4:3" => 2,
        "1:1" => 3,
        _ => 0,
    }
}
