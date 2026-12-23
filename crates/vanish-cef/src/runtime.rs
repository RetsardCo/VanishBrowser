//! CEF settings and per-session request context creation.

use std::path::Path;

use cef::*;

/// Build the global CEF settings.
///
/// * The Chromium sandbox is always on (`no_sandbox = 0`); on Windows the
///   bundled CEF bootstrap executable passes the sandbox info pointer.
/// * The global cache root is a Vanish-owned directory, and session cookies
///   are not persisted.
/// * Remote debugging is off. Certificate checks stay on (CEF default).
pub fn build_settings(root_cache: &Path) -> Settings {
    let root = root_cache.to_string_lossy().to_string();
    Settings {
        no_sandbox: 0,
        root_cache_path: CefString::from(root.as_str()),
        persist_session_cookies: 0,
        multi_threaded_message_loop: 0,
        external_message_pump: 0,
        windowless_rendering_enabled: 0,
        remote_debugging_port: 0,
        // No chrome_debug.log file: Chromium log lines can hold URLs.
        log_severity: LogSeverity::DISABLE,
        ..Default::default()
    }
}

/// Create an isolated, in-memory (off-the-record) CEF request context.
///
/// The request context settings stay empty, so CEF creates a fresh incognito
/// profile: cookies, cache, local storage, IndexedDB, service workers and
/// Cache Storage live in memory for the life of this context only and nothing
/// profile-specific is written to disk (cef_types.h, `cache_path`). This keeps
/// each session isolated and lets Vanish delete the session folder at once,
/// and it avoids the Windows MAX_PATH failure of disk-backed Cache Storage.
///
/// The context is verified to be a non-global context with an empty cache
/// path.
pub fn create_request_context() -> Result<RequestContext, String> {
    let settings = RequestContextSettings::default();
    let context = request_context_create_context(Some(&settings), None)
        .ok_or_else(|| "CEF failed to create a session request context".to_string())?;
    if context.is_global() != 0 {
        return Err("CEF returned the shared global request context".to_string());
    }
    let userfree = context.cache_path();
    let actual = CefString::from(&userfree).to_string();
    if !actual.is_empty() {
        return Err("request context is not in-memory".to_string());
    }
    Ok(context)
}
