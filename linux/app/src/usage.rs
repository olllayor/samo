//! Sends what core/src/usage.rs counted, and notices when samo freezes.

use std::sync::{Arc, mpsc};
use std::time::Duration;

use gtk4::glib;
use samo_core::usage::{self, Usage};

use crate::models;

/// Sends what there is to tell, if anything.
pub fn send(usage: &Arc<Usage>) {
    let Some(url) = usage::url() else { return };
    let Some(message) = usage.next(&system(), &region()) else { return };
    let usage = usage.clone();
    std::thread::spawn(move || {
        let answer = models::agent().post(url).header("Content-Type", "application/json; charset=utf-8").send(message);
        usage.sent(answer.is_ok());
    });
}

/// Every few seconds, asks the main thread for a sign of life. Sleep of the computer does not count.
pub fn watch_for_freezes(usage: Arc<Usage>) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let (alive, sign) = mpsc::channel();
            glib::MainContext::default().invoke(move || _ = alive.send(()));
            if sign.recv_timeout(Duration::from_secs(2)).is_err() {
                usage.froze();
                if sign.recv().is_err() {
                    return; // samo is quitting
                }
            }
        }
    });
}

/// Like "Ubuntu 24.04".
fn system() -> String {
    let part = |key: &str| glib::os_info(key).unwrap_or_default();
    format!("{} {}", part("NAME"), part("VERSION_ID")).trim().into()
}

/// The UZ in "uz_UZ.UTF-8", or "".
fn region() -> String {
    let names = glib::language_names_with_category("LC_TIME");
    names.iter().find_map(|n| n.split_once('_')).map(|(_, r)| r.chars().take(2).collect()).unwrap_or_default()
}
