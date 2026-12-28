//! samo's key: the helper that watches it (`linux/keys`), and what its presses mean.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::{Msg, Outbox};

/// Keys that do nothing on their own, because the app in front sees them too. That is why Right Ctrl comes first: Alt
/// opens menus in some apps and writes special characters on many layouts, Super opens the overview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Key {
    #[default]
    RightCtrl,
    RightAlt,
    RightSuper,
    Menu,
}

impl Key {
    pub const ALL: [Key; 4] = [Key::RightCtrl, Key::RightAlt, Key::RightSuper, Key::Menu];

    pub fn name(self) -> &'static str {
        match self {
            Key::RightCtrl => "Right Ctrl",
            Key::RightAlt => "Right Alt",
            Key::RightSuper => "Right Super",
            Key::Menu => "Menu",
        }
    }

    /// As the helper calls it.
    fn code(self) -> &'static str {
        match self {
            Key::RightCtrl => "right-ctrl",
            Key::RightAlt => "right-alt",
            Key::RightSuper => "right-super",
            Key::Menu => "menu",
        }
    }
}

#[derive(Debug)]
pub enum KeyEvent {
    Ready,
    Down,
    Up,
    Escape,
    /// Another key, said once until samo's key is pressed again.
    OtherKey,
    Click,
    Pasted(bool),
    /// The helper ended, and why.
    Gone(String),
}

/// The running helper.
pub struct Keys {
    child: Child,
    stdin: ChildStdin,
}

impl Keys {
    pub fn start(key: Key, out: Outbox) -> Result<Keys, String> {
        let path = helper();
        let mut child = Command::new(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let (stdin, stdout) = (child.stdin.take().ok_or("no stdin")?, child.stdout.take().ok_or("no stdout")?);
        std::thread::spawn(move || {
            let mut reason = String::from("it stopped");
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let event = match line.as_str() {
                    "ready" => KeyEvent::Ready,
                    "down" => KeyEvent::Down,
                    "up" => KeyEvent::Up,
                    "escape" => KeyEvent::Escape,
                    "key" => KeyEvent::OtherKey,
                    "click" => KeyEvent::Click,
                    "pasted" => KeyEvent::Pasted(true),
                    "not-pasted" => KeyEvent::Pasted(false),
                    other => {
                        reason = other.strip_prefix("error ").unwrap_or(other).to_string();
                        continue;
                    }
                };
                out.send(Msg::Key(event));
            }
            out.send(Msg::Key(KeyEvent::Gone(reason)));
        });
        let mut keys = Keys { child, stdin };
        keys.watch(key);
        Ok(keys)
    }

    pub fn watch(&mut self, key: Key) {
        self.tell(&format!("key {}", key.code()));
    }

    /// `KeyEvent::Pasted` follows.
    pub fn paste(&mut self) {
        self.tell("paste");
    }

    fn tell(&mut self, line: &str) {
        // when the helper is gone, `Gone` says so
        let _ = writeln!(self.stdin, "{line}");
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn helper() -> PathBuf {
    if let Some(path) = std::env::var_os("SAMO_KEYS") {
        return path.into(); // for tests
    }
    let installed = PathBuf::from("/usr/lib/samo/samo-keys");
    let beside = std::env::current_exe().ok().map(|p| p.with_file_name("samo-keys")).filter(|p| p.exists());
    if installed.exists() { installed } else { beside.unwrap_or(installed) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Start,
    HandsFree,
    Finish,
    Cancel,
}

/// What the key presses mean. Hold: record until release. Double tap: record hands-free until the next press.
#[derive(Default)]
pub struct Logic(State);

#[derive(Clone, Copy, Default, PartialEq)]
enum State {
    #[default]
    Idle,
    Held(Instant),
    Tapped(Instant),
    HandsFree,
}

impl Logic {
    /// A shorter press is a tap.
    const TAP: Duration = Duration::from_millis(300);
    /// How soon the second tap has to follow.
    pub const GAP: Duration = Duration::from_millis(350);

    pub fn is_active(&self) -> bool {
        self.0 != State::Idle
    }

    pub fn down(&mut self, now: Instant) -> Option<Action> {
        let (state, action) = match self.0 {
            State::Idle => (State::Held(now), Some(Action::Start)),
            // the recording has been running since the first tap
            State::Tapped(_) => (State::HandsFree, Some(Action::HandsFree)),
            State::HandsFree => (State::Idle, Some(Action::Finish)),
            held => (held, None),
        };
        self.0 = state;
        action
    }

    pub fn up(&mut self, now: Instant) -> Option<Action> {
        let State::Held(since) = self.0 else { return None };
        if now - since < Self::TAP {
            self.0 = State::Tapped(now);
            return None;
        }
        self.0 = State::Idle;
        Some(Action::Finish)
    }

    /// Called `GAP` after a tap: when no second one came, it was an accident.
    pub fn tap_expired(&mut self, now: Instant) -> Option<Action> {
        let State::Tapped(at) = self.0 else { return None };
        if now - at < Self::GAP {
            return None;
        }
        self.0 = State::Idle;
        Some(Action::Cancel)
    }

    /// While holding, another key means that the user is typing a shortcut, not dictating.
    pub fn other_key(&mut self) -> Option<Action> {
        if !matches!(self.0, State::Held(_) | State::Tapped(_)) {
            return None;
        }
        self.0 = State::Idle;
        Some(Action::Cancel)
    }

    /// The dictation ended for another reason.
    pub fn reset(&mut self) {
        self.0 = State::Idle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64, start: Instant) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn holding_records_until_release() {
        let (mut l, t) = (Logic::default(), Instant::now());
        assert_eq!(l.down(t), Some(Action::Start));
        assert_eq!(l.up(at(900, t)), Some(Action::Finish));
        assert!(!l.is_active());
    }

    #[test]
    fn two_taps_record_until_the_next_press() {
        let (mut l, t) = (Logic::default(), Instant::now());
        assert_eq!(l.down(t), Some(Action::Start));
        assert_eq!(l.up(at(100, t)), None);
        assert_eq!(l.down(at(250, t)), Some(Action::HandsFree));
        assert_eq!(l.up(at(300, t)), None);
        assert_eq!(l.tap_expired(at(460, t)), None);
        assert_eq!(l.other_key(), None); // typing goes on beside it
        assert_eq!(l.down(at(5000, t)), Some(Action::Finish));
        assert_eq!(l.up(at(5100, t)), None);
    }

    #[test]
    fn one_tap_is_an_accident() {
        let (mut l, t) = (Logic::default(), Instant::now());
        l.down(t);
        l.up(at(100, t));
        assert_eq!(l.tap_expired(at(460, t)), Some(Action::Cancel));
    }

    #[test]
    fn a_shortcut_with_the_key_is_no_dictation() {
        let (mut l, t) = (Logic::default(), Instant::now());
        l.down(t);
        assert_eq!(l.other_key(), Some(Action::Cancel));
        assert_eq!(l.up(at(900, t)), None);
    }
}
