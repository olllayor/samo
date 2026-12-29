//! samo's speech core: microphone audio in, clean text out. It never uses the network.
//!
//! - [`engine`] owns a worker thread that loads models and runs dictations.
//! - [`text`] turns recognized words into the text that gets typed.
//! - [`catalog`] lists the downloadable language packs and installs them.
//! - [`usage`] counts use and trouble, and writes what the apps may send unless the user turns it off.
//! - [`ffi`] is the C API the Mac app uses (`mac/Sources/CSamo/include/samo.h`).

pub mod catalog;
pub mod engine;
pub mod ffi;
pub mod text;
pub mod usage;

pub use engine::{Config, Engine, Event};
