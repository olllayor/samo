//! What samo tells TelemetryDeck, unless the user turns it off. This is all of it.
//!
//! samo counts on this computer and sends the totals of a day once that day is over. Three things are told at once,
//! each of them only the first time: that there is a new user, that samo was used today, and the steps of the setup.
//! The apps do the sending: they ask [`Usage::next`] for a message every few seconds and report back with
//! [`Usage::sent`].

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// From https://dashboard.telemetrydeck.com. They only say where the counts belong, so they need not be secret.
/// While one is empty, samo neither counts nor sends.
const APP_ID: &str = "F2FAAD37-9676-4142-93E7-C62214FEE639";
const NAMESPACE: &str = "com.samo";

/// Everything that is counted. docs/privacy.md explains each: change both together.
const COUNTS: [&str; 16] = [
    "dictations", "handsFree", "voiceEdits", "pastedAgain", "cancelled", "nothingHeard",
    "slowResults", // the text took more than a second
    "freezesIdle", "freezesListening", "freezesWriting", // samo did not react for two seconds
    "unexpectedQuits", // it crashed, was forced to quit, or the computer lost power
    "microphoneFailures", "recognitionFailures", "voiceEditFailures", "downloadFailures",
    "copiedInstead", // the text did not go into the app, for example because of a password field
];
/// What a new user gets done, once each. The Mac has no "key", Linux no "microphone" and "accessibility".
const STEPS: [&str; 5] = ["microphone", "accessibility", "key", "language", "dictation"];

/// Between the notice about sharing and the first message, so that there is time to turn it off.
const GRACE: Duration = Duration::from_secs(60);
/// After a message that did not get through.
const PAUSE: Duration = Duration::from_secs(10 * 60);
/// Without the internet for longer than this, the oldest days are dropped.
const MOST_DAYS: usize = 30;

/// Where to send it, if this copy of samo can count at all.
pub fn url() -> Option<String> {
    (!APP_ID.is_empty() && !NAMESPACE.is_empty()).then(|| format!("https://nom.telemetrydeck.com/v3/{NAMESPACE}/"))
}

/// The file. It exists while sharing is on.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    /// Random. The same one every day, or a month's users could not be counted.
    id: String,
    /// The install was told.
    installed: bool,
    /// The last day whose use was told. Days are in UTC, as TelemetryDeck's are.
    told: String,
    /// The steps that are done, and whether that was told.
    steps: BTreeMap<String, bool>,
    /// Days that were not told yet.
    days: BTreeMap<String, Day>,
    /// The process id of the samo that is open, or ended without saying so. 0: it ended well.
    open: u32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Day {
    /// When something was last counted.
    last: String,
    counts: BTreeMap<String, u32>,
}

struct Inner {
    record: Option<Record>,
    /// What the record becomes if the message on its way gets through.
    sending: Option<Sending>,
    wait_until: Option<Instant>,
    doing: &'static str,
}

struct Sending {
    id: String,
    used: Option<String>,
    steps: Vec<String>,
    days: Vec<String>,
}

/// May be used from any thread.
pub struct Usage {
    file: PathBuf,
    inner: Mutex<Inner>,
}

impl Usage {
    /// `alone`: no other copy of samo was running a moment ago, so if the file says that samo is open, it did not end well.
    pub fn open(file: PathBuf, alone: bool) -> Usage {
        let record = read(&file);
        let was_open = record.as_ref().is_some_and(|r| r.open != 0);
        // nothing sent yet: samo may have been closed within the first minute
        let wait_until = record.as_ref().filter(|r| !r.installed).map(|_| Instant::now() + GRACE);
        let inner = Inner { record, sending: None, wait_until, doing: "freezesIdle" };
        let usage = Usage { file, inner: Mutex::new(inner) };
        if was_open && alone {
            usage.count("unexpectedQuits");
        }
        usage.edit(|r| r.open = std::process::id());
        usage
    }

    /// samo ends as it should.
    pub fn close(&self) {
        // after an update the new samo may have taken over the file already
        if read(&self.file).is_some_and(|r| r.open == std::process::id()) {
            self.edit(|r| r.open = 0);
        }
    }

    /// Whether samo may share. The apps say yes when they have shown the notice about it, and no when the user turns it
    /// off. Then everything is forgotten.
    pub fn allow(&self, yes: bool) {
        let mut inner = self.lock();
        if yes && inner.record.is_none() && url().is_some() {
            let id = random_id();
            inner.wait_until = Some(Instant::now() + GRACE);
            inner.record = id.map(|id| Record { id, open: std::process::id(), ..Record::default() });
            self.save(&inner);
        } else if !yes && inner.record.take().is_some() {
            self.save(&inner);
        }
    }

