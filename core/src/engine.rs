//! The dictation engine: one worker thread that owns the models and runs one dictation at a time.
//!
//! The host sends commands from any thread and never waits; answers come back as [`Event`]s on the worker thread.
//!
//! Two recognizers hear the same audio. The live one feeds the preview. The other decodes each finished sentence with
//! full context while the user is still talking, and its text is what gets typed. So when the key is released only the
//! last sentence is left to decode, and the wait does not grow with the length of the dictation.

use std::collections::{HashMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tinyasr::{Models, Session, Transcription, Word};

use crate::catalog;
use crate::text::{self, Replacement, Rules};

const RATE: usize = tinyasr::SAMPLE_RATE as usize;
/// Speech to hear before choosing among several languages.
const DETECT_AFTER: usize = RATE * 5 / 2;
/// New audio between two attempts to choose the language.
const DETECT_EVERY: usize = RATE / 2;
/// Under this probability the detected language is a guess, and the last one used is the better guess.
const SURE: f32 = 0.6;
/// Before saying that somebody speaks a language that is not switched on: this much speech, and this sure. On recordings
/// of 30 languages nothing was mistaken above both. With 2.5 s of speech, or less sure, some close languages were.
const UNLISTED_AFTER: usize = RATE * 4;
const UNLISTED_SURE: f32 = 0.8;
/// How much of a dictation is kept in memory to find that out.
const UNLISTED_AUDIO: usize = RATE * 15;
/// How many phrases tinyasr listens for.
const PHRASES: usize = 64;
/// At most so many of them are names from the screen. The rest is for the user's vocabulary.
const SCREEN_NAMES: usize = 32;
/// When this much audio is waiting, the preview is dropped so that the final text is not late.
const MAX_BACKLOG: usize = RATE * 2;

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Config {
    pub models_dir: PathBuf,
    /// Codes from the catalog. With several, each dictation is in the one that is heard.
    pub languages: Vec<String>,
    /// Show text while the user speaks.
    pub preview: bool,
    /// Names and terms to listen for.
    pub vocabulary: Vec<String>,
    pub replacements: Vec<Replacement>,
    pub remove_fillers: bool,
    pub spoken_commands: bool,
    pub threads: usize,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            models_dir: PathBuf::new(),
            languages: vec!["en".into()],
            preview: true,
            vocabulary: vec![],
            replacements: vec![],
            remove_fillers: true,
            spoken_commands: true,
            threads: 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// The configuration is loaded and dictation can start.
    Ready { languages: Vec<String> },
    /// Model files that have to be installed first (catalog ids).
    Missing { packs: Vec<String> },
    /// The whole preview so far; replaces the previous one. The last `unsure` characters may still change.
    Partial { id: u64, text: String, unsure: usize },
    /// With several languages: the one this dictation is in.
    Language { id: u64, language: String },
    /// The finished text. Empty when no speech was heard.
    Final { id: u64, text: String, language: String, audio_seconds: f32, wait_ms: u64 },
    /// After `Final`: the dictation was surely in this language, which is not switched on.
    Unlisted { id: u64, language: String },
    /// `id` is 0 when it is not about a dictation.
    Error { id: u64, message: String },
}

enum Command {
    Configure(Box<Config>),
    Start(u64),
    Audio(Vec<f32>),
    Screen(u64, String),
    Finish,
    Cancel,
}

pub struct Engine {
    tx: Option<Sender<Command>>,
    worker: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn new(on_event: impl Fn(Event) + Send + 'static) -> Engine {
        let (tx, rx) = channel();
        let worker = std::thread::Builder::new().name("samo-engine".into()).spawn(move || run(rx, on_event));
        Engine { tx: Some(tx), worker: worker.ok() }
    }

    fn send(&self, c: Command) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(c);
        }
    }

    /// Loads what `config` needs; answers with `Ready`, `Missing` or `Error`. During a dictation it waits for the end.
    pub fn configure(&self, config: Config) {
        self.send(Command::Configure(Box::new(config)));
    }

    /// Starts a dictation. `id` comes back in its events. A dictation still running is dropped.
    pub fn start(&self, id: u64) {
        self.send(Command::Start(id));
    }

    /// Mono 16 kHz audio in [-1, 1], any length.
    pub fn push(&self, pcm: &[f32]) {
        self.send(Command::Audio(pcm.to_vec()));
    }

    /// What is on the screen during dictation `id`, nearest to the cursor first. Its names are listened for in this
    /// dictation only. Can come any time after `start`, and counts from the sentence being spoken.
    pub fn screen(&self, id: u64, text: String) {
        self.send(Command::Screen(id, text));
    }

    /// Ends the dictation; `Final` or `Error` follows.
    pub fn finish(&self) {
        self.send(Command::Finish);
    }

    /// Ends the dictation without a result.
    pub fn cancel(&self) {
        self.send(Command::Cancel);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.tx = None; // the worker's receive fails, which ends it
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

struct Loaded {
    config: Config,
    rules: Rules,
    models: Vec<Models>,
    /// Which of `models` has a language.
    model_of: HashMap<String, usize>,
    lid: tinyasr::lid::Model,
}

fn run(rx: Receiver<Command>, emit: impl Fn(Event)) {
    let mut loaded: Option<Loaded> = None;
    let mut last_language: Option<String> = None;
    let mut next: VecDeque<Command> = VecDeque::new();
    loop {
        let command = match next.pop_front() {
            Some(c) => c,
            None => match rx.recv() {
                Ok(c) => c,
                Err(_) => return,
            },
        };
        match command {
            Command::Configure(config) => match load(*config) {
                Ok(l) => {
                    emit(Event::Ready { languages: l.config.languages.clone() });
                    loaded = Some(l);
                }
                Err(e) => {
                    // while files are downloaded, dictation goes on as it was
                    if !matches!(e, Event::Missing { .. }) {
                        loaded = None;
                    }
                    emit(e);
                }
            },
            Command::Start(id) => {
                let Some(l) = &loaded else {
                    emit(Event::Error { id, message: "No speech model is loaded yet.".into() });
                    continue;
                };
                let done = catch_unwind(AssertUnwindSafe(|| dictate(l, id, &rx, &emit, &mut last_language)));
                match done {
                    Ok(commands) => next.extend(commands),
                    Err(_) => emit(Event::Error { id, message: "Speech recognition failed on this recording.".into() }),
                }
            }
            // left over from a dictation that ended early
            Command::Audio(_) | Command::Screen(..) | Command::Finish | Command::Cancel => {}
        }
    }
}

fn load(config: Config) -> Result<Loaded, Event> {
    let error = |message: String| Event::Error { id: 0, message };
    if config.languages.is_empty() {
        return Err(error("Choose at least one language.".into()));
    }
    let packs = catalog::packs_for(&config.languages).map_err(error)?;
    let dir = &config.models_dir;
    let missing: Vec<String> =
        catalog::SHARED.iter().chain(packs.iter().copied()).filter(|p| !p.installed(dir)).map(|p| p.id.into()).collect();
    if !missing.is_empty() {
        return Err(Event::Missing { packs: missing });
    }
    let file = |id: &str| catalog::pack(id).map(|p| p.path(dir)).unwrap_or_default();
    let (mut models, mut model_of) = (Vec::new(), HashMap::new());
    for p in packs {
        let mut m = Models::load_file(p.path(dir), file("vad")).map_err(|e| error(format!("{}: {e}", p.file)))?;
        m.set_threads(config.threads);
        m.set_para_file(Some(&file("paragraphs"))).map_err(|e| error(e.into()))?;
        for l in config.languages.iter().filter(|l| p.has(l)) {
            model_of.entry(l.clone()).or_insert(models.len());
        }
        models.push(m);
    }
    let mut lid = tinyasr::lid::Model::from_file(file("language-id")).map_err(|e| error(e.into()))?;
    let vad = std::fs::read(file("vad")).map_err(|e| error(e.to_string()))?;
    lid.set_vad(&vad).map_err(|e| error(e.into()))?;
    lid.set_threads(config.threads);
    let rules = Rules {
        remove_fillers: config.remove_fillers,
        spoken_commands: config.spoken_commands,
        replacements: config.replacements.clone(),
    };
    Ok(Loaded { config, rules, models, model_of, lid })
}

/// The recognizers of one dictation, once its language is known.
struct Recognizers<'m> {
    model: &'m Models,
    config: &'m Config,
    language: String,
    full: Transcription<'m>,
    words: Vec<Word>,
    live: Option<Live<'m>>,
}

