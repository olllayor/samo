//! Downloads the language models. Only this and `usage` use the network.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU64, Ordering};

use samo_core::catalog;

use crate::store::models_dir;
use crate::{Msg, Outbox};

/// (code, name) of every language, by name.
pub fn languages() -> Vec<(&'static str, &'static str)> {
    let mut all: Vec<_> = catalog::PACKS.iter().flat_map(|p| p.languages.iter().copied()).collect();
    all.sort_by_key(|(code, name)| (*name, *code));
    all.dedup();
    all
}

pub fn name(code: &str) -> &str {
    catalog::PACKS.iter().flat_map(|p| p.languages).find(|(c, _)| *c == code).map_or(code, |(_, name)| name)
}

pub struct Downloads {
    /// Only the newest download goes on.
    newest: Arc<AtomicU64>,
    /// One at a time puts files in place.
    installing: Arc<Mutex<()>>,
    out: Outbox,
}

impl Downloads {
    pub fn new(out: Outbox) -> Downloads {
        Downloads { newest: Arc::default(), installing: Arc::default(), out }
    }

    /// `Msg::Download`s follow, then `Msg::Downloaded`. A download already running is replaced.
    pub fn install(&self, packs: Vec<String>) {
        let mine = self.newest.fetch_add(1, Ordering::SeqCst) + 1;
        let (newest, installing, out) = (self.newest.clone(), self.installing.clone(), self.out.clone());
        std::thread::spawn(move || {
            let current = || newest.load(Ordering::SeqCst) == mine;
            let result = install(&packs, mine, &current, &installing, &|p| out.send(Msg::Download(p)));
            if current() {
                out.send(Msg::Downloaded(result));
            }
        });
    }
}

fn install(
    ids: &[String],
    run: u64,
    current: &dyn Fn() -> bool,
    installing: &Mutex<()>,
    progress: &dyn Fn(f64),
) -> Result<(), String> {
    let packs: Vec<_> = ids.iter().filter_map(|id| catalog::pack(id)).collect();
    let total = packs.iter().map(|p| p.bytes).sum::<u64>().max(1) as f64;
    let folder = models_dir();
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut done = 0;
    progress(0.0);
    for pack in packs {
        let file = folder.join(format!("{}.{run}.download", pack.file));
        let result = fetch(&pack.url(), pack.bytes, &file, current, &mut |n| progress(((done + n) as f64 / total).min(1.0)))
            .and_then(|()| {
                let _one = installing.lock();
                if current() { catalog::install(&file, pack, &folder) } else { Err(REPLACED.into()) }
            });
        let _ = fs::remove_file(&file);
        result?;
        done += pack.bytes;
    }
    Ok(())
}

const REPLACED: &str = "replaced by another download";

pub fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_connect(Some(std::time::Duration::from_secs(20)))
        .timeout_recv_response(Some(std::time::Duration::from_secs(30)))
        .timeout_recv_body(Some(std::time::Duration::from_secs(30 * 60)))
        .build();
    ureq::Agent::new_with_config(config)
}

/// Reads no more than `size`. Whether it is the right file shows in its checksum.
fn fetch(
    url: &str,
    size: u64,
    file: &std::path::Path,
    current: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), String> {
    let mut answer = agent().get(url).call().map_err(|e| e.to_string())?;
    let mut body = answer.body_mut().as_reader().take(size);
    let mut out = File::create(file).map_err(|e| e.to_string())?;
    let (mut buffer, mut written) = (vec![0; 128 * 1024], 0);
    loop {
        let n = body.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        if !current() {
            return Err(REPLACED.into());
        }
        out.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        written += n as u64;
        progress(written);
    }
}
