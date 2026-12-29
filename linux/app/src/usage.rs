//! Tells TelemetryDeck, once a day at most, that samo was used. Only if the user agreed.
//! What is sent: core/src/usage.rs.

use gtk4::glib;
use serde::{Deserialize, Serialize};

use crate::{Msg, Outbox, models, store};

/// Exists while the user agrees.
#[derive(Serialize, Deserialize)]
pub struct Record {
    id: String,
    /// The last day that was counted, in UTC as TelemetryDeck's days are.
    day: Option<String>,
}

pub struct Usage {
    record: Option<Record>,
    sending: bool,
    out: Outbox,
}

impl Usage {
    pub fn load(out: Outbox) -> Usage {
        Usage { record: store::load_usage(), sending: false, out }
    }

    /// The user's answer, at the start and when it changes. Without a yes the id is forgotten.
    pub fn allow(&mut self, yes: bool) {
        if !yes {
            if self.record.take().is_some() {
                self.save();
            }
            return;
        }
        if self.record.is_none() {
            self.record = Some(Record { id: glib::uuid_string_random().into(), day: None });
            self.save();
        }
        if self.record.as_ref().is_some_and(|r| r.day.is_none()) {
            self.used(); // the install
        }
    }

    /// samo was used now. If the message doesn't get through, the next use tries again.
    pub fn used(&mut self) {
        let (Some(record), Some(url)) = (&self.record, samo_core::usage::url()) else { return };
        let Some(now) = glib::DateTime::now_utc().ok().and_then(|t| t.format("%Y-%m-%dT%H:%M:%SZ").ok()) else { return };
        let day = now[..10].to_string();
        if self.sending || record.day.as_ref() == Some(&day) {
            return;
        }
        self.sending = true;
        let message = samo_core::usage::message(&record.id, record.day.is_none(), &now, &system());
        let (id, out) = (record.id.clone(), self.out.clone());
        std::thread::spawn(move || {
            let sent = models::agent().post(url).header("Content-Type", "application/json; charset=utf-8").send(message);
            out.send(Msg::UsageSent { id, day: sent.is_ok().then_some(day) });
        });
    }

    /// `day` is None when it did not get through.
    pub fn sent(&mut self, id: &str, day: Option<String>) {
        self.sending = false;
        // the user may have said no, or no and yes again, in the meantime
        if let (Some(record), Some(day)) = (self.record.as_mut().filter(|r| r.id == id), day) {
            record.day = Some(day);
            self.save();
        }
    }

    fn save(&self) {
        if let Err(e) = store::save_usage(self.record.as_ref()) {
            eprintln!("samo: the usage count could not be saved: {e}");
        }
    }
}

/// Like "Ubuntu 24.04".
fn system() -> String {
    let part = |key: &str| glib::os_info(key).unwrap_or_default();
    format!("{} {}", part("NAME"), part("VERSION_ID")).trim().into()
}
