//! Small builders shared by the UI modules.

use gtk::prelude::*;

pub fn image(name: &str, size: i32) -> gtk::Image {
    let image = gtk::Image::from_icon_name(name);
    image.set_pixel_size(size);
    image
}

pub fn label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label
}

pub fn label_with_class(text: &str, class: &str) -> gtk::Label {
    let label = label(text);
    label.add_css_class(class);
    label
}

pub fn hbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

pub fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

pub fn card() -> gtk::Box {
    let card = vbox(10);
    card.add_css_class("card");
    card
}

pub fn separator() -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("separator-line");
    line.set_size_request(-1, 1);
    line
}

/// A flat button with an icon and a text label.
pub fn icon_button(icon: &str, text: &str) -> (gtk::Button, gtk::Image, gtk::Label) {
    let image = image(icon, 14);
    let label = label(text);
    let row = hbox(6);
    row.append(&image);
    row.append(&label);
    let button = gtk::Button::new();
    button.set_child(Some(&row));
    (button, image, label)
}

/// A toggle button with an icon and a text label.
pub fn icon_toggle(icon: &str, text: &str) -> (gtk::ToggleButton, gtk::Image, gtk::Label) {
    let image = image(icon, 14);
    let label = label(text);
    let row = hbox(6);
    row.append(&image);
    row.append(&label);
    let button = gtk::ToggleButton::new();
    button.set_child(Some(&row));
    (button, image, label)
}

pub fn icon_only_button(icon: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_child(Some(&image(icon, 14)));
    button.add_css_class("icon-button");
    button.set_tooltip_text(Some(tooltip));
    button
}

pub fn dropdown(items: &[&str], selected: u32) -> gtk::DropDown {
    let dropdown = gtk::DropDown::from_strings(items);
    dropdown.set_selected(selected);
    dropdown.set_hexpand(true);
    dropdown
}

/// Wrap a dropdown with a symbolic icon, matching the compact prototype pills.
pub fn param_pill(icon: &str, widget: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = hbox(5);
    row.add_css_class("param-pill");
    row.append(&image(icon, 13));
    row.append(widget);
    row
}

pub fn scale(min: f64, max: f64, step: f64, value: f64) -> gtk::Scale {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, step);
    scale.set_value(value);
    scale.set_draw_value(false);
    scale.set_hexpand(true);
    scale.set_valign(gtk::Align::Center);
    scale
}

/// Small monospace readout used next to sliders.
pub fn value_label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("value-label");
    label.set_width_chars(5);
    label.set_xalign(1.0);
    label
}
