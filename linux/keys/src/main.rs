//! Watches samo's key on every keyboard, and presses "paste".
//!
//! Wayland lets no app see keys pressed in another one, so this reads the keyboards from the kernel. That needs the
//! rights of the group `input`, which would let a program read everything the user types. The app must not have them, so
//! only this small program does (setgid, see scripts/build-deb.sh). All it ever tells is in [`say`]'s callers: samo's own
//! key, Escape, and that some other key was pressed, never which. All it can press is Shift+Insert.
//!
//! It reads commands from stdin, one on each line: `key NAME` and `paste`. It ends when stdin does.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread::sleep;
use std::time::{Duration, Instant};

use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, EventSummary, InputEvent, KeyCode};
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
use nix::sys::inotify::{AddWatchFlags, InitFlags, Inotify};

const OWN_NAME: &str = "samo paste key";
const DEVICES: &str = "/dev/input";
/// How long to wait for the user to let go of Shift, Ctrl and the like, which would turn paste into something else.
const LET_GO: Duration = Duration::from_millis(1500);
const MODIFIERS: [KeyCode; 8] = [
    KeyCode::KEY_LEFTCTRL,
    KeyCode::KEY_RIGHTCTRL,
    KeyCode::KEY_LEFTSHIFT,
    KeyCode::KEY_RIGHTSHIFT,
    KeyCode::KEY_LEFTALT,
    KeyCode::KEY_RIGHTALT,
    KeyCode::KEY_LEFTMETA,
    KeyCode::KEY_RIGHTMETA,
];

fn key_named(name: &str) -> Option<KeyCode> {
    Some(match name {
        "right-ctrl" => KeyCode::KEY_RIGHTCTRL,
        "right-alt" => KeyCode::KEY_RIGHTALT,
        "right-super" => KeyCode::KEY_RIGHTMETA,
        "menu" => KeyCode::KEY_COMPOSE,
        _ => return None,
    })
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            say(&format!("error {e}"));
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let paste_keys = AttributeSet::from_iter([KeyCode::KEY_LEFTSHIFT, KeyCode::KEY_INSERT]);
    let mut paster = VirtualDevice::builder()
        .and_then(|b| b.name(OWN_NAME).with_keys(&paste_keys))
        .and_then(|b| b.build())
        .map_err(|e| format!("samo may not press keys: {e}"))?;

    // a keyboard can be plugged in at any time, and its permissions are set a moment after it appears
    let changes = Inotify::init(InitFlags::IN_NONBLOCK | InitFlags::IN_CLOEXEC).map_err(|e| e.to_string())?;
    changes.add_watch(DEVICES, AddWatchFlags::IN_CREATE | AddWatchFlags::IN_ATTRIB).map_err(|e| e.to_string())?;

    let mut watch = Watch { key: KeyCode::KEY_RIGHTCTRL, held_on: None, modifiers: HashSet::new(), told_key: false, told_click: false };
    let mut devices: HashMap<PathBuf, Device> = HashMap::new();
    open_new(&mut devices, &mut watch.modifiers);
    if !devices.values().any(is_keyboard) {
        return Err("samo may not see the keyboard".into());
    }
    say("ready");

    let stdin = std::io::stdin();
    // since when a paste waits for the modifiers to come up; meanwhile the keyboards are read as always
    let mut waiting: Option<Instant> = None;
    let mut typed = String::new();
    loop {
        let paths: Vec<PathBuf> = devices.keys().cloned().collect();
        let (commands, changed, active) = {
            let mut fds = vec![
                PollFd::new(stdin.as_fd(), PollFlags::POLLIN),
                PollFd::new(changes.as_fd(), PollFlags::POLLIN),
            ];
            // SAFETY: `devices` is not touched while `fds` lives
            fds.extend(paths.iter().map(|p| {
                let fd = std::os::fd::AsRawFd::as_raw_fd(&devices[p]);
                PollFd::new(unsafe { BorrowedFd::borrow_raw(fd) }, PollFlags::POLLIN)
            }));
            match poll(&mut fds, if waiting.is_some() { PollTimeout::from(5u8) } else { PollTimeout::NONE }) {
                Ok(_) | Err(nix::errno::Errno::EINTR) => {}
                Err(e) => return Err(e.to_string()),
            }
            let active: Vec<bool> = fds.iter().map(|f| f.any().unwrap_or(true)).collect();
            (active[0], active[1], active[2..].to_vec())
        };

        for (path, _) in paths.iter().zip(active).filter(|(_, active)| *active) {
            let Some(device) = devices.get_mut(path) else { continue };
            let events: Option<Vec<InputEvent>> = match device.fetch_events() {
                Ok(events) => Some(events.collect()),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Some(vec![]),
                Err(_) => None, // unplugged
            };
            match events {
                Some(events) => events.iter().for_each(|e| watch.event(path, e)),
                None => {
                    devices.remove(path);
                    watch.unplugged(path);
                }
            }
        }
        if changed {
            while changes.read_events().is_ok_and(|e| !e.is_empty()) {}
            open_new(&mut devices, &mut watch.modifiers);
        }
        if commands {
            let mut buffer = [0; 256];
            // straight from the descriptor: the buffer of `Stdin` would hide lines from poll
            let n = std::fs::File::from(stdin.as_fd().try_clone_to_owned().map_err(|e| e.to_string())?)
                .read(&mut buffer)
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Ok(());
            }
            typed.push_str(&String::from_utf8_lossy(&buffer[..n]));
            while let Some(end) = typed.find('\n') {
                let line: String = typed.drain(..=end).collect();
                match line.trim().split_once(' ') {
                    Some(("key", name)) => {
                        if let Some(key) = key_named(name) {
                            watch.key = key;
                            watch.held_on = None;
                        }
                    }
                    _ if line.trim() == "paste" => waiting = Some(Instant::now()),
                    _ => {}
                }
            }
        }
        if let Some(since) = waiting {
            let held = !watch.modifiers.is_empty();
            if !held || since.elapsed() > LET_GO {
                waiting = None;
                (watch.told_key, watch.told_click) = (false, false);
                say(if !held && is_at_screen() && paste(&mut paster) { "pasted" } else { "not-pasted" });
            }
        }
    }
}