    /// One more of `COUNTS`.
    pub fn count(&self, what: &str) {
        self.count_at(what, &now());
    }

    fn count_at(&self, what: &str, now: &str) {
        debug_assert!(COUNTS.contains(&what), "{what} is not listed");
        if !COUNTS.contains(&what) {
            return;
        }
        self.edit(|r| {
            let day = r.days.entry(day(now).into()).or_default();
            day.last = now.into();
            *day.counts.entry(what.into()).or_default() += 1;
            while r.days.len() > MOST_DAYS {
                r.days.pop_first();
            }
        });
        if what == "dictations" {
            self.step("dictation");
        }
    }

    /// One of `STEPS` is done. Only the first time counts, so it may be said again and again.
    pub fn step(&self, what: &str) {
        debug_assert!(STEPS.contains(&what), "{what} is not listed");
        let new = self.lock().record.as_ref().is_some_and(|r| !r.steps.contains_key(what));
        if new && STEPS.contains(&what) {
            self.edit(|r| {
                r.steps.insert(what.into(), false);
            });
        }
    }

    /// 0: idle, 1: listening, 2: writing. For `froze`.
    pub fn doing(&self, what: u8) {
        self.lock().doing = match what {
            1 => "freezesListening",
            2 => "freezesWriting",
            _ => "freezesIdle",
        };
    }

    /// The app does not react. Saved at once, because the user may be about to force it to quit.
    pub fn froze(&self) {
        let what = self.lock().doing;
        self.count(what);
    }

    /// The next message as JSON, if there is something to tell. `sent` has to follow.
    ///
    /// - `system`: like "macOS 15.2"
    /// - `region`: the country the user chose in the system's settings, like "UZ", or ""
    pub fn next(&self, system: &str, region: &str) -> Option<String> {
        self.next_at(system, region, &now())
    }

    fn next_at(&self, system: &str, region: &str, now: &str) -> Option<String> {
        let mut inner = self.lock();
        if inner.sending.is_some() || inner.wait_until.is_some_and(|t| Instant::now() < t) {
            return None;
        }
        let r = inner.record.as_ref()?;
        let today = day(now);
        let mut events = vec![];
        let mut tell = |kind: &str, time: &str, counts: &BTreeMap<String, u32>| {
            let mut event = json!({
                "appID": APP_ID,
                "clientUser": r.id,
                "receivedAt": time,
                "type": kind,
                "isTestMode": if cfg!(debug_assertions) { "true" } else { "false" },
                "TelemetryDeck.AppInfo.version": env!("CARGO_PKG_VERSION"),
                "TelemetryDeck.Device.operatingSystem": if cfg!(target_os = "macos") { "macOS" } else { "Linux" },
                "TelemetryDeck.Device.systemVersion": system,
                "TelemetryDeck.UserPreference.region": region,
            });
            for (name, n) in counts {
                event[format!("Samo.Count.{name}")] = json!(n);
            }
            if let Some(n) = counts.get("dictations") {
                event["floatValue"] = json!(n); // the one number TelemetryDeck's own charts add up
            }
            events.push(event);
        };
        let none = BTreeMap::new();
        if !r.installed {
            tell("TelemetryDeck.Acquisition.newInstallDetected", now, &none); // its charts of new users look for this name
        }
        let steps: Vec<_> = r.steps.iter().filter(|(_, told)| !**told).map(|(name, _)| name.clone()).collect();
        for step in &steps {
            tell(&format!("Setup.{step}Done"), now, &none);
        }
        let mut used = None;
        for (d, day) in &r.days {
            // earlier days are left when there was no internet
            if *d > r.told && day.counts.contains_key("dictations") {
                tell("App.usedToday", &day.last, &none);
                used = Some(d.clone());
            }
        }
        let days: Vec<_> = r.days.keys().filter(|d| d.as_str() < today).cloned().collect();
        for d in &days {
            tell("App.dayDone", &r.days[d].last, &r.days[d].counts);
        }
        if events.is_empty() {
            return None;
        }
        let sending = Sending { id: r.id.clone(), used, steps, days };
        inner.sending = Some(sending);
        Some(Value::Array(events).to_string())
    }

