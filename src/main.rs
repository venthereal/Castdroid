//! Castdroid — a compact GTK4 + Libadwaita controller for scrcpy and adb.

mod adb;
mod backend;
mod config;
mod recording;
mod scrcpy;
mod scrcpy_install;
mod session;
mod state;
mod ui;

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use libadwaita as adw;

fn main() -> gtk::glib::ExitCode {
    let application = adw::Application::builder()
        .application_id("io.github.castdroid.Castdroid")
        .build();

    let slot: Rc<RefCell<Option<Rc<ui::AppUi>>>> = Rc::new(RefCell::new(None));
    let slot_activate = Rc::clone(&slot);

    application.connect_activate(move |application| {
        if let Some(ui) = slot_activate.borrow().as_ref() {
            ui.window.present();
            return;
        }

        let config = config::Config::load();
        let (tx, rx) = async_channel::unbounded();
        let ui = ui::AppUi::build(application, &config, tx, rx);
        ui.window.present();
        *slot_activate.borrow_mut() = Some(ui);
    });

    application.run()
}