struct Live<'m> {
    session: Session<'m>,
    fixed: Vec<Word>,
    open: Vec<Word>,
    tail: Vec<Word>,
    shown: (String, usize),
}

impl<'m> Recognizers<'m> {
    fn new(l: &'m Loaded, language: &str, screen: &str) -> Result<Recognizers<'m>, String> {
        let model = l.model_of.get(language).and_then(|&i| l.models.get(i)).ok_or("this language is not loaded")?;
        let full = Transcription::new(model, language, tinyasr::DEFAULT_BEAM)?;
        let live = if l.config.preview {
            let clock = Instant::now();
            let options =
                tinyasr::Options { clock: Some(Box::new(move || clock.elapsed().as_secs_f64())), ..Default::default() };
            let session = Session::new(model, language, options)?;
            Some(Live { session, fixed: vec![], open: vec![], tail: vec![], shown: Default::default() })
        } else {
            None
        };
        let mut new =
            Recognizers { model, config: &l.config, language: language.to_string(), full, words: vec![], live };
        new.listen_for(screen);
        Ok(new)
    }

    /// Sets the words to listen for: the vocabulary and the names on the screen, nearest first.
    fn listen_for(&mut self, screen: &str) {
        // only with a capital: everyday rare words ("migration") are heard well enough without help
        let mut names = self.model.rare_words(&self.language, screen, usize::MAX);
        names.retain(|w| w.contains(char::is_uppercase));
        names.sort_by_cached_key(|w| screen.find(w.as_str()));
        names.truncate(SCREEN_NAMES);
        let vocabulary = self.config.vocabulary.iter().map(|s| s.trim()).filter(|s| !s.is_empty());
        let mut phrases: Vec<&str> = vocabulary.take(PHRASES - names.len()).collect();
        phrases.extend(names.iter().map(String::as_str));
        self.full.set_context_phrases(&phrases, tinyasr::DEFAULT_CONTEXT_SCORE);
        if let Some(live) = &mut self.live {
            live.session.set_context_phrases(&phrases, tinyasr::DEFAULT_CONTEXT_SCORE);
        }
    }

    fn push(&mut self, pcm: &[f32]) {
        self.full.push(pcm);
        self.drain();
    }

    fn drain(&mut self) {
        for piece in self.full.by_ref() {
            self.words.extend(piece);
        }
    }

    /// The new preview, if it changed.
    fn preview(&mut self, pcm: &[f32]) -> Option<(String, usize)> {
        let live = self.live.as_mut()?;
        for e in live.session.push(pcm) {
            match e {
                tinyasr::Event::Commit(w) => {
                    live.fixed.extend(w);
                    live.open.clear();
                    live.tail.clear();
                }
                tinyasr::Event::Replace(w) => live.fixed = w,
                tinyasr::Event::Partial { open, tail } => (live.open, live.tail) = (open, tail),
                tinyasr::Event::Eou { .. } => {}
            }
        }
        let mut words = live.fixed.clone();
        words.extend(live.open.iter().cloned());
        let sure = text::join(&words).chars().count();
        words.extend(live.tail.iter().cloned());
        let text = text::join(&words);
        let unsure = text.chars().count().saturating_sub(sure);
        let new = (text, unsure); // the text can stay the same while more of it becomes certain
        (new != live.shown).then(|| {
            live.shown = new.clone();
            new
        })
    }

    fn finish(&mut self) -> String {
        self.full.finish();
        self.drain();
        text::join(&self.words)
    }
}

/// Chooses the language from the audio so far. None: not enough speech yet (never when `last_chance`, unless there is
/// no speech at all).
fn choose(l: &Loaded, audio: &[f32], last_chance: bool, last: Option<&str>) -> Option<String> {
    let languages = &l.config.languages;
    let speech = l.lid.speech(audio)?;
    if speech.is_empty() || (speech.len() < DETECT_AFTER && !last_chance) {
        return None;
    }
    let codes: Vec<&str> = languages.iter().map(String::as_str).collect();
    let (heard, p) = l.lid.detect(audio, &codes)?;
    let fallback = last.filter(|last| languages.iter().any(|l| l == last));
    Some(match fallback {
        Some(last) if p < SURE => last.to_string(),
        _ => heard,
    })
}

/// The language of `audio`, if it is surely one that samo has but that is not switched on.
fn unlisted(l: &Loaded, audio: &[f32]) -> Option<String> {
    let speech = l.lid.speech(audio)?;
    if speech.len() < UNLISTED_AFTER {
        return None;
    }
    // Of several spellings of a language the first one is the answer, so those switched on come first.
    let on = &l.config.languages;
    let all = catalog::PACKS.iter().flat_map(|p| p.languages).map(|(code, _)| *code);
    let codes: Vec<&str> = on.iter().map(String::as_str).chain(all).collect();
    let (heard, p) = l.lid.detect(&speech, &codes)?;
    (p >= UNLISTED_SURE && !on.contains(&heard)).then_some(heard)
}

/// Runs one dictation to its end. Returns the commands that arrived meanwhile and belong to what comes next.
fn dictate(
    l: &Loaded,
    id: u64,
    rx: &Receiver<Command>,
    emit: &impl Fn(Event),
    last_language: &mut Option<String>,
) -> Vec<Command> {
    let mut waiting: Vec<f32> = Vec::new(); // audio no recognizer has heard, while the language is open
    let mut beginning: Vec<f32> = Vec::new();
    let mut screen = String::new();
    let mut tried = 0;
    let mut total = 0;
    let mut recognizers: Option<Recognizers> = None;
    let mut later: Vec<Command> = Vec::new();
    let mut held: Option<Command> = None;
    let fail = |message: String| emit(Event::Error { id, message });

    if l.config.languages.len() == 1 {
        match Recognizers::new(l, &l.config.languages[0], &screen) {
            Ok(r) => recognizers = Some(r),
            Err(e) => {
                fail(e);
                return later;
            }
        }
    }
    loop {
        let command = match held.take() {
            Some(c) => c,
            None => match rx.recv() {
                Ok(c) => c,
                Err(_) => return later,
            },
        };
        match command {
            Command::Audio(mut pcm) => {
                // everything already queued, in one go
                while let Ok(c) = rx.try_recv() {
                    if let Command::Audio(more) = c {
                        pcm.extend(more);
                    } else {
                        held = Some(c);
                        break;
                    }
                }
                total += pcm.len();
                beginning.extend(pcm.iter().take(UNLISTED_AUDIO - beginning.len()));
                if recognizers.is_none() {
                    waiting.extend(&pcm);
                    if waiting.len() - tried < DETECT_EVERY {
                        continue;
                    }
                    tried = waiting.len();
                    let Some(language) = choose(l, &waiting, false, last_language.as_deref()) else { continue };
                    match Recognizers::new(l, &language, &screen) {
                        Ok(r) => recognizers = Some(r),
                        Err(e) => {
                            fail(e);
                            return later;
                        }
                    }
                    emit(Event::Language { id, language });
                    pcm = std::mem::take(&mut waiting);
                } else if pcm.len() > MAX_BACKLOG
                    && let Some(r) = &mut recognizers
                {
                    r.live = None;
                }
                let Some(r) = &mut recognizers else { continue };
                r.push(&pcm);
                // once the key is up only the final text matters
                if !matches!(held, Some(Command::Finish | Command::Cancel))
                    && let Some((text, unsure)) = r.preview(&pcm)
                {
                    emit(Event::Partial { id, text, unsure });
                }
            }
            Command::Screen(of, text) => {
                if of == id {
                    screen = text;
                    if let Some(r) = &mut recognizers {
                        r.listen_for(&screen);
                    }
                }
            }
            Command::Finish => {
                let released = Instant::now();
                if recognizers.is_none()
                    && let Some(language) = choose(l, &waiting, true, last_language.as_deref())
                {
                    match Recognizers::new(l, &language, &screen) {
                        Ok(mut r) => {
                            r.push(&waiting);
                            recognizers = Some(r);
                        }
                        Err(e) => {
                            fail(e);
                            return later;
                        }
                    }
                }
                let (text, language) = match &mut recognizers {
                    Some(r) => {
                        *last_language = Some(r.language.clone());
                        (text::clean(&r.finish(), &r.language, &l.rules), r.language.clone())
                    }
                    None => (String::new(), String::new()), // no speech
                };
                emit(Event::Final {
                    id,
                    text,
                    language,
                    audio_seconds: total as f32 / RATE as f32,
                    wait_ms: released.elapsed().as_millis() as u64,
                });
                // now, because nobody waits for it
                if let Some(language) = unlisted(l, &beginning) {
                    emit(Event::Unlisted { id, language });
                }
                return later;
            }
            Command::Cancel => return later,
            Command::Configure(_) => later.push(command),
            Command::Start(_) => {
                later.push(command);
                return later;
            }
        }
    }
}
