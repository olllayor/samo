//! Whole dictations with the real models. Needs `scripts/fetch-models.sh en ru uz-Latn`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use samo_core::{Config, Engine, Event};

const JFK: &str = "And so my fellow Americans. Ask not what your country can do for you. Ask what you can do for your country.";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn config(languages: &[&str]) -> Config {
    let languages = languages.iter().map(|s| s.to_string()).collect();
    Config { models_dir: root().join("models"), languages, ..Default::default() }
}

fn start(c: Config) -> (Engine, Receiver<Event>) {
    let (tx, rx) = channel();
    let e = Engine::new(move |e| drop(tx.send(e)));
    e.configure(c);
    (e, rx)
}

fn next(rx: &Receiver<Event>) -> Event {
    rx.recv_timeout(Duration::from_secs(60)).expect("the engine answers")
}

fn ready(c: Config) -> (Engine, Receiver<Event>) {
    let (e, rx) = start(c);
    match next(&rx) {
        Event::Ready { .. } => (e, rx),
        other => panic!("run scripts/fetch-models.sh en ru uz-Latn first: {other:?}"),
    }
}

/// Text, language and number of previews of dictation `want`.
fn result(rx: &Receiver<Event>, want: u64) -> (String, String, usize) {
    let mut previews = 0;
    loop {
        match next(rx) {
            Event::Language { id, .. } => assert_eq!(id, want),
            Event::Partial { id, text, unsure } => {
                assert_eq!(id, want);
                assert!(unsure <= text.chars().count());
                previews += 1;
            }
            Event::Final { id, text, language, .. } => {
                assert_eq!(id, want);
                return (text, language, previews);
            }
            other => panic!("{other:?}"),
        }
    }
}

fn jfk() -> Vec<f32> {
    wav("jfk")
}

fn wav(name: &str) -> Vec<f32> {
    let b = std::fs::read(root().join(format!("testdata/{name}.wav"))).unwrap();
    let data = b.windows(4).position(|w| w == b"data").unwrap() + 8;
    b[data..].as_chunks::<2>().0.iter().map(|x| i16::from_le_bytes(*x) as f32 / 32768.0).collect()
}

fn say(e: &Engine, id: u64, pcm: &[f32], pace: Duration) {
    e.start(id);
    for c in pcm.chunks(1600) {
        e.push(c);
        std::thread::sleep(pace);
    }
    e.finish();
}

#[test]
fn transcribes_with_previews() {
    let (e, rx) = ready(config(&["en"]));
    say(&e, 7, &jfk(), Duration::from_millis(40));
    let (text, language, previews) = result(&rx, 7);
    assert_eq!((text.as_str(), language.as_str()), (JFK, "en"));
    assert!(previews > 3, "{previews} previews");
}

#[test]
fn hears_which_language_it_is_even_in_a_short_clip() {
    let (e, rx) = ready(config(&["ru", "uz-Latn", "en"]));
    say(&e, 1, &jfk(), Duration::ZERO);
    let (text, language, _) = result(&rx, 1);
    assert_eq!((text.as_str(), language.as_str()), (JFK, "en"));
    say(&e, 2, &jfk()[..16_000 * 26 / 10], Duration::ZERO);
    let (text, language, _) = result(&rx, 2);
    assert_eq!(language, "en");
    assert!(text.to_lowercase().contains("my fellow americans"), "{text}");
}

#[test]
fn says_when_a_language_is_spoken_that_is_not_switched_on() {
    let (e, rx) = ready(config(&["ru", "uz-Latn"]));
    say(&e, 1, &jfk(), Duration::ZERO);
    result(&rx, 1);
    assert_eq!(next(&rx), Event::Unlisted { id: 1, language: "en".into() });
    // too little speech to be sure
    say(&e, 2, &jfk()[..16_000 * 3], Duration::ZERO);
    result(&rx, 2);
    // switched on: nothing to say, or the next result would meet it
    e.configure(config(&["en"]));
    assert!(matches!(next(&rx), Event::Ready { .. }));
    say(&e, 3, &jfk(), Duration::ZERO);
    result(&rx, 3);
    say(&e, 4, &jfk(), Duration::ZERO);
    result(&rx, 4);
}

