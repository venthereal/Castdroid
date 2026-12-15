//! Right column: session behaviour toggles (including HID input), audio cycle
//! and the recording output path.

use gtk::prelude::*;

use crate::state::{AppState, AudioMode};
use crate::ui::widgets;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behavior {
    StayAwake,
    KeepActive,
    ScreenOff,
    AlwaysOnTop,
    Fullscreen,
    Borderless,
    SavePos,
    NoControl,
    Record,
}

impl Behavior {
    pub fn value(self, state: &AppState) -> bool {
        match self {
            Self::StayAwake => state.stay_awake,
            Self::KeepActive => state.keep_active,
            Self::ScreenOff => state.screen_off,
            Self::AlwaysOnTop => state.always_on_top,
            Self::Fullscreen => state.fullscreen,
            Self::Borderless => state.borderless,
            Self::SavePos => state.save_pos,
            Self::NoControl => state.no_control,
            Self::Record => state.record,
        }
    }

    pub fn set(self, state: &mut AppState, value: bool) {
        match self {
            Self::StayAwake => state.stay_awake = value,
            Self::KeepActive => state.keep_active = value,
            Self::ScreenOff => state.screen_off = value,
            Self::AlwaysOnTop => state.always_on_top = value,
            Self::Fullscreen => state.fullscreen = value,
            Self::Borderless => state.borderless = value,
            Self::SavePos => state.save_pos = value,
            Self::NoControl => state.set_no_control(value),
            Self::Record => state.record = value,
        }
    }

    pub fn tooltip(self) -> &'static str {
        match self {
            Self::StayAwake => "Prevent the device from sleeping during the session",
            Self::KeepActive => "Keep the device powered on while casting",
            Self::ScreenOff => "Turn off the device display while casting",
            Self::AlwaysOnTop => "Keep the scrcpy window above other windows",
            Self::Fullscreen => "Open the scrcpy window in fullscreen mode",
            Self::Borderless => "Hide the scrcpy window frame",
            Self::SavePos => "Save window geometry to ~/.config/castdroid/config.toml",
            Self::NoControl => "View only; disables remote and HID keyboard/mouse input",
            Self::Record => "Save the session as a video file",
        }
    }
}

pub struct BehaviorUi {
    pub root: gtk::Box,
    pub buttons: Vec<(Behavior, gtk::Button)>,
    pub audio_button: gtk::Button,
    pub audio_icon: gtk::Image,
    pub audio_badge: gtk::Label,
    pub record_entry: gtk::Entry,
    pub record_browse: gtk::Button,
    pub hid_keyboard: gtk::ToggleButton,
    pub hid_mouse: gtk::ToggleButton,
    pub hid_hint: gtk::Label,
}

