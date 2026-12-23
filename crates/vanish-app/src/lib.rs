//! Vanish Browser application crate.
//!
//! The Windows sandbox build is a `cdylib` loaded by the CEF bootstrap
//! executable. `RunWinMain` (in `win.rs`) is the entry point called by the
//! bootstrap. Application state, CEF event handling and panels live here.

pub mod entry;
pub mod host;
pub mod panels;
pub mod selftest;
pub mod state;

#[cfg(all(target_os = "windows", feature = "sandbox"))]
mod win;
