//! Vanish-owned data directory layout.
//!
//! All paths derive from `%LOCALAPPDATA%\Vanish` (or `VANISH_DATA_DIR` for
//! tests). Nothing in this module ever points at a user profile directory or
//! a broad temporary directory.

use std::path::{Path, PathBuf};

/// Environment variable that overrides the base data directory (used by tests).
pub const DATA_DIR_ENV: &str = "VANISH_DATA_DIR";

/// File name that marks a portable copy next to the executable.
pub const PORTABLE_MARKER: &str = "portable.flag";
/// Data folder created next to the executable in a portable copy.
pub const PORTABLE_DATA_DIR: &str = "VanishData";

/// Portable data directory: `<exe folder>\VanishData` when a `portable.flag`
/// file sits next to the executable (for example on a USB flash drive).
pub fn portable_base_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    if !dir.join(PORTABLE_MARKER).is_file() {
        return None;
    }
    Some(dir.join(PORTABLE_DATA_DIR))
}

/// Return the Vanish base directory.
///
/// `%VANISH_DATA_DIR%` when set (tests), then the portable folder next to the
/// executable, then `%LOCALAPPDATA%\Vanish`.
pub fn base_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(DATA_DIR_ENV) {
        if !dir.is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    if let Some(dir) = portable_base_dir() {
        return Some(dir);
    }
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(|v| PathBuf::from(v).join("Vanish"))
}

/// Root for temporary runtime state: one subdirectory per application launch.
pub fn runtime_root() -> Option<PathBuf> {
    base_dir().map(|b| b.join("Runtime"))
}

/// Persistent application configuration (not browsing data).
pub fn config_dir() -> Option<PathBuf> {
    base_dir().map(|b| b.join("config"))
}

/// Persistent filter list store (not browsing data).
pub fn filter_dir() -> Option<PathBuf> {
    base_dir().map(|b| b.join("Filters"))
}

/// Local diagnostic logs.
pub fn logs_dir() -> Option<PathBuf> {
    base_dir().map(|b| b.join("Logs"))
}

/// True when `child` is lexically inside `parent` (after both are absolute and
/// normalized). Used with canonicalized paths in the session crate.
pub fn path_is_within(parent: &Path, child: &Path) -> bool {
    let Ok(parent) = parent.canonicalize() else {
        return false;
    };
    let Ok(child) = child.canonicalize() else {
        return false;
    };
    child != parent && child.starts_with(&parent)
}
