//! Real-time, colourised terminal drawer for adb/scrcpy output.

use gtk::prelude::*;

use crate::backend::LogLevel;
use crate::ui::widgets;

pub struct LogView {
    pub root: gtk::Box,
    pub text_view: gtk::TextView,
    pub buffer: gtk::TextBuffer,
    pub clear_button: gtk::Button,
    pub close_button: gtk::Button,
    pub auto_close_label: gtk::Label,
}

impl LogView {
    pub fn new() -> Self {
        let buffer = gtk::TextBuffer::new(None::<&gtk::TextTagTable>);
        install_tags(&buffer);

        let text_view = gtk::TextView::with_buffer(&buffer);
        text_view.set_editable(false);
        text_view.set_cursor_visible(false);
        text_view.set_monospace(true);
        text_view.set_wrap_mode(gtk::WrapMode::WordChar);
        text_view.set_top_margin(4);
        text_view.set_bottom_margin(4);
        text_view.set_left_margin(6);
        text_view.set_right_margin(6);
        text_view.add_css_class("log-view");

        let scrolled = gtk::ScrolledWindow::new();
        scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scrolled.set_min_content_height(150);
        scrolled.set_max_content_height(220);
        scrolled.set_vexpand(true);
        scrolled.set_child(Some(&text_view));

        let header = widgets::hbox(6);
        header.add_css_class("log-header");
        header.append(&widgets::label_with_class(
            "castdroid · session log",
            "log-title",
        ));

        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        header.append(&spacer);

        let clear_button = gtk::Button::with_label("Clear");
        clear_button.add_css_class("flat");
        clear_button.add_css_class("mono-small");
        clear_button.set_tooltip_text(Some("Clear log output"));
        header.append(&clear_button);

        let auto_close_label = widgets::label_with_class("Auto-close in 10s", "log-auto-close");
        auto_close_label.set_visible(false);
        header.append(&auto_close_label);

        let close_button = gtk::Button::new();
        close_button.set_child(Some(&widgets::image("window-close-symbolic", 12)));
        close_button.add_css_class("flat");
        close_button.add_css_class("icon-button");
        close_button.set_tooltip_text(Some("Hide log drawer"));
        header.append(&close_button);

        let root = widgets::vbox(0);
        root.add_css_class("log-drawer");
        root.append(&header);
        root.append(&scrolled);

        Self {
            root,
            text_view,
            buffer,
            clear_button,
            close_button,
            auto_close_label,
        }
    }

    pub fn append(&self, level: LogLevel, text: &str) {
        let tag = match level {
            LogLevel::Info => "info",
            LogLevel::Command => "cmd",
            LogLevel::Success => "ok",
            LogLevel::Warn => "warn",
            LogLevel::Error => "err",
            LogLevel::Stat => "stat",
        };

        let mut end = self.buffer.end_iter();
        self.buffer
            .insert_with_tags_by_name(&mut end, &format!("{text}\n"), &[tag]);

        // Keep memory bounded during long sessions.
        if self.buffer.line_count() > 1200 {
            if let Some(mut cut) = self.buffer.iter_at_line(200) {
                let mut start = self.buffer.start_iter();
                self.buffer.delete(&mut start, &mut cut);
            }
        }

        self.scroll_to_end();
    }

    pub fn clear(&self) {
        self.buffer.set_text("");
    }

    pub fn scroll_to_end(&self) {
        let mut end = self.buffer.end_iter();
        self.text_view
            .scroll_to_iter(&mut end, 0.0, false, 0.0, 1.0);
    }
}

fn install_tags(buffer: &gtk::TextBuffer) {
    let _ = buffer.create_tag(Some("info"), &[("foreground", &"#d6d6da")]);
    let _ = buffer.create_tag(
        Some("cmd"),
        &[("foreground", &"#7cc7ff"), ("weight", &700i32)],
    );
    let _ = buffer.create_tag(Some("ok"), &[("foreground", &"#57d38c")]);
    let _ = buffer.create_tag(Some("warn"), &[("foreground", &"#f5c211")]);
    let _ = buffer.create_tag(Some("err"), &[("foreground", &"#ff6b6b")]);
    let _ = buffer.create_tag(Some("stat"), &[("foreground", &"#9aa0a6")]);
}