#[test]
fn keeps_working_while_another_language_is_downloaded() {
    let (e, rx) = ready(config(&["en"]));
    e.configure(config(&["en", "ka"]));
    assert!(matches!(next(&rx), Event::Missing { .. }));
    say(&e, 1, &jfk(), Duration::ZERO);
    assert_eq!(result(&rx, 1).0, JFK);
}

#[test]
fn silence_and_nothing_give_no_text() {
    for languages in [&["en"][..], &["en", "ru"]] {
        let (e, rx) = ready(config(languages));
        say(&e, 1, &vec![0.0; 32_000], Duration::ZERO);
        assert_eq!(result(&rx, 1).0, "");
        say(&e, 2, &[], Duration::ZERO);
        assert_eq!(result(&rx, 2).0, "");
        // quiet hiss
        let mut x = 1u32;
        let hiss: Vec<f32> = (0..48_000)
            .map(|_| {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                (x as f32 / u32::MAX as f32 - 0.5) * 0.01
            })
            .collect();
        say(&e, 3, &hiss, Duration::ZERO);
        assert_eq!(result(&rx, 3).0, "");
    }
}

#[test]
fn cancelled_and_replaced_dictations_give_nothing() {
    let (e, rx) = ready(Config { preview: false, ..config(&["en"]) });
    e.start(1);
    e.push(&jfk());
    e.cancel();
    e.start(2);
    e.push(&jfk());
    // new settings during a dictation wait for its end, also when the next one cuts it off
    e.configure(Config { preview: false, ..config(&["ru", "en"]) });
    say(&e, 3, &jfk(), Duration::ZERO);
    assert_eq!(next(&rx), Event::Ready { languages: vec!["ru".into(), "en".into()] });
    assert_eq!(result(&rx, 3), (JFK.into(), "en".into(), 0));
}

#[test]
fn a_long_dictation_does_not_make_the_wait_longer() {
    let (e, rx) = ready(config(&["en"]));
    let mut pcm = Vec::new();
    for _ in 0..12 {
        pcm.extend(jfk());
        pcm.extend([0.0; 12_000]);
    }
    e.start(1);
    for c in pcm.chunks(16_000) {
        e.push(c);
    }
    std::thread::sleep(Duration::from_secs(5)); // the engine has caught up, as it does while someone talks
    e.finish();
    loop {
        match next(&rx) {
            Event::Final { text, wait_ms, audio_seconds, .. } => {
                assert!(audio_seconds > 130.0);
                assert_eq!(text.matches("fellow Americans").count(), 12, "{text}");
                assert!(wait_ms < 1500, "{wait_ms} ms");
                break;
            }
            Event::Partial { .. } => {}
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn spells_names_as_the_screen_does_in_that_dictation_only() {
    let screen = "Nilufar Karimova\nThe invoice from Kapitalbank is overdue.\nReply Forward Share";
    for languages in [&["en"][..], &["en", "ru"]] {
        let (e, rx) = ready(config(languages));
        say(&e, 1, &wav("names"), Duration::ZERO);
        assert!(!result(&rx, 1).0.contains("Nilufar"));
        e.start(2);
        e.push(&wav("names")[..16_000]);
        e.screen(1, "Nilufra".into()); // late, from the one before
        e.screen(2, screen.into());
        e.push(&wav("names")[16_000..]);
        e.finish();
        let (text, ..) = result(&rx, 2);
        assert!(text.starts_with("Please ask Nilufar about the invoice"), "{text}");
        say(&e, 3, &wav("names"), Duration::ZERO);
        assert!(!result(&rx, 3).0.contains("Nilufar"));
        // names that are not said change nothing
        e.start(4);
        e.screen(4, screen.into());
        e.push(&jfk());
        e.finish();
        assert_eq!(result(&rx, 4).0, JFK);
    }
}

#[test]
fn says_which_files_are_missing() {
    let (_e, rx) = start(Config { models_dir: "/nonexistent".into(), ..config(&["en", "uz-Latn"]) });
    let packs = ["vad", "language-id", "paragraphs", "uz"].map(String::from).to_vec();
    assert_eq!(next(&rx), Event::Missing { packs });
}