    /// Whether the message of `next` got through. If not, it is told again later.
    pub fn sent(&self, done: bool) {
        let mut inner = self.lock(); // until the end, or `next` could tell the same again
        let Some(s) = inner.sending.take() else { return };
        if !done {
            inner.wait_until = Some(Instant::now() + PAUSE);
            return;
        }
        // another id: sharing was turned off and on again in the meantime
        let Some(r) = inner.record.as_mut().filter(|r| r.id == s.id) else { return };
        r.installed = true;
        if let Some(day) = s.used {
            r.told = day;
        }
        for step in s.steps {
            r.steps.insert(step, true);
        }
        r.days.retain(|d, _| !s.days.contains(d));
        self.save(&inner);
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn edit(&self, change: impl FnOnce(&mut Record)) {
        let mut inner = self.lock();
        if let Some(r) = &mut inner.record {
            change(r);
            self.save(&inner);
        }
    }

    fn save(&self, inner: &Inner) {
        let done = match &inner.record {
            Some(r) => write(&self.file, r),
            None => fs::remove_file(&self.file),
        };
        if let Err(e) = done {
            eprintln!("samo: {}: {e}", self.file.display());
        }
    }
}

fn read(file: &Path) -> Option<Record> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// Never half written, and only this user can read it.
fn write(file: &Path, record: &Record) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let part = file.with_extension("json.part");
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&part)?;
    f.write_all(&serde_json::to_vec_pretty(record)?)?;
    fs::rename(&part, file)
}

