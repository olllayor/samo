//! What samo keeps on disk: settings, the text of past dictations, and what the usage count needs. Never the audio.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use gtk4::glib;
use samo_core::Config;
use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;

use crate::keys::Key;
use crate::usage::Record;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Replacement {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub languages: Vec<String>,
    /// A language the user speaks that is not switched on. Shown in the window until they answer.
    pub language_offer: Option<String>,
    /// Every language that was ever offered, so that none is offered twice.
    pub offered_languages: Vec<String>,
    pub key: Key,
    pub preview: bool,
    pub bar_on_top: bool,
    pub sounds: bool,
    pub remove_fillers: bool,
    pub spoken_commands: bool,
    pub vocabulary: Vec<String>,
    pub replacements: Vec<Replacement>,
    /// 0: only until samo quits.
    pub history_days: u32,
    /// Count this user, see `usage`. None: they have not answered yet.
    pub count_use: Option<bool>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            languages: vec!["en".into()],
            language_offer: None,
            offered_languages: vec![],
            key: Key::default(),
            preview: true,
            bar_on_top: false,
            sounds: true,
            remove_fillers: true,
            spoken_commands: true,
            vocabulary: vec![],
            replacements: vec![],
            history_days: 30,
            count_use: None,
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        let mut s: Settings = read(&settings_file()).unwrap_or_default();
        if s.languages.is_empty() {
            s.languages = Settings::default().languages;
        }
        s
    }

    pub fn save(&self) -> io::Result<()> {
        write(&settings_file(), self)
    }

    pub fn engine_config(&self) -> Config {
        let replacement = |r: &Replacement| samo_core::text::Replacement { from: r.from.clone(), to: r.to.clone() };
        Config {
            models_dir: models_dir(),
            languages: self.languages.clone(),
            preview: self.preview,
            vocabulary: self.vocabulary.clone(),
            replacements: self.replacements.iter().map(replacement).collect(),
            remove_fillers: self.remove_fillers,
            spoken_commands: self.spoken_commands,
            threads: std::thread::available_parallelism().map_or(4, |n| n.get().min(4)),
        }
    }

    /// Whether the engine has to load again.
    pub fn same_for_engine(&self, other: &Settings) -> bool {
        self.languages == other.languages
            && self.preview == other.preview
            && self.vocabulary == other.vocabulary
            && self.replacements == other.replacements
            && self.remove_fillers == other.remove_fillers
            && self.spoken_commands == other.spoken_commands
    }

    pub fn add_language(&mut self, code: &str) {
        if !self.languages.iter().any(|l| l == code) {
            self.languages.push(code.into());
        }
        if self.language_offer.as_deref() == Some(code) {
            self.language_offer = None;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dictation {
    /// Seconds since 1970.
    pub time: i64,
    pub text: String,
    pub language: String,
    /// How long the user spoke.
    pub seconds: f32,
    /// From letting go of the key to the text being there.
    pub wait: f32,
}

pub struct History {
    /// Newest first.
    pub items: Vec<Dictation>,
    file: PathBuf,
    days: u32,
}

impl History {
    pub fn load(days: u32) -> History {
        History::from(data_dir().join("history.json"), days)
    }

    fn from(file: PathBuf, days: u32) -> History {
        let items = if days > 0 { read(&file).unwrap_or_default() } else { vec![] };
        let mut h = History { items, file, days };
        h.save();
        h
    }

    pub fn keep(&mut self, days: u32) {
        self.days = days;
        self.save();
    }

    pub fn add(&mut self, d: Dictation) {
        self.items.insert(0, d);
        self.save();
    }

    pub fn remove(&mut self, d: &Dictation) {
        if let Some(i) = self.items.iter().position(|x| x == d) {
            self.items.remove(i);
        }
        self.save();
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.save();
    }

    fn save(&mut self) {
        if self.days > 0 {
            let oldest = now() - i64::from(self.days) * 86_400;
            self.items.retain(|d| d.time >= oldest);
        }
        let done = if self.days == 0 || self.items.is_empty() {
            remove(&self.file)
        } else {
            write(&self.file, &self.items)
        };
        if let Err(e) = done {
            eprintln!("samo: {}: {e}", self.file.display());
        }
    }
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn data_dir() -> PathBuf {
    glib::user_data_dir().join("samo")
}

pub fn models_dir() -> PathBuf {
    data_dir().join("models")
}

fn settings_file() -> PathBuf {
    glib::user_config_dir().join("samo/settings.json")
}

fn usage_file() -> PathBuf {
    data_dir().join("usage.json")
}

pub fn load_usage() -> Option<Record> {
    read(&usage_file())
}

/// None forgets it.
pub fn save_usage(record: Option<&Record>) -> io::Result<()> {
    match record {
        Some(r) => write(&usage_file(), r),
        None => remove(&usage_file()),
    }
}

fn remove(file: &Path) -> io::Result<()> {
    fs::remove_file(file).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

fn read<T: DeserializeOwned>(file: &Path) -> Option<T> {
    let data = fs::read(file).ok()?;
    match serde_json::from_slice(&data) {
        Ok(value) => Some(value),
        Err(e) => {
            // the next save would overwrite it
            eprintln!("samo: {}: {e}. Kept as .broken", file.display());
            let _ = fs::rename(file, file.with_extension("json.broken"));
            None
        }
    }
}

/// Only this user can read the file, and it is never half written.
fn write<T: Serialize>(file: &Path, value: &T) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let part = file.with_extension("json.part");
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&part)?;
    f.set_permissions(fs::Permissions::from_mode(0o600))?; // it may be left over from before
    f.write_all(&serde_json::to_vec_pretty(value)?)?;
    f.sync_all()?;
    fs::rename(&part, file)
}

/// "Start at login" is a file in the autostart folder.
pub mod autostart {
    use super::*;

    fn file() -> PathBuf {
        glib::user_config_dir().join("autostart").join(format!("{}.desktop", crate::APP_ID))
    }

    pub fn is_on() -> bool {
        file().exists()
    }

    pub fn set(on: bool) -> io::Result<()> {
        if !on {
            return if is_on() { fs::remove_file(file()) } else { Ok(()) };
        }
        let program = std::env::current_exe()?;
        if let Some(folder) = file().parent() {
            fs::create_dir_all(folder)?;
        }
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=samo\nExec=\"{}\" --background\nIcon={}\n",
            program.display(),
            crate::APP_ID
        );
        fs::write(file(), entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dictation(age_days: i64) -> Dictation {
        let time = now() - age_days * 86_400;
        Dictation { time, text: "hello".into(), language: "en".into(), seconds: 1.0, wait: 0.1 }
    }

    #[test]
    fn history_is_private_and_forgets() {
        let folder = std::env::temp_dir().join(format!("samo-history-{}", std::process::id()));
        let file = folder.join("history.json");
        let mut h = History::from(file.clone(), 30);
        h.add(dictation(31));
        h.add(dictation(2));
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(History::from(file.clone(), 30).items, h.items);
        assert_eq!(h.items.len(), 1);
        h.keep(1);
        assert!(h.items.is_empty() && !file.exists());
        h.keep(0);
        h.add(dictation(0));
        assert!(h.items.len() == 1 && !file.exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn settings_from_another_version_still_load() {
        let s: Settings = serde_json::from_str(r#"{"languages":["ru"],"key":"menu","new":1}"#).unwrap();
        assert!(s.languages == ["ru"] && s.key == Key::Menu && s.preview && s.history_days == 30);
    }
}
