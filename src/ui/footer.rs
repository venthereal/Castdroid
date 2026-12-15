//! Bottom action bar and the collapsible log drawer.

use gtk::prelude::*;

use crate::ui::log_view::LogView;
use crate::ui::widgets;

pub struct FooterUi {
    pub root: gtk::Box,
    pub cli_label: gtk::Label,
    pub copy_button: gtk::Button,
    pub log_toggle: gtk::Button,
    pub log_dot: gtk::Box,
    pub cast_button: gtk::Button,
    pub cast_icon: gtk::Image,
    pub cast_label: gtk::Label,
    pub log_revealer: gtk::Revealer,
    pub log_view: LogView,
}

impl FooterUi {
    pub fn build() -> Self {
        let root = widgets::hbox(6);
        root.add_css_class("footer");

        // --- Live CLI pill ---------------------------------------------
        let cli_pill = widgets::hbox(6);
        cli_pill.add_css_class("cli-pill");
        cli_pill.set_hexpand(true);
        cli_pill.append(&widgets::label_with_class("$", "cli-prompt"));

        let cli_label = gtk::Label::new(Some("scrcpy"));
        cli_label.add_css_class("cli-label");
        cli_label.set_xalign(0.0);
        cli_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        cli_label.set_selectable(true);
        cli_label.set_hexpand(true);
        cli_pill.append(&cli_label);

        let copy_button = widgets::icon_only_button("edit-copy-symbolic", "Copy CLI Command");
        cli_pill.append(&copy_button);

        // --- Log toggle with unseen-output dot -------------------------
        let log_toggle =
            widgets::icon_only_button("utilities-terminal-symbolic", "Toggle Terminal Log");
        let log_dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        log_dot.add_css_class("log-dot");
        log_dot.set_halign(gtk::Align::End);
        log_dot.set_valign(gtk::Align::Start);
        log_dot.set_margin_top(3);
        log_dot.set_margin_end(3);
        log_dot.set_can_target(false);
        log_dot.set_visible(false);

        let log_overlay = gtk::Overlay::new();
        log_overlay.set_child(Some(&log_toggle));
        log_overlay.add_overlay(&log_dot);

        // --- Cast / Stop -----------------------------------------------
        let (cast_button, cast_icon, cast_label) =
            widgets::icon_button("media-playback-start-symbolic", "Cast");
        cast_button.add_css_class("cast-button");
        cast_button.set_size_request(108, -1);
        cast_button.set_tooltip_text(Some("Start scrcpy session"));

        root.append(&cli_pill);
        root.append(&log_overlay);
        root.append(&cast_button);

        let log_view = LogView::new();
        let log_revealer = gtk::Revealer::new();
        log_revealer.set_transition_type(gtk::RevealerTransitionType::SlideUp);
        log_revealer.set_transition_duration(180);
        log_revealer.set_child(Some(&log_view.root));
        // Keep the drawer fully out of the layout while closed: an unrevealed
        // GtkRevealer can still reserve its natural height on first map, which
        // would leave a gap between the workspace and the action bar.
        log_revealer.set_reveal_child(false);
        log_revealer.set_visible(false);

        Self {
            root,
            cli_label,
            copy_button,
            log_toggle,
            log_dot,
            cast_button,
            cast_icon,
            cast_label,
            log_revealer,
            log_view,
        }
    }

    pub fn set_cli(&self, text: &str) {
        self.cli_label.set_text(text);
        self.cli_label.set_tooltip_text(Some(text));
    }

    pub fn set_running(&self, running: bool) {
        if running {
            self.cast_icon
                .set_icon_name(Some("media-playback-stop-symbolic"));
            self.cast_label.set_text("Stop");
            self.cast_button.add_css_class("running");
            self.cast_button
                .set_tooltip_text(Some("Stop the scrcpy session"));
        } else {
            self.cast_icon
                .set_icon_name(Some("media-playback-start-symbolic"));
            self.cast_label.set_text("Cast");
            self.cast_button.remove_css_class("running");
            self.cast_button
                .set_tooltip_text(Some("Start scrcpy session"));
        }
    }

    pub fn set_log_visible(&self, visible: bool) {
        if visible {
            self.log_dot.set_visible(false);
            self.log_revealer.set_visible(true);
            self.log_revealer.set_reveal_child(true);
        } else {
            self.log_revealer.set_reveal_child(false);
            // Hide only after the slide-down transition finished.
            let revealer = self.log_revealer.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(220), move || {
                if !revealer.reveals_child() {
                    revealer.set_visible(false);
                }
            });
        }
    }

    pub fn set_auto_close_text(&self, text: &str, visible: bool) {
        self.log_view.auto_close_label.set_text(text);
        self.log_view.auto_close_label.set_visible(visible);
    }

    pub fn log_visible(&self) -> bool {
        self.log_revealer.is_visible() && self.log_revealer.reveals_child()
    }

    pub fn mark_unseen(&self) {
        if !self.log_visible() {
            self.log_dot.set_visible(true);
        }
    }
}
