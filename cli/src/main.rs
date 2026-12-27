//! `samo transcribe recording.wav --lang en,ru`: the app's speech core on a file, for trying and testing it.
//! `samo packs en ru`: the model files those languages need, for scripts/fetch-models.sh.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::channel;

use samo_core::{Config, Engine, Event, catalog};

const USAGE: &str = "usage:
  samo transcribe FILE.wav [--lang en,ru] [--models DIR] [--vocab A,B] [--screen TEXT] [--realtime]   (WAV: 16 kHz, 16-bit, mono)
  samo packs LANG...";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("transcribe") => transcribe(&args[1..]),
        Some("packs") => packs(&args[1..]),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn packs(languages: &[String]) -> Result<(), String> {
    for p in catalog::SHARED.iter().chain(catalog::packs_for(languages)?) {
        println!("{} {} {}", p.file, p.sha256, p.url());
    }
    Ok(())
}

fn transcribe(args: &[String]) -> Result<(), String> {
    let list = |s: &str| s.split(',').map(str::to_string).collect::<Vec<_>>();
    let mut config = Config { models_dir: PathBuf::from("models"), ..Default::default() };
    let (mut file, mut screen, mut realtime) = (None, None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--lang" => config.languages = list(value()?),
            "--models" => config.models_dir = value()?.into(),
            "--vocab" => config.vocabulary = list(value()?),
            "--screen" => screen = Some(value()?.clone()),
            "--realtime" => realtime = true,
            _ if file.is_none() && !a.starts_with("--") => file = Some(a.clone()),
            _ => return Err(USAGE.into()),
        }
    }
    let file = file.ok_or(USAGE)?;
    let pcm = wav(&std::fs::read(&file).map_err(|e| format!("{file}: {e}"))?)?;

    let (tx, rx) = channel();
    let engine = Engine::new(move |e| {
        let _ = tx.send(e);
    });
    engine.configure(config);
    for e in &rx {
        match e {
            Event::Ready { .. } => break,
            Event::Missing { packs } => {
                return Err(format!("missing model files: {}. Run scripts/fetch-models.sh.", packs.join(", ")));
            }
            Event::Error { message, .. } => return Err(message),
            _ => {}
        }
    }
    engine.start(1);
    if let Some(text) = screen {
        engine.screen(1, text);
    }
    for chunk in pcm.chunks(1600) {
        engine.push(chunk);
        if realtime {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    engine.finish();
    for e in &rx {
        match e {
            Event::Partial { text, .. } if realtime => eprintln!("… {text}"),
            Event::Final { text, language, audio_seconds, wait_ms, .. } => {
                println!("{text}");
                eprintln!("[{language}, {audio_seconds:.1} s of audio, {wait_ms} ms after the end]");
                return Ok(());
            }
            Event::Error { message, .. } => return Err(message),
            _ => {}
        }
    }
    Err("the engine stopped".into())
}

/// Samples of a 16 kHz, 16-bit, mono WAV file.
fn wav(b: &[u8]) -> Result<Vec<f32>, String> {
    let convert = "expected a 16 kHz, 16-bit, mono WAV. Convert with: ffmpeg -i in -ar 16000 -ac 1 -c:a pcm_s16le out.wav";
    let u16_at = |i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]));
    let u32_at = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    if b.get(..4) != Some(b"RIFF") || b.get(8..12) != Some(b"WAVE") {
        return Err(convert.into());
    }
    let (mut at, mut format_ok) = (12, false);
    while let (Some(id), Some(len)) = (b.get(at..at + 4), u32_at(at + 4)) {
        let body = at + 8;
        if id == b"fmt " {
            format_ok = u16_at(body + 2) == Some(1) && u32_at(body + 4) == Some(16_000) && u16_at(body + 14) == Some(16);
        } else if id == b"data" {
            if !format_ok {
                return Err(convert.into());
            }
            let end = body.saturating_add(len as usize).min(b.len());
            return Ok(b[body..end].as_chunks::<2>().0.iter().map(|x| i16::from_le_bytes(*x) as f32 / 32768.0).collect());
        }
        at = body + len as usize + (len as usize & 1);
    }
    Err(convert.into())
}