struct Watch {
    key: KeyCode,
    /// The keyboard samo's key is held on.
    held_on: Option<PathBuf>,
    /// Those that are down, and where. Only asked from the kernel at first, because it drops unread key presses when it is asked.
    modifiers: HashSet<(PathBuf, KeyCode)>,
    /// "Something was pressed" is said once and not for every key, so that nobody can learn a typing rhythm from it.
    told_key: bool,
    told_click: bool,
}

impl Watch {
    fn event(&mut self, path: &Path, event: &InputEvent) {
        let EventSummary::Key(_, key, value) = event.destructure() else { return };
        if MODIFIERS.contains(&key) {
            match value {
                0 => self.modifiers.remove(&(path.to_path_buf(), key)),
                _ => self.modifiers.insert((path.to_path_buf(), key)),
            };
        }
        if value == 1 && !is_at_screen() {
            return;
        }
        match (key, value) {
            (k, 1) if k == self.key => {
                if self.held_on.is_none() {
                    self.held_on = Some(path.to_path_buf());
                    (self.told_key, self.told_click) = (false, false);
                    say("down");
                }
            }
            (k, 0) if k == self.key => {
                if self.held_on.as_deref() == Some(path) {
                    self.held_on = None;
                    say("up");
                }
            }
            (KeyCode::KEY_ESC, 1) => say("escape"),
            (KeyCode::BTN_LEFT | KeyCode::BTN_RIGHT | KeyCode::BTN_MIDDLE | KeyCode::BTN_TOUCH, 1) => {
                if !std::mem::replace(&mut self.told_click, true) {
                    say("click");
                }
            }
            (_, 1) if !std::mem::replace(&mut self.told_key, true) => say("key"),
            _ => {}
        }
    }

    /// Its keys will never come up.
    fn unplugged(&mut self, path: &Path) {
        self.modifiers.retain(|(on, _)| on != path);
        if self.held_on.as_deref() == Some(path) {
            self.held_on = None;
            say("up");
        }
    }
}

/// Whether the user who runs this is the one at the screen. With several logged in, what one types is none of the others'
/// business, and no other account of the computer may press keys here.
fn is_at_screen() -> bool {
    // written by systemd-logind, which changes it when the users switch
    let seat = std::fs::read_to_string("/run/systemd/seats/seat0").unwrap_or_default();
    let user = seat.lines().find_map(|l| l.strip_prefix("ACTIVE_UID="));
    user.and_then(|u| u.trim().parse().ok()) == Some(nix::unistd::getuid().as_raw())
}

fn is_keyboard(d: &Device) -> bool {
    d.supported_keys().is_some_and(|k| k.contains(KeyCode::KEY_A) && k.contains(KeyCode::KEY_ENTER))
}

/// Opens the keyboards, mice and touchpads that are not open yet.
fn open_new(devices: &mut HashMap<PathBuf, Device>, modifiers: &mut HashSet<(PathBuf, KeyCode)>) {
    let Ok(folder) = std::fs::read_dir(DEVICES) else { return };
    for path in folder.flatten().map(|e| e.path()) {
        let is_event = path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("event"));
        if !is_event || devices.contains_key(&path) {
            continue;
        }
        let Ok(device) = Device::open(&path) else { continue };
        let points = device
            .supported_keys()
            .is_some_and(|k| k.contains(KeyCode::BTN_LEFT) || k.contains(KeyCode::BTN_TOUCH));
        if device.name() != Some(OWN_NAME) && (is_keyboard(&device) || points) && device.set_nonblocking(true).is_ok() {
            // nothing is unread yet, so asking for the keys that are down already loses nothing
            if let Ok(down) = device.get_key_state() {
                modifiers.extend(MODIFIERS.iter().filter(|m| down.contains(**m)).map(|m| (path.clone(), *m)));
            }
            devices.insert(path, device);
        }
    }
}

/// Shift+Insert. Unlike Ctrl+V it also pastes in terminals, and it is the same key on every keyboard layout.
fn paste(paster: &mut VirtualDevice) -> bool {
    let steps =
        [(KeyCode::KEY_LEFTSHIFT, 1), (KeyCode::KEY_INSERT, 1), (KeyCode::KEY_INSERT, 0), (KeyCode::KEY_LEFTSHIFT, 0)];
    let mut done = true;
    for (key, value) in steps {
        done &= paster.emit(&[InputEvent::new(evdev::EventType::KEY.0, key.0, value)]).is_ok();
        sleep(Duration::from_millis(4));
    }
    done
}
