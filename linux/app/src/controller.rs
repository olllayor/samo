//! Ties the parts together: key, microphone, speech core, bar, pasting.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use samo_core::usage::Usage;
use samo_core::{Engine, Event};

use crate::bar::{Bar, Click, Mode};
use crate::clipboard::Pasteboard;
use crate::keys::{Action, KeyEvent, Keys, Logic};
use crate::models::{self, Downloads};
use crate::recorder::{self, Recording};
use crate::store::{self, Dictation, History, Settings, now};
use crate::window::{State, Ui};
use crate::{Msg, Outbox, usage};

/// After this long without the rest of the sound, what there is has to do.
const MICROPHONE_LATE: Duration = Duration::from_millis(600);

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Idle,
    Recording,
    /// From the release of the key until the text is in the app.
    Finishing,
}

/// One press of the key, from the first moment to the pasted text.
struct Take {
    id: u64,
    started: Instant,
    released: Option<Instant>,
    recording: Recording,
    /// The user cancelled; the text is then only kept for "Undo".
    cancelled: bool,
    result: Option<Heard>,
}

struct Heard {
    text: String,
    language: String,
    seconds: f32,
}

/// What a click on the button in the bar does.
enum Offer {
    UndoCancel(u64),
    AddLanguage(String),
}

pub struct Controller {
    settings: Settings,
    history: History,
    ui: Ui,
    out: Outbox,
    engine: Arc<Engine>,
    bar: Bar,
    board: Pasteboard,
    downloads: Downloads,
    pub usage: Arc<Usage>,
    keys: Option<Keys>,
    logic: Logic,
    phase: Phase,
    last_id: u64,
    take: Option<Take>,
    /// On its way into the app.
    pasting: Option<Dictation>,
    /// The last dictation, while the cursor is still behind it.
    landing: Option<String>,
    offer: Option<Offer>,
    /// How often each language was heard that is not switched on, since samo was started.
    heard: HashMap<String, u32>,
    /// A language to offer in the bar as soon as it is free.
    to_offer: Option<String>,
    /// The user took the offer, and the language is not ready yet.
    adding: Option<String>,
    state: State,
}

impl Controller {
    pub fn new(settings: Settings, ui: Ui, out: Outbox) -> Controller {
        let events = out.clone();
        let mut c = Controller {
            history: History::load(settings.history_days),
            engine: Arc::new(Engine::new(move |e| events.send(Msg::Speech(e)))),
            bar: Bar::start(out.clone(), settings.bar_on_top),
            board: Pasteboard::start(out.clone()),
            downloads: Downloads::new(out.clone()),
            usage: Arc::new(Usage::open(store::usage_file(), true)),
            keys: None,
            logic: Logic::default(),
            phase: Phase::Idle,
            last_id: 0,
            take: None,
            pasting: None,
            landing: None,
            offer: None,
            heard: HashMap::new(),
            to_offer: None,
            adding: None,
            state: State::default(),
            settings,
            ui,
            out,
        };
        c.engine.configure(c.settings.engine_config());
        c.start_keys();
        c.usage.allow(c.settings.share_use == Some(true));
        c.ui.show_history(&c.history.items);
        c.refresh();
        c.report_use();
        usage::watch_for_freezes(c.usage.clone());
        c
    }

    fn set_phase(&mut self, phase: Phase) {
        self.phase = phase;
        self.usage.doing(match phase {
            Phase::Idle => 0,
            Phase::Recording => 1,
            Phase::Finishing => 2,
        });
    }

    fn report_use(&self) {
        if self.state.keys_ready {
            self.usage.step("key");
        }
        if self.state.engine_ready {
            self.usage.step("language");
        }
        usage::send(&self.usage);
        self.out.send_later(Duration::from_secs(5), Msg::ReportUse);
    }

    fn refresh(&self) {
        self.ui.show(&self.state, &self.settings);
    }

    fn start_keys(&mut self) {
        match Keys::start(self.settings.key, self.out.clone()) {
            Ok(keys) => self.keys = Some(keys),
            Err(e) => self.state.key_problem = Some(e),
        }
    }

