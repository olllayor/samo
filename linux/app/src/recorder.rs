//! The microphone as mono 16 kHz samples. It is only on during a dictation.
//!
//! PulseAudio's simple API, which PipeWire speaks too. The sound server picks the microphone the user chose in the
//! system settings and converts its sound.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use libpulse_binding::def::BufferAttr;
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::Direction;
use libpulse_simple_binding::Simple;
use samo_core::Engine;

use crate::{Msg, Outbox};

const RATE: u32 = 16_000;
/// Samples in one piece: 20 ms, which is also one step of the meter.
const PIECE: usize = 320;
/// Words often end a little after the key comes up.
const TAIL: Duration = Duration::from_millis(80);

#[derive(Clone, Copy)]
enum State {
    Running,
    /// The key came up. What was said until then may still be on its way.
    Ending(Instant),
    Over,
}

/// One recording. Whoever turns `State` to `Over` ends the dictation in the engine, so that happens once, and nothing
/// of this recording can get into the next one.
pub struct Recording {
    state: Arc<Mutex<State>>,
    engine: Arc<Engine>,
}

impl Recording {
    /// The engine must have been told to start dictation `id`.
    pub fn start(id: u64, engine: Arc<Engine>, out: Outbox) -> Recording {
        let state = Arc::new(Mutex::new(State::Running));
        let recording = Recording { state: state.clone(), engine: engine.clone() };
        std::thread::spawn(move || {
            if let Err(e) = record(id, &state, &engine, &out)
                && let Ok(mut s) = state.lock()
                && !matches!(*s, State::Over)
            {
                *s = State::Over;
                engine.cancel();
                out.send(Msg::MicrophoneFailed(id, e));
            }
        });
        recording
    }

    /// The key came up now. The engine gets the rest of the sound, then finishes.
    pub fn finish(&self) {
        if let Ok(mut s) = self.state.lock()
            && matches!(*s, State::Running)
        {
            *s = State::Ending(Instant::now());
        }
    }

    /// Ends right away; the engine finishes with what it has. Does nothing when the recording is over.
    pub fn finish_now(&self) {
        self.end(Engine::finish);
    }

    pub fn cancel(&self) {
        self.end(Engine::cancel);
    }

    fn end(&self, tell: impl Fn(&Engine)) {
        if let Ok(mut s) = self.state.lock()
            && !matches!(*s, State::Over)
        {
            *s = State::Over;
            tell(&self.engine);
        }
    }
}

fn record(id: u64, state: &Mutex<State>, engine: &Engine, out: &Outbox) -> Result<(), String> {
    let spec = Spec { format: Format::FLOAT32NE, channels: 1, rate: RATE };
    let bytes = (PIECE * 4) as u32;
    let attributes = BufferAttr { maxlength: u32::MAX, tlength: u32::MAX, prebuf: u32::MAX, minreq: u32::MAX, fragsize: bytes };
    let error = |e: libpulse_binding::error::PAErr| e.to_string().unwrap_or_else(|| "The microphone did not start.".into());
    let microphone = Simple::new(None, "samo", Direction::Record, None, "Dictation", &spec, None, Some(&attributes))
        .map_err(error)?;
    let mut raw = [0u8; PIECE * 4];
    let mut live = false;
    loop {
        microphone.read(&mut raw).map_err(error)?;
        let samples: Vec<f32> = raw.as_chunks::<4>().0.iter().map(|b| f32::from_ne_bytes(*b)).collect();
        let mut s = state.lock().map_err(|_| "the recording broke off")?;
        if matches!(*s, State::Over) {
            return Ok(());
        }
        engine.push(&samples);
        if !std::mem::replace(&mut live, true) {
            out.send(Msg::MicrophoneLive(id));
        }
        out.send(Msg::Level(id, level(&samples)));
        if let State::Ending(released) = *s {
            // how old the sound is that comes next
            let behind = microphone.get_latency().map(|l| Duration::from_micros(l.0)).unwrap_or_default();
            if released.elapsed() >= TAIL + behind {
                *s = State::Over;
                engine.finish();
                return Ok(());
            }
        }
    }
}

/// Loudness from 0 to 1.
fn level(samples: &[f32]) -> f32 {
    let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32;
    ((10.0 * power.max(1e-9).log10() + 55.0) / 42.0).clamp(0.0, 1.0)
}

/// Two short, quiet tones: rising when samo starts to listen, falling when it stops.
pub fn play_start() {
    play(520.0, 780.0);
}

pub fn play_stop() {
    play(700.0, 470.0);
}

fn play(from: f32, to: f32) {
    std::thread::spawn(move || {
        let rate = 44_100;
        let count = rate * 9 / 100;
        let mut phase = 0.0;
        let samples = (0..count).flat_map(|i| {
            let t = i as f32 / count as f32;
            phase += std::f32::consts::TAU * (from + (to - from) * t) / rate as f32;
            let envelope = (std::f32::consts::PI * t.powf(0.6)).sin(); // no click at either end
            (phase.sin() * envelope * 0.16).to_ne_bytes()
        });
        let samples: Vec<u8> = samples.collect();
        let spec = Spec { format: Format::FLOAT32NE, channels: 1, rate };
        // without sound output there is simply no tone
        if let Ok(speaker) = Simple::new(None, "samo", Direction::Playback, None, "Tone", &spec, None, None) {
            let _ = speaker.write(&samples).and_then(|()| speaker.drain());
        }
    });
}
