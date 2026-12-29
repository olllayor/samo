//! C API for the Mac app. Documented in `mac/Sources/CSamo/include/samo.h`.

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;

use crate::usage::Usage;
use crate::{Config, Engine, catalog};

type Callback = extern "C" fn(ctx: *mut c_void, json: *const c_char);

struct Host(Callback, *mut c_void);
// SAFETY: the header requires a callback and context that may be used from the engine's thread.
unsafe impl Send for Host {}

impl Host {
    fn call(&self, json: String) {
        if let Ok(s) = CString::new(json) {
            (self.0)(self.1, s.as_ptr());
        }
    }
}

/// # Safety
/// `p` is NULL or a NUL-terminated string.
unsafe fn string(p: *const c_char) -> Option<String> {
    if p.is_null() { None } else { unsafe { CStr::from_ptr(p) }.to_str().ok().map(str::to_string) }
}

fn give(s: String) -> *mut c_char {
    CString::new(s).map_or(std::ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
pub extern "C" fn samo_engine_new(callback: Callback, ctx: *mut c_void) -> *mut Engine {
    let host = Host(callback, ctx);
    Box::into_raw(Box::new(Engine::new(move |e| {
        if let Ok(json) = serde_json::to_string(&e) {
            host.call(json);
        }
    })))
}

/// # Safety
/// `e` comes from `samo_engine_new` and is not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_engine_free(e: *mut Engine) {
    if !e.is_null() {
        drop(unsafe { Box::from_raw(e) });
    }
}

/// # Safety
/// `e` is a live engine and `json` a NUL-terminated string. Returns NULL or an error to free.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_engine_configure(e: *const Engine, json: *const c_char) -> *mut c_char {
    let (Some(e), Some(json)) = (unsafe { e.as_ref() }, unsafe { string(json) }) else {
        return give("invalid argument".into());
    };
    match serde_json::from_str::<Config>(&json) {
        Ok(c) => {
            e.configure(c);
            std::ptr::null_mut()
        }
        Err(err) => give(err.to_string()),
    }
}

/// # Safety
/// `e` is NULL or a live engine.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_engine_start(e: *const Engine, id: u64) {
    if let Some(e) = unsafe { e.as_ref() } {
        e.start(id);
    }
}

/// # Safety
/// `e` is NULL or a live engine; `pcm` points to `n` floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_engine_push(e: *const Engine, pcm: *const f32, n: usize) {
    if let Some(e) = unsafe { e.as_ref() }
        && !pcm.is_null()
        && n > 0
    {
        e.push(unsafe { std::slice::from_raw_parts(pcm, n) });
    }
}

/// # Safety
/// `e` is NULL or a live engine; `text` is a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_engine_screen(e: *const Engine, id: u64, text: *const c_char) {
    if let (Some(e), Some(text)) = (unsafe { e.as_ref() }, unsafe { string(text) }) {
        e.screen(id, text);
    }
}

/// # Safety
/// `e` is NULL or a live engine.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_engine_finish(e: *const Engine) {
    if let Some(e) = unsafe { e.as_ref() } {
        e.finish();
    }
}

/// # Safety
/// `e` is NULL or a live engine.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_engine_cancel(e: *const Engine) {
    if let Some(e) = unsafe { e.as_ref() } {
        e.cancel();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn samo_catalog() -> *mut c_char {
    give(catalog::json())
}

/// # Safety
/// The arguments are NUL-terminated strings. Returns NULL or an error to free.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_install_pack(
    download: *const c_char,
    pack: *const c_char,
    models_dir: *const c_char,
) -> *mut c_char {
    let args = unsafe { (string(download), string(pack), string(models_dir)) };
    let (Some(download), Some(pack), Some(dir)) = args else { return give("invalid argument".into()) };
    let Some(pack) = catalog::pack(&pack) else { return give(format!("unknown model {pack}")) };
    match catalog::install(Path::new(&download), pack, Path::new(&dir)) {
        Ok(()) => std::ptr::null_mut(),
        Err(e) => give(e),
    }
}