fn random_id() -> Option<String> {
    let mut bytes = [0; 16];
    io::Read::read_exact(&mut fs::File::open("/dev/urandom").ok()?, &mut bytes).ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// 2026-12-29T10:15:00Z → 2026-12-29
fn day(time: &str) -> &str {
    &time[..10]
}

fn now() -> String {
    time(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

/// Seconds since 1970 as 2026-12-29T10:15:00Z.
fn time(seconds: u64) -> String {
    let (mut day, s) = (seconds / 86_400, seconds % 86_400);
    let leap = |y: u64| y.is_multiple_of(4) && !y.is_multiple_of(100) || y.is_multiple_of(400);
    let mut year = 1970;
    while day >= 365 + u64::from(leap(year)) {
        day -= 365 + u64::from(leap(year));
        year += 1;
    }
    let mut month = 0;
    let lengths = [31, 28 + u64::from(leap(year)), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    while day >= lengths[month] {
        day -= lengths[month];
        month += 1;
    }
    format!("{year}-{:02}-{:02}T{:02}:{:02}:{:02}Z", month + 1, day + 1, s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONDAY: &str = "2026-12-28T09:00:00Z";
    const TUESDAY: &str = "2026-12-29T10:15:00Z";

    fn file(name: &str) -> PathBuf {
        let file = std::env::temp_dir().join(format!("samo-usage-{name}-{}.json", std::process::id()));
        let _ = fs::remove_file(&file);
        file
    }

    /// Allowed, and the first minute is over.
    fn start(u: &Usage) {
        u.allow(true);
        u.lock().wait_until = None;
    }

    fn next(u: &Usage, now: &str) -> Vec<Value> {
        u.next_at("Ubuntu 24.04", "UZ", now).map_or(vec![], |m| serde_json::from_str(&m).unwrap())
    }

    fn kinds(events: &[Value]) -> Vec<&str> {
        events.iter().map(|e| e["type"].as_str().unwrap()).collect()
    }

    #[test]
    fn nothing_while_it_is_off() {
        let f = file("no");
        let u = Usage::open(f.clone(), true);
        u.count("dictations");
        u.froze();
        assert!(next(&u, TUESDAY).is_empty() && !f.exists());
        start(&u);
        u.count("dictations");
        assert!(f.exists() && !next(&u, TUESDAY).is_empty());
        u.allow(false);
        u.sent(true);
        assert!(next(&u, TUESDAY).is_empty() && !f.exists());
    }

    #[test]
    fn leaves_time_to_turn_it_off() {
        let f = file("grace");
        let u = Usage::open(f.clone(), true);
        u.allow(true);
        assert!(next(&u, MONDAY).is_empty());
        u.lock().wait_until = Some(Instant::now());
        assert!(!next(&u, MONDAY).is_empty());
        let again = Usage::open(f.clone(), false);
        assert!(next(&again, MONDAY).is_empty());
        fs::remove_file(f).unwrap();
    }

    #[test]
    fn tells_each_thing_once() {
        let f = file("once");
        let u = Usage::open(f.clone(), true);
        start(&u);
        u.step("microphone");
        assert_eq!(kinds(&next(&u, MONDAY)), ["TelemetryDeck.Acquisition.newInstallDetected", "Setup.microphoneDone"]);
        assert!(next(&u, MONDAY).is_empty()); // one at a time
        u.sent(true);
        u.step("microphone");
        assert!(next(&u, MONDAY).is_empty());

        u.count_at("dictations", MONDAY);
        u.count_at("dictations", MONDAY);
        u.count_at("cancelled", MONDAY);
        assert_eq!(kinds(&next(&u, MONDAY)), ["Setup.dictationDone", "App.usedToday"]);
        u.sent(true);
        u.count_at("dictations", MONDAY);
        assert!(next(&u, MONDAY).is_empty());

        // a restart in between changes nothing
        u.close();
        let u = Usage::open(f.clone(), true);
        let events = next(&u, TUESDAY);
        assert_eq!(kinds(&events), ["App.dayDone"]);
        assert_eq!(events[0]["receivedAt"], MONDAY);
        assert_eq!(events[0]["Samo.Count.dictations"], 3);
        assert_eq!(events[0]["Samo.Count.cancelled"], 1);
        assert_eq!(events[0]["Samo.Count.unexpectedQuits"], Value::Null);
        u.sent(true);
        assert!(next(&u, TUESDAY).is_empty());
        fs::remove_file(f).unwrap();
    }

    #[test]
    fn tries_again_after_a_failure() {
        let f = file("again");
        let u = Usage::open(f.clone(), true);
        start(&u);
        assert_eq!(next(&u, MONDAY).len(), 1);
        u.sent(false);
        assert!(next(&u, MONDAY).is_empty()); // not at once
        u.lock().wait_until = None;
        assert_eq!(next(&u, MONDAY).len(), 1);
        fs::remove_file(f).unwrap();
    }

    #[test]
    fn days_without_internet_are_told_later() {
        let f = file("offline");
        let u = Usage::open(f.clone(), true);
        start(&u);
        next(&u, MONDAY);
        u.sent(true);
        u.count_at("dictations", MONDAY);
        u.count_at("dictations", TUESDAY);
        let events = next(&u, TUESDAY);
        assert_eq!(kinds(&events), ["Setup.dictationDone", "App.usedToday", "App.usedToday", "App.dayDone"]);
        assert_eq!((&events[1]["receivedAt"], &events[2]["receivedAt"]), (&json!(MONDAY), &json!(TUESDAY)));
        u.sent(true);
        assert!(next(&u, TUESDAY).is_empty());
        fs::remove_file(f).unwrap();
    }

    #[test]
    fn an_old_copy_does_not_close_a_new_one() {
        let f = file("takeover");
        let old = Usage::open(f.clone(), true);
        start(&old);
        let mut new = read(&f).unwrap();
        new.open += 1; // another process
        write(&f, &new).unwrap();
        old.close();
        assert_eq!(read(&f).unwrap().open, new.open);
        fs::remove_file(f).unwrap();
    }

    #[test]
    fn notices_freezes_and_bad_ends() {
        let f = file("bad");
        let u = Usage::open(f.clone(), true);
        start(&u);
        u.doing(1);
        u.froze();
        drop(u); // without close
        drop(Usage::open(f.clone(), false)); // it took over from a running copy
        let u = Usage::open(f.clone(), true);
        let counts = u.lock().record.as_ref().unwrap().days.values().next().unwrap().counts.clone();
        assert_eq!(counts, BTreeMap::from([("freezesListening".into(), 1), ("unexpectedQuits".into(), 1)]));
        fs::remove_file(f).unwrap();
    }

    /// docs/privacy.md has to say all of it.
    #[test]
    fn the_privacy_page_is_complete() {
        let f = file("page");
        let u = Usage::open(f.clone(), true);
        start(&u);
        COUNTS.iter().for_each(|c| u.count_at(c, MONDAY));
        let page = include_str!("../../docs/privacy.md");
        for event in next(&u, TUESDAY) {
            for name in event.as_object().unwrap().keys() {
                let known = [
                    "appID", "clientUser", "receivedAt", "type", "isTestMode", "floatValue", "TelemetryDeck.AppInfo.version",
                    "TelemetryDeck.Device.operatingSystem", "TelemetryDeck.Device.systemVersion",
                    "TelemetryDeck.UserPreference.region",
                ];
                let counted = name.strip_prefix("Samo.Count.").is_some_and(|n| page.contains(&format!("`{n}`")));
                assert!(known.contains(&name.as_str()) || counted, "{name}");
            }
        }
        fs::remove_file(f).unwrap();
    }

    #[test]
    fn writes_the_time() {
        assert_eq!(time(0), "1970-01-01T00:00:00Z");
        assert_eq!(time(951_782_399), "2000-02-28T23:59:59Z");
        assert_eq!(time(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(time(1_798_539_300), "2026-12-29T10:15:00Z");
        assert_eq!(time(1_798_761_600), "2027-01-01T00:00:00Z");
    }
}