    pub fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Key(event) => self.key(event),
            Msg::TapExpired => {
                let action = self.logic.tap_expired(Instant::now());
                self.act(action);
            }
            Msg::Speech(event) => self.speech(event),
            Msg::MicrophoneLive(id) => {
                if self.is_recording(id) {
                    self.bar.live();
                    if self.settings.sounds {
                        recorder::play_start();
                    }
                }
            }
            Msg::MicrophoneFailed(id, e) => {
                self.usage.count("microphoneFailures");
                self.fail(id, &format!("The microphone did not start: {e}"));
            }
            Msg::Level(id, level) => {
                if self.is_recording(id) {
                    self.bar.level(level);
                }
            }
            Msg::MicrophoneLate(id) => {
                if let Some(take) = self.take.as_ref().filter(|t| t.id == id) {
                    take.recording.finish_now();
                }
            }
            Msg::ClipboardSet(Ok(())) => match &mut self.keys {
                Some(keys) => keys.paste(),
                None => self.pasted(false),
            },
            Msg::ClipboardSet(Err(e)) => {
                if let Some(d) = self.pasting.take() {
                    self.set_phase(Phase::Idle);
                    self.usage.count("copiedInstead");
                    self.board.give_back(); // it may have taken half of it
                    self.remember(d);
                    self.bar.message(&format!("The text is in samo's window. The clipboard did not take it: {e}"), None, 5.0);
                }
            }
            Msg::Download(progress) => {
                self.state.progress = Some(progress);
                self.state.model_problem = None;
                self.refresh();
            }
            Msg::Downloaded(result) => {
                self.state.progress = None;
                match result {
                    Ok(()) => self.engine.configure(self.settings.engine_config()),
                    Err(e) => {
                        self.usage.count("downloadFailures");
                        self.adding = None;
                        self.state.model_problem = Some(format!("The language model could not be downloaded. {e}"));
                    }
                }
                self.refresh();
            }
            Msg::Bar(click) => self.clicked(click),
            Msg::ReportUse => self.report_use(),
            Msg::Edit(edit) => {
                let mut new = self.settings.clone();
                edit(&mut new);
                self.change(new);
            }
            Msg::Copy(text) => self.board.copy(text),
            Msg::Forget(d) => {
                self.history.remove(&d);
                self.ui.show_history(&self.history.items);
            }
            Msg::ForgetAll => {
                self.history.clear();
                self.ui.show_history(&self.history.items);
            }
            Msg::TryAgain => {
                if self.keys.is_none() {
                    self.state.key_problem = None;
                    self.start_keys();
                }
                self.engine.configure(self.settings.engine_config());
                self.refresh();
            }
        }
    }

    fn change(&mut self, new: Settings) {
        if new == self.settings {
            return;
        }
        let old = std::mem::replace(&mut self.settings, new);
        if let Err(e) = self.settings.save() {
            eprintln!("samo: the settings could not be saved: {e}");
        }
        if old.key != self.settings.key {
            if let Some(keys) = &mut self.keys {
                keys.watch(self.settings.key);
            }
            if self.logic.is_active() {
                self.logic.reset();
                self.cancel(false);
            }
        }
        if old.history_days != self.settings.history_days {
            self.history.keep(self.settings.history_days);
            self.ui.show_history(&self.history.items);
        }
        self.usage.allow(self.settings.share_use == Some(true));
        self.bar.place(self.settings.bar_on_top);
        if !old.same_for_engine(&self.settings) {
            self.engine.configure(self.settings.engine_config());
        }
        self.refresh();
    }

    // Keys

    fn key(&mut self, event: KeyEvent) {
        let now = Instant::now();
        match event {
            KeyEvent::Ready => {
                self.state.keys_ready = true;
                self.refresh();
            }
            KeyEvent::Gone(why) => {
                self.keys = None;
                self.state.keys_ready = false;
                self.state.key_problem = Some(why);
                if self.logic.is_active() {
                    self.logic.reset();
                    self.cancel(false);
                }
                self.pasted(false);
                self.refresh();
            }
            KeyEvent::Down => {
                // in case its timer is late: a slow second press is a new dictation
                let expired = self.logic.tap_expired(now);
                self.act(expired);
                let action = self.logic.down(now);
                self.act(action);
            }
            KeyEvent::Up => {
                let action = self.logic.up(now);
                self.act(action);
                self.out.send_later(Logic::GAP + Duration::from_millis(10), Msg::TapExpired);
            }
            KeyEvent::Escape => {
                self.landing = None;
                if self.logic.is_active() {
                    self.logic.reset();
                    self.cancel(true);
                }
            }
            KeyEvent::OtherKey => {
                self.landing = None;
                let action = self.logic.other_key();
                self.act(action);
            }
            KeyEvent::Click => self.landing = None,
            KeyEvent::Pasted(done) => self.pasted(done),
        }
    }

    fn act(&mut self, action: Option<Action>) {
        match action {
            Some(Action::Start) => self.begin(),
            Some(Action::HandsFree) => {
                self.usage.count("handsFree");
                self.bar.mode(Mode::HandsFree);
            }
            Some(Action::Finish) => self.end(),
            Some(Action::Cancel) => self.cancel(false),
            None => {}
        }
    }

    fn clicked(&mut self, click: Click) {
        match click {
            Click::Stop => {
                self.logic.reset();
                self.end();
            }
            Click::Cancel => {
                self.logic.reset();
                self.cancel(true);
            }
            Click::Button => match self.offer.take() {
                Some(Offer::UndoCancel(id)) => self.undo_cancel(id),
                Some(Offer::AddLanguage(code)) => {
                    self.adding = Some(code.clone());
                    self.bar.message(&format!("Adding {}…", models::name(&code)), None, 2.5);
                    let mut new = self.settings.clone();
                    new.add_language(&code);
                    self.change(new);
                }
                None => {}
            },
        }
    }

    // Dictation

    fn is_recording(&self, id: u64) -> bool {
        self.phase == Phase::Recording && self.take.as_ref().is_some_and(|t| t.id == id)
    }

    fn begin(&mut self) {
        // the last one is still on its way into the app, for a moment
        if self.phase != Phase::Idle {
            self.logic.reset();
            return;
        }
        if !self.state.engine_ready {
            self.logic.reset();
            let why = self.state.line(&self.settings);
            self.bar.message(&why, None, 2.5);
            return;
        }
        self.offer = None;
        self.last_id += 1;
        let id = self.last_id;
        self.engine.start(id);
        self.take = Some(Take {
            id,
            started: Instant::now(),
            released: None,
            recording: Recording::start(id, self.engine.clone(), self.out.clone()),
            cancelled: false,
            result: None,
        });
        self.set_phase(Phase::Recording);
        self.bar.begin();
    }

    fn end(&mut self) {
        let (Phase::Recording, Some(take)) = (self.phase, &mut self.take) else { return };
        take.released = Some(Instant::now());
        take.recording.finish();
        let id = take.id;
        self.set_phase(Phase::Finishing);
        self.bar.mode(Mode::Finishing);
        self.board.remember();
        self.out.send_later(MICROPHONE_LATE, Msg::MicrophoneLate(id));
        if self.settings.sounds {
            recorder::play_stop();
        }
    }

    fn cancel(&mut self, by_user: bool) {
        if self.phase != Phase::Recording {
            return;
        }
        self.set_phase(Phase::Idle);
        if by_user {
            self.usage.count("cancelled");
        }
        let Some(take) = &mut self.take else { return };
        if !by_user || take.started.elapsed() < Duration::from_secs(1) {
            take.recording.cancel();
            self.take = None;
            self.bar.hide();
            return;
        }
        // recognize it all the same, so that "Undo" has something to give back
        take.cancelled = true;
        take.recording.finish_now();
        self.offer = Some(Offer::UndoCancel(take.id));
        self.bar.message("Cancelled", Some("Undo"), 4.0);
    }

    fn undo_cancel(&mut self, id: u64) {
        let Some(take) = self.take.as_mut().filter(|t| t.id == id && t.cancelled) else { return };
        take.cancelled = false;
        take.released = Some(Instant::now());
        self.landing = None; // the click may have moved the cursor
        self.set_phase(Phase::Finishing);
        self.bar.mode(Mode::Finishing);
        self.board.remember();
        self.deliver();
    }

    fn fail(&mut self, id: u64, message: &str) {
        let Some(take) = self.take.take_if(|t| t.id == id) else { return };
        if take.cancelled {
            return;
        }
        self.logic.reset();
        self.set_phase(Phase::Idle);
        self.bar.message(message, None, 2.5);
    }

    fn speech(&mut self, event: Event) {
        match event {
            Event::Ready { .. } => {
                self.state.engine_ready = true;
                self.state.model_problem = None;
                if let Some(code) = self.adding.take()
                    && self.phase == Phase::Idle
                {
                    self.bar.message(&format!("You can speak {} now", models::name(&code)), None, 2.5);
                }
                self.refresh();
            }
            // with a model loaded from before, dictation goes on as it was
            Event::Missing { packs } => self.downloads.install(packs),
            Event::Language { id, language } => {
                if self.is_recording(id) {
                    self.bar.language(&language);
                }
            }
            Event::Partial { id, text, unsure } => {
                if self.is_recording(id) {
                    self.bar.text(text, unsure);
                }
            }
            Event::Final { id, text, language, audio_seconds, .. } => {
                let Some(take) = self.take.as_mut().filter(|t| t.id == id) else { return };
                take.result = Some(Heard { text, language, seconds: audio_seconds });
                if !take.cancelled {
                    self.deliver();
                }
            }
            Event::Unlisted { language, .. } => {
                let times = self.heard.entry(language.clone()).or_default();
                *times += 1;
                // once can be a mistake, or somebody else in the room
                let new = *times >= 2 && !self.settings.offered_languages.contains(&language);
                // one at a time: the next one waits until this one is answered
                if new && self.settings.language_offer.is_none() {
                    self.to_offer = Some(language.clone());
                    let mut new = self.settings.clone();
                    new.offered_languages.push(language.clone());
                    new.language_offer = Some(language);
                    self.change(new);
                    self.offer_language();
                }
            }
            Event::Error { id: 0, message } => {
                self.usage.count("recognitionFailures");
                self.state.engine_ready = false;
                self.state.model_problem = Some(message);
                self.adding = None;
                self.refresh();
            }
            Event::Error { id, message } => {
                self.usage.count("recognitionFailures");
                if let Some(take) = self.take.as_ref().filter(|t| t.id == id) {
                    take.recording.cancel();
                }
                self.fail(id, &message);
            }
        }
    }

    // Delivery

    fn deliver(&mut self) {
        // after "Undo", the text may still be on its way
        let Some(take) = self.take.take_if(|t| t.result.is_some()) else { return };
        let Some(heard) = take.result else { return };
        if heard.text.is_empty() {
            self.set_phase(Phase::Idle);
            self.usage.count("nothingHeard");
            self.bar.message("No speech heard", None, 2.5);
            return;
        }
        let before = self.landing.as_deref().unwrap_or_default();
        let text = samo_core::text::fit(&heard.text, before, "", &heard.language);
        let wait = take.released.map_or(0.0, |r| r.elapsed().as_secs_f32());
        self.pasting = Some(Dictation { time: now(), text: text.clone(), language: heard.language, seconds: heard.seconds, wait });
        self.board.put(text);
    }

    /// The end of a dictation: the text is in the app, or only in the clipboard.
    fn pasted(&mut self, done: bool) {
        let Some(d) = self.pasting.take() else { return };
        self.set_phase(Phase::Idle);
        if done {
            self.landing = Some(d.text.clone());
            self.board.give_back();
            self.bar.hide();
            self.offer_language();
        } else {
            self.usage.count("copiedInstead");
            self.bar.message("Copied. Paste it with Ctrl+V.", None, 4.0);
        }
        self.remember(d);
    }

    fn remember(&mut self, mut d: Dictation) {
        d.text = d.text.trim().to_string();
        let slow = d.wait > 1.0;
        self.history.add(d);
        self.usage.count("dictations");
        if slow {
            self.usage.count("slowResults");
        }
        self.ui.show_history(&self.history.items);
    }

    /// Once in the bar for each language, after a dictation. In the window it stays until the user answers.
    fn offer_language(&mut self) {
        // `Unlisted` can come before or after the text is pasted
        if self.phase != Phase::Idle || matches!(self.offer, Some(Offer::UndoCancel(_))) {
            return;
        }
        let Some(code) = self.to_offer.take() else { return };
        if self.settings.language_offer.as_ref() != Some(&code) {
            return; // answered in the window
        }
        self.bar.message(&format!("You also speak {}", models::name(&code)), Some("Add"), 8.0);
        self.offer = Some(Offer::AddLanguage(code));
    }
}