impl BehaviorUi {
    pub fn build(state: &AppState) -> Self {
        let root = widgets::vbox(10);
        root.set_hexpand(true);
        root.set_vexpand(true);
        root.set_valign(gtk::Align::Fill);

        let card = widgets::card();
        card.set_vexpand(true);
        card.set_valign(gtk::Align::Fill);

        let grid = gtk::Grid::new();
        grid.set_column_spacing(6);
        grid.set_row_spacing(6);
        grid.set_column_homogeneous(true);
        grid.set_hexpand(true);
        // Pills keep their compact height; the record row is pinned below.
        grid.set_valign(gtk::Align::Start);

        let specs = [
            (Behavior::StayAwake, "alarm-symbolic", "Stay Awake", 0, 0),
            (
                Behavior::KeepActive,
                "power-profile-performance-symbolic",
                "Keep Active",
                1,
                0,
            ),
            (
                Behavior::ScreenOff,
                "weather-clear-night-symbolic",
                "Screen Off",
                0,
                1,
            ),
            (Behavior::AlwaysOnTop, "go-top-symbolic", "On Top", 0, 3),
            (
                Behavior::Fullscreen,
                "view-fullscreen-symbolic",
                "Fullscreen",
                1,
                3,
            ),
            (
                Behavior::Borderless,
                "window-restore-symbolic",
                "Borderless",
                0,
                4,
            ),
            (
                Behavior::SavePos,
                "document-save-symbolic",
                "Save Pos",
                1,
                4,
            ),
            (
                Behavior::NoControl,
                "touch-disabled-symbolic",
                "No Touches",
                0,
                5,
            ),
            (Behavior::Record, "media-record-symbolic", "Record", 1, 5),
        ];

        let mut buttons = Vec::new();
        for (behavior, icon, text, column, row) in specs {
            let (button, image, _) = widgets::icon_button(icon, text);
            button.add_css_class("behavior-pill");
            button.set_hexpand(true);
            button.set_tooltip_text(Some(behavior.tooltip()));
            if behavior == Behavior::Record {
                image.add_css_class("status-error");
            }
            if behavior.value(state) {
                button.add_css_class("active");
            }
            grid.attach(&button, column, row, 1, 1);
            buttons.push((behavior, button));
        }

        // Audio cycle occupies the fourth slot.
        let audio_icon = widgets::image(state.audio.icon(), 14);
        let badge = widgets::label_with_class(state.audio.badge(), "badge");
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        let audio_row = widgets::hbox(6);
        audio_row.append(&audio_icon);
        audio_row.append(&widgets::label("Audio"));
        audio_row.append(&spacer);
        audio_row.append(&badge);
        let audio_button = gtk::Button::new();
        audio_button.set_child(Some(&audio_row));
        audio_button.add_css_class("behavior-pill");
        audio_button.set_hexpand(true);
        audio_button.set_tooltip_text(Some(
            "Cycle audio between device audio, microphone, and off",
        ));
        if state.audio != AudioMode::Off {
            audio_button.add_css_class("active");
        }
        grid.attach(&audio_button, 1, 1, 1, 1);

        // HID keyboard / mouse live in this panel next to the other flags.
        let (hid_keyboard, _, _) = widgets::icon_toggle("input-keyboard-symbolic", "HID Keyboard");
        hid_keyboard.add_css_class("behavior-pill");
        hid_keyboard.set_hexpand(true);
        hid_keyboard.set_active(state.hid_keyboard);
        hid_keyboard.set_tooltip_text(Some("Send keyboard input to the device using HID"));
        grid.attach(&hid_keyboard, 0, 2, 1, 1);

        let (hid_mouse, _, _) = widgets::icon_toggle("input-mouse-symbolic", "HID Mouse");
        hid_mouse.add_css_class("behavior-pill");
        hid_mouse.set_hexpand(true);
        hid_mouse.set_active(state.hid_mouse);
        hid_mouse.set_tooltip_text(Some("Send mouse input to the device using HID"));
        card.append(&grid);

        let hid_hint = widgets::label_with_class(
            "Keyboard and mouse controls disabled",
            "mono-small dim-label",
        );
        hid_hint.set_xalign(0.0);
        card.append(&hid_hint);

        let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        spacer.set_vexpand(true);
        card.append(&spacer);

        // Recording output path.
        let record_row = widgets::hbox(6);
        record_row.add_css_class("record-row");
        record_row.append(&widgets::image("folder-videos-symbolic", 14));
        let record_entry = gtk::Entry::new();
        record_entry.set_text(&state.record_path);
        record_entry.set_hexpand(true);
        record_entry.add_css_class("record-entry");
        record_entry.set_tooltip_text(Some(
            "Recording output file; automatic names are used in ~/videos/droidcast",
        ));
        record_row.append(&record_entry);
        let record_browse =
            widgets::icon_only_button("document-save-as-symbolic", "Choose recording output file");
        record_row.append(&record_browse);
        card.append(&record_row);

        root.append(&card);

        Self {
            root,
            buttons,
            audio_button,
            audio_icon,
            audio_badge: badge,
            record_entry,
            record_browse,
            hid_keyboard,
            hid_mouse,
            hid_hint,
        }
    }

    /// Reflect the active HID controls in the hint under the grid.
    pub fn sync_hid_hint(&self, state: &AppState) {
        let text = match (state.hid_keyboard, state.hid_mouse) {
            (true, true) => "Keyboard and mouse controls enabled",
            (true, false) => "Keyboard control enabled",
            (false, true) => "Mouse control enabled",
            (false, false) => "Keyboard and mouse controls disabled",
        };
        self.hid_hint.set_text(&text);
    }

    pub fn sync_behavior(&self, behavior: Behavior, active: bool) {
        if let Some((_, button)) = self.buttons.iter().find(|(b, _)| *b == behavior) {
            if active {
                button.add_css_class("active");
            } else {
                button.remove_css_class("active");
            }
        }
    }

    pub fn sync_audio(&self, mode: AudioMode) {
        self.audio_icon.set_icon_name(Some(mode.icon()));
        self.audio_badge.set_text(mode.badge());
        if mode == AudioMode::Off {
            self.audio_button.remove_css_class("active");
        } else {
            self.audio_button.add_css_class("active");
        }
    }
}
