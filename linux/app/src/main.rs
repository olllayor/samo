//! samo for the Linux desktop.
//!
//! Everything that happens arrives as a [`Msg`] in one queue: key presses, sound, recognized text, clicks in the window.
//! [`controller::Controller`] takes them one by one on the main thread, so nothing in it needs a lock.

mod bar;
mod clipboard;
mod controller;
mod keys;
mod models;
mod recorder;
mod store;
mod usage;
mod window;

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};

use store::{Dictation, Settings};

pub const APP_ID: &str = "io.github.olllayor.samo";

const SIGTERM: i32 = 15;

pub enum Msg {
    Key(keys::KeyEvent),
    TapExpired,
    /// From the speech core.
    Speech(samo_core::Event),
    MicrophoneLive(u64),
    MicrophoneFailed(u64, String),
    /// Loudness of the last 20 ms.
    Level(u64, f32),
    /// The microphone had enough time to hand over the last words.
    MicrophoneLate(u64),
    ClipboardSet(Result<(), String>),
    Download(f64),
    Downloaded(Result<(), String>),
    Bar(bar::Click),
    /// Every few seconds: is there something to tell?
    ReportUse,
    // from the window
    Edit(Box<dyn FnOnce(&mut Settings) + Send>),
    Copy(String),
    Forget(Dictation),
    ForgetAll,
    TryAgain,
}

/// Puts messages in the queue, from any thread.
#[derive(Clone)]
pub struct Outbox(async_channel::Sender<Msg>);

impl Outbox {
    pub fn send(&self, msg: Msg) {
        let _ = self.0.try_send(msg); // fails only when samo is quitting
    }

    pub fn send_later(&self, after: std::time::Duration, msg: Msg) {
        let out = self.clone();
        glib::timeout_add_local_once(after, move || out.send(msg));
    }
}

fn main() -> glib::ExitCode {
    let background = std::env::args().any(|a| a == "--background");
    let app = libadwaita::Application::builder().application_id(APP_ID).build();
    let window: Rc<RefCell<Option<libadwaita::ApplicationWindow>>> = Rc::default();
    // opening samo again, while it runs, only shows its window
    app.connect_activate(move |app| {
        if let Some(w) = window.borrow().as_ref() {
            w.present();
            return;
        }
        let (tx, rx) = async_channel::unbounded();
        let out = Outbox(tx);
        let settings = Settings::load();
        let ui = window::Ui::new(app, &settings, out.clone());
        // the second: after an update from a version that shared nothing, the user has to hear about it
        if !background || (settings.share_use.is_none() && samo_core::usage::url().is_some()) {
            ui.window.present();
        }
        *window.borrow_mut() = Some(ui.window.clone());
        let quit = gio::ActionEntry::builder("quit").activate(|app: &libadwaita::Application, _, _| app.quit()).build();
        app.add_action_entries([quit]);
        app.set_accels_for_action("app.quit", &["<Control>q"]);
        // the system ends samo this way when the user logs out
        let quitting = app.clone();
        glib_unix::unix_signal_add_local(SIGTERM, move || {
            quitting.quit();
            glib::ControlFlow::Continue
        });
        let mut controller = controller::Controller::new(settings, ui, out);
        let usage = controller.usage.clone();
        app.connect_shutdown(move |_| usage.close());
        let hold = app.hold(); // closing the window does not end samo
        glib::spawn_future_local(async move {
            let _hold = hold;
            while let Ok(msg) = rx.recv().await {
                controller.handle(msg);
            }
        });
    });
    app.run_with_args(&std::env::args().take(1).collect::<Vec<_>>())
}