/// # Safety
/// The arguments are NUL-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_fit(
    text: *const c_char,
    before: *const c_char,
    after: *const c_char,
    language: *const c_char,
) -> *mut c_char {
    let or_empty = |p| unsafe { string(p) }.unwrap_or_default();
    give(crate::text::fit(&or_empty(text), &or_empty(before), &or_empty(after), &or_empty(language)))
}

/// # Safety
/// The arguments are NUL-terminated strings. Returns NULL or JSON to free.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_corrections(old: *const c_char, new: *const c_char, dictated: *const c_char) -> *mut c_char {
    let (Some(old), Some(new), Some(dictated)) = (unsafe { (string(old), string(new), string(dictated)) }) else {
        return std::ptr::null_mut();
    };
    let found = crate::text::corrections(&old, &new, &dictated).and_then(|c| serde_json::to_string(&c).ok());
    found.map_or(std::ptr::null_mut(), give)
}

/// # Safety
/// The arguments are NUL-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_is_faithful(said: *const c_char, polished: *const c_char) -> bool {
    match unsafe { (string(said), string(polished)) } {
        (Some(said), Some(polished)) => crate::text::faithful(&said, &polished),
        _ => false,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn samo_usage_url() -> *mut c_char {
    crate::usage::url().map_or(std::ptr::null_mut(), give)
}

/// # Safety
/// `file` is a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_usage_open(file: *const c_char, alone: bool) -> *const Usage {
    unsafe { string(file) }.map_or(std::ptr::null(), |f| Box::into_raw(Box::new(Usage::open(f.into(), alone))))
}

/// # Safety
/// `u` is NULL or comes from `samo_usage_open`, strings are NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_usage_close(u: *const Usage) {
    if let Some(u) = unsafe { u.as_ref() } {
        u.close();
    }
}

/// # Safety
/// `u` is NULL or comes from `samo_usage_open`, strings are NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_usage_allow(u: *const Usage, yes: bool) {
    if let Some(u) = unsafe { u.as_ref() } {
        u.allow(yes);
    }
}

/// # Safety
/// `u` is NULL or comes from `samo_usage_open`, strings are NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_usage_count(u: *const Usage, what: *const c_char) {
    if let (Some(u), Some(what)) = (unsafe { u.as_ref() }, unsafe { string(what) }) {
        u.count(&what);
    }
}

/// # Safety
/// `u` is NULL or comes from `samo_usage_open`, strings are NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_usage_step(u: *const Usage, what: *const c_char) {
    if let (Some(u), Some(what)) = (unsafe { u.as_ref() }, unsafe { string(what) }) {
        u.step(&what);
    }
}

/// # Safety
/// `u` is NULL or comes from `samo_usage_open`, strings are NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_usage_doing(u: *const Usage, what: u8) {
    if let Some(u) = unsafe { u.as_ref() } {
        u.doing(what);
    }
}

/// # Safety
/// `u` is NULL or comes from `samo_usage_open`, strings are NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_usage_froze(u: *const Usage) {
    if let Some(u) = unsafe { u.as_ref() } {
        u.froze();
    }
}

/// # Safety
/// `u` is NULL or comes from `samo_usage_open`, strings are NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_usage_next(u: *const Usage, system: *const c_char, region: *const c_char) -> *mut c_char {
    let args = unsafe { (u.as_ref(), string(system), string(region)) };
    let (Some(u), Some(system), Some(region)) = args else { return std::ptr::null_mut() };
    u.next(&system, &region).map_or(std::ptr::null_mut(), give)
}

/// # Safety
/// `u` is NULL or comes from `samo_usage_open`, strings are NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_usage_sent(u: *const Usage, done: bool) {
    if let Some(u) = unsafe { u.as_ref() } {
        u.sent(done);
    }
}

/// # Safety
/// `s` is NULL or a string returned by this API, not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn samo_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(unsafe { CString::from_raw(s) });
    }
}
