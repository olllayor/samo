//! Text goes into an app by way of the clipboard, because that works in every app and is instant for long text. What
//! was in the clipboard comes back afterwards.
//!
//! GNOME only lets the app in front use the Wayland clipboard. The X11 one has no such rule, and GNOME keeps the two
//! the same, so arboard takes that one there.

use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use arboard::{ClearExtLinux, Clipboard, GetExtLinux, ImageData, LinuxClipboardKind::Primary, SetExtLinux};

use crate::{Msg, Outbox};

/// The app reads the clipboard when it handles the key press, a moment later.
const READ_BY_THEN: Duration = Duration::from_millis(500);
/// GNOME takes a moment to pass a new clipboard on to Wayland apps.
const PASSED_ON: Duration = Duration::from_millis(40);

enum Job {
    Remember,
    Put(String),
    GiveBack,
    Copy(String),
}

enum Content {
    Text(String),
    /// With formatting, and the same as plain text.
    Html(String, String),
    Image(ImageData<'static>),
    Files(Vec<PathBuf>),
}

/// A thread of its own, because an app that owns the clipboard may answer slowly.
pub struct Pasteboard(Sender<Job>);

impl Pasteboard {
    pub fn start(out: Outbox) -> Pasteboard {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut board = match Clipboard::new() {
                Ok(b) => b,
                Err(e) => {
                    for job in rx {
                        if matches!(job, Job::Put(_)) {
                            out.send(Msg::ClipboardSet(Err(e.to_string())));
                        }
                    }
                    return;
                }
            };
            let mut saved: (Option<Content>, Option<String>) = (None, None);
            let mut ours = String::new();
            for job in rx {
                match job {
                    Job::Remember => saved = (content(&mut board), board.get().clipboard(Primary).text().ok()),
                    Job::Put(text) => {
                        // some terminals paste the selection with Shift+Insert, and everything else the clipboard
                        let done = board
                            .set()
                            .exclude_from_history()
                            .text(text.as_str())
                            .and_then(|()| board.set().clipboard(Primary).text(text.as_str()));
                        ours = text;
                        std::thread::sleep(PASSED_ON);
                        out.send(Msg::ClipboardSet(done.map_err(|e| e.to_string())));
                    }
                    Job::GiveBack => {
                        std::thread::sleep(READ_BY_THEN);
                        let (clipboard, primary) = std::mem::take(&mut saved);
                        // unless the user copied something meanwhile
                        if board.get_text().is_ok_and(|now| now == ours) {
                            let _ = match clipboard {
                                Some(Content::Text(t)) => board.set_text(t),
                                Some(Content::Html(h, t)) => board.set().html(h, Some(t)),
                                Some(Content::Image(i)) => board.set_image(i),
                                Some(Content::Files(f)) => board.set().file_list(&f),
                                None => board.clear(),
                            };
                        }
                        if board.get().clipboard(Primary).text().is_ok_and(|now| now == ours) {
                            let _ = match primary {
                                Some(t) => board.set().clipboard(Primary).text(t),
                                None => board.clear_with().clipboard(Primary),
                            };
                        }
                    }
                    Job::Copy(text) => {
                        let _ = board.set_text(text);
                    }
                }
            }
        });
        Pasteboard(tx)
    }

    /// Reads what is in the clipboard, for `give_back`. Ahead of time, so that nobody waits for it.
    pub fn remember(&self) {
        self.send(Job::Remember);
    }

    /// `Msg::ClipboardSet` follows.
    pub fn put(&self, text: String) {
        self.send(Job::Put(text));
    }

    pub fn give_back(&self) {
        self.send(Job::GiveBack);
    }

    pub fn copy(&self, text: String) {
        self.send(Job::Copy(text));
    }

    fn send(&self, job: Job) {
        let _ = self.0.send(job);
    }
}

fn content(board: &mut Clipboard) -> Option<Content> {
    // files first: they can be read as text too
    if let Ok(files) = board.get().file_list()
        && !files.is_empty()
    {
        return Some(Content::Files(files));
    }
    if let Ok(text) = board.get_text() {
        return Some(match board.get().html() {
            Ok(html) if !html.is_empty() => Content::Html(html, text),
            _ => Content::Text(text),
        });
    }
    board.get_image().ok().map(Content::Image)
}
