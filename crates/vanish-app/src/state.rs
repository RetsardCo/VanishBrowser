//! Application state and session lifecycle logic.
//!
//! All state lives behind one mutex (`APP`). Functions take `&mut AppState`
//! and record follow-up work in a [`Post`] value. UI and CEF calls that can
//! re-enter the host (`Chrome::refresh`, `open_panel`, browser closes, quit)
//! run only in [`run_post`], after the state lock is released.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use cef::sys::cef_window_handle_t;

fn to_cef_hwnd(hwnd: isize) -> cef_window_handle_t {
    cef::sys::HWND(hwnd as *mut cef::sys::HWND__)
}

fn from_cef_hwnd(hwnd: cef_window_handle_t) -> isize {
    hwnd.0 as isize
}
use cef::*;
use vanish_cef::{CefEvents, DownloadUpdate, create_client};
use vanish_core::log;
use vanish_core::policy::{host_of, sanitize_filename, unique_file_name};
use vanish_core::settings::AppSettings;
use vanish_core::{
    OmniboxResult, SEARCH_ENGINES, is_allowed_navigation_url, resolve_omnibox_input_with_engine,
    search_engine_by_id,
};

/// Built-in ad rules that are always active while filtering is on. They block
/// YouTube's ad endpoints. Video ads inside the player are removed by the
/// in-page YouTube ad skipper in `vanish-cef`.
pub const BUILT_IN_AD_RULES: &str = "\
||youtube.com/api/stats/ads^\n\
||youtube.com/pagead/^\n\
||youtube.com/get_midroll_info^\n\
||youtubei.googleapis.com/youtubei/v1/player/ad_break^\n";
use vanish_filter::lists::update_lists;
use vanish_filter::{BlockCategory, FilterEngine, FilterStore, MatchOutcome, fetch_list};
use vanish_platform as platform;
use vanish_session::runtime::delete_session_dir;
use vanish_session::{
    CleanupError, CleanupReport, RuntimeRoot, SessionMachine, SessionPaths, SessionPhase,
};
use vanish_ui::{Chrome, PanelKind, Rect, SessionItem, Shortcut, TabItem, UiAction, UiModel};

use crate::host::AppHost;

// ---------------------------------------------------------------------------
// Globals
// ---------------------------------------------------------------------------

static APP: Mutex<Option<AppState>> = Mutex::new(None);
static CHROME: Mutex<Option<Chrome>> = Mutex::new(None);
static REQ_MAP: Mutex<Option<HashMap<u64, Arc<SessionShared>>>> = Mutex::new(None);
static UI_ALIVE: AtomicBool = AtomicBool::new(true);

pub fn with_state<R>(f: impl FnOnce(&mut AppState) -> R) -> Option<R> {
    let mut guard = APP.lock().unwrap_or_else(|p| p.into_inner());
    let st = guard.as_mut()?;
    Some(f(st))
}

pub fn install_state(state: AppState) -> bool {
    let mut guard = APP.lock().unwrap_or_else(|p| p.into_inner());
    if guard.is_some() {
        return false;
    }
    *guard = Some(state);
    true
}

pub fn install_chrome(chrome: Chrome) {
    let mut guard = CHROME.lock().unwrap_or_else(|p| p.into_inner());
    *guard = Some(chrome);
}

pub fn chrome() -> Option<Chrome> {
    *CHROME.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn ui_alive() -> bool {
    UI_ALIVE.load(Ordering::SeqCst)
}

pub fn set_ui_alive(alive: bool) {
    UI_ALIVE.store(alive, Ordering::SeqCst);
}

fn req_map_insert(token: u64, shared: Arc<SessionShared>) {
    let mut guard = REQ_MAP.lock().unwrap_or_else(|p| p.into_inner());
    guard.get_or_insert_with(HashMap::new).insert(token, shared);
}

fn req_map_remove(token: u64) {
    let mut guard = REQ_MAP.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(map) = guard.as_mut() {
        map.remove(&token);
    }
}

fn req_map_get(token: u64) -> Option<Arc<SessionShared>> {
    let guard = REQ_MAP.lock().unwrap_or_else(|p| p.into_inner());
    guard.as_ref().and_then(|m| m.get(&token)).cloned()
}

// ---------------------------------------------------------------------------
// Task posting
// ---------------------------------------------------------------------------

mod task {
    use cef::*;
    use std::sync::Arc;

    wrap_task! {
        struct PostedTask {
            func: Arc<dyn Fn() + Send + Sync>,
        }

        impl Task {
            fn execute(&self) {
                (self.func)();
            }
        }
    }

    /// Run `func` on the CEF UI thread. Does nothing after UI shutdown.
    pub fn post_to_ui(func: impl FnOnce() + Send + 'static) {
        if !crate::state::ui_alive() {
            return;
        }
        let slot = std::sync::Mutex::new(Some(func));
        let func: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            if let Ok(mut guard) = slot.lock() {
                if let Some(f) = guard.take() {
                    f();
                }
            }
        });
        let mut task = PostedTask::new(func);
        post_task(ThreadId::UI, Some(&mut task));
    }
}

pub use task::post_to_ui;

// ---------------------------------------------------------------------------
// Data model
// ---------------------------------------------------------------------------

/// Shared part of a filter engine plus per-session counters. Reachable from
/// network request checks on the IO thread.
pub struct FilterRuntime {
    pub engine: FilterEngine,
    pub enabled: AtomicBool,
    pub lists_loaded: AtomicBool,
}

pub struct SessionShared {
    #[allow(dead_code)]
    pub id: String,
    pub filter: Arc<FilterRuntime>,
    pub allowlist: Mutex<HashSet<String>>,
    pub ads_blocked: AtomicU64,
    pub trackers_blocked: AtomicU64,
}

impl SessionShared {
    fn new(id: String, filter: Arc<FilterRuntime>) -> Self {
        Self {
            id,
            filter,
            allowlist: Mutex::new(HashSet::new()),
            ads_blocked: AtomicU64::new(0),
            trackers_blocked: AtomicU64::new(0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    InProgress,
    Complete,
    Canceled,
    Interrupted,
    Saved,
}

pub struct DownloadEntry {
    pub id: u32,
    pub name: String,
    pub origin: String,
    pub staged: Option<PathBuf>,
    pub dest: Option<PathBuf>,
    pub percent: i32,
    pub received: i64,
    pub total: i64,
    pub state: DownloadState,
    pub cancel: Option<DownloadItemCallback>,
}

pub struct PermissionGrant {
    pub origin: String,
    pub permission: String,
    pub bit: u32,
}

pub struct Tab {
    pub token: u64,
    pub browser: Option<Browser>,
    pub browser_id: Option<i32>,
    pub hwnd: isize,
    pub title: String,
    pub url: String,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub error: Option<String>,
    /// Focus the address bar once this tab's browser window exists.
    pub focus_address_on_ready: bool,
}

impl Tab {
    fn new(token: u64, url: &str) -> Self {
        Self {
            token,
            browser: None,
            browser_id: None,
            hwnd: 0,
            title: if url.eq_ignore_ascii_case("about:blank") {
                "New Tab".to_string()
            } else {
                "Loading…".to_string()
            },
            url: url.to_string(),
            loading: false,
            can_back: false,
            can_forward: false,
            error: None,
            focus_address_on_ready: false,
        }
    }
}

pub struct Session {
    pub label: String,
    pub machine: SessionMachine,
    pub paths: SessionPaths,
    pub context: Option<RequestContext>,
    pub shared: Arc<SessionShared>,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    pub permissions: Vec<PermissionGrant>,
    pub downloads: Vec<DownloadEntry>,
    pub cleanup_error: Option<String>,
}

/// Actions triggered by clicks inside the panel window. The vector index is
/// the item index reported by the UI.
#[derive(Debug, Clone)]
pub enum PanelAction {
    ToggleFiltering,
    ToggleList(bool), // easylist
    TogglePrivacy,    // easyprivacy
    TogglePeterLowe,
    UpdateLists,
    ApplyCustomRules,
    SaveDownload(usize, usize),
    CancelDownload(usize, usize),
    RevokePermission(usize),
    ResetPermissions,
}

pub struct AppState {
    pub runtime: Option<RuntimeRoot>,
    pub launch_dir: PathBuf,
    pub sessions_root: PathBuf,
    pub load_id: String,
    pub content_rect: Rect,
    pub sessions: Vec<Session>,
    pub active: Option<usize>,
    pub next_session_num: u32,
    pub next_token: u64,
    pub settings: AppSettings,
    pub settings_path: PathBuf,
    pub filter_store: FilterStore,
    pub filter: Arc<FilterRuntime>,
    pub status_text: String,
    pub open_panel: Option<PanelKind>,
    pub panel_map: Vec<PanelAction>,
    pub exit_requested: bool,
    pub update_in_progress: bool,
    /// The main window is in borderless fullscreen.
    pub fullscreen: bool,
    /// A page asked for HTML5 fullscreen (video / element fullscreen).
    pub page_fullscreen: bool,
    pub selftest: Option<crate::selftest::Runner>,
}

// ---------------------------------------------------------------------------
// Follow-up work performed without the state lock
// ---------------------------------------------------------------------------

/// A browser that must be created after the state lock is released.
pub struct PendingBrowser {
    pub token: u64,
    pub url: String,
    pub context: RequestContext,
    pub bounds: cef::Rect,
}

#[derive(Default)]
pub struct Post {
    pub refresh: bool,
    pub address: bool,
    pub title: bool,
    pub close_panel: bool,
    pub open_panel: Option<PanelKind>,
    pub focus_address: bool,
    pub focus_content: bool,
    pub quit: bool,
    pub close_browsers: Vec<Browser>,
    pub create_browsers: Vec<PendingBrowser>,
    pub loads: Vec<(Browser, String)>,
    pub commands: Vec<(Browser, BrowseCmd)>,
    pub focus_browser: Option<Browser>,
    /// Enter (`Some(true)`) or leave (`Some(false)`) window fullscreen.
    pub fullscreen: Option<bool>,
}

impl Post {
    pub fn touch(&mut self) {
        self.refresh = true;
        self.address = true;
        self.title = true;
    }
}

pub fn window_title() -> String {
    let name = with_state(|st| {
        let si = st.active?;
        let s = st.sessions.get(si)?;
        let t = s.tabs.get(s.active_tab)?;
        let title = t.title.trim();
        if title.is_empty() || t.url.eq_ignore_ascii_case("about:blank") {
            None
        } else {
            Some(title.to_string())
        }
    })
    .flatten();
    match name {
        Some(t) => format!("{t} — Vanish Browser"),
        None => "Vanish Browser".to_string(),
    }
}

pub fn active_address() -> Option<String> {
    with_state(|st| {
        let si = st.active?;
        let s = st.sessions.get(si)?;
        let t = s.tabs.get(s.active_tab)?;
        if t.url.eq_ignore_ascii_case("about:blank") {
            Some(String::new())
        } else {
            Some(t.url.clone())
        }
    })
    .flatten()
}

/// Execute UI follow-up work. Must be called without holding the state lock.
pub fn run_post(mut post: Post) {
    let chrome = chrome();
    // Create browsers first (CEF may call handlers synchronously; the state
    // lock is not held here).
    if let Some(chrome) = chrome {
        for pending in post.create_browsers.drain(..) {
            let events: Arc<dyn CefEvents> = Arc::new(AppHost);
            let mut client = create_client(pending.token, events);
            let parent = to_cef_hwnd(chrome.content_hwnd());
            let window_info = WindowInfo {
                runtime_style: RuntimeStyle::ALLOY,
                ..Default::default()
            }
            .set_as_child(parent, &pending.bounds);
            let settings = BrowserSettings::default();
            let cef_url = CefString::from(pending.url.as_str());
            let mut context = pending.context;
            let r = browser_host_create_browser(
                Some(&window_info),
                Some(&mut client),
                Some(&cef_url),
                Some(&settings),
                None,
                Some(&mut context),
            );
            if r == 0 {
                log::event("tab.create_failed", &[("stage", "cef")]);
                on_browser_create_failed(pending.token);
            }
        }
    }
    // Alloy-style CEF browsers are closed by destroying their host child
    // window. Calling close_browser() here would post WM_CLOSE to the root
    // (main) window instead, which is wrong when only one tab closes.
    for browser in post.close_browsers.drain(..) {
        if let Some(host) = browser.host() {
            let hwnd = from_cef_hwnd(host.window_handle());
            if hwnd != 0 {
                hwnd_destroy(hwnd);
            } else {
                log::event("tab.close_no_window", &[]);
            }
        }
    }
    for (browser, url) in post.loads.drain(..) {
        if let Some(frame) = browser.main_frame() {
            let cs = CefString::from(url.as_str());
            frame.load_url(Some(&cs));
        }
        if let Some(host) = browser.host() {
            host.set_focus(1);
        }
    }
    for (browser, cmd) in post.commands.drain(..) {
        match cmd {
            BrowseCmd::Back => browser.go_back(),
            BrowseCmd::Forward => browser.go_forward(),
            BrowseCmd::Reload => browser.reload(),
            BrowseCmd::Stop => browser.stop_load(),
        }
    }
    if let Some(browser) = post.focus_browser.take() {
        if let Some(host) = browser.host() {
            host.set_focus(1);
        }
    }
    let Some(chrome) = chrome else {
        if post.quit {
            cef::quit_message_loop();
        }
        return;
    };
    if post.address {
        match active_address() {
            Some(text) => chrome.set_address(&text),
            None => chrome.set_address(""),
        }
    }
    if post.title || post.refresh {
        chrome.set_title(&window_title());
    }
    if post.close_panel {
        chrome.close_panel();
    }
    if let Some(kind) = post.open_panel {
        chrome.open_panel(kind);
    }
    if let Some(on) = post.fullscreen {
        chrome.set_fullscreen(on);
    }
    if post.refresh {
        if !post.address {
            match active_address() {
                Some(text) => chrome.set_address(&text),
                None => chrome.set_address(""),
            }
        }
        chrome.refresh();
    }
    if post.focus_address {
        chrome.focus_address();
    }
    if post.focus_content {
        chrome.focus_content();
    }
    if post.quit {
        chrome.destroy();
        cef::quit_message_loop();
    }
}

/// Called (without the state lock) when CEF refuses to create a browser.
fn on_browser_create_failed(token: u64) {
    req_map_remove(token);
    with_state(|st| {
        if let Some((si, ti)) = st.find_tab(token) {
            st.sessions[si].tabs.remove(ti);
            let s = &mut st.sessions[si];
            if s.tabs.is_empty() {
                s.active_tab = 0;
            } else if ti < s.active_tab {
                s.active_tab -= 1;
            } else if s.active_tab >= s.tabs.len() {
                s.active_tab = s.tabs.len() - 1;
            }
            let phase = s.machine.phase();
            if phase == SessionPhase::Closing && s.tabs.is_empty() {
                st.begin_cleaning(si);
            }
            st.status_text = "Could not open a new tab.".to_string();
        }
    });
}

// ---------------------------------------------------------------------------
// Window visibility helpers
// ---------------------------------------------------------------------------

fn hwnd_show(hwnd: isize, w: i32, h: i32) {
    if hwnd == 0 {
        return;
    }
    // SAFETY: hwnd is a CEF browser child window owned by this UI thread.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
            hwnd as _,
            std::ptr::null_mut(),
            0,
            0,
            w.max(1),
            h.max(1),
            windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE
                | windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOZORDER
                | windows_sys::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW,
        );
    }
}

fn hwnd_hide(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    // SAFETY: hwnd is a CEF browser child window owned by this UI thread.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(
            hwnd as _,
            windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE,
        );
    }
}

fn hwnd_destroy(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    // SAFETY: hwnd is a CEF browser host window owned by this UI thread.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd as _);
    }
}

fn hwnd_resize(hwnd: isize, w: i32, h: i32) {
    if hwnd == 0 {
        return;
    }
    // SAFETY: hwnd is a CEF browser child window owned by this UI thread.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
            hwnd as _,
            std::ptr::null_mut(),
            0,
            0,
            w.max(1),
            h.max(1),
            windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE
                | windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOZORDER,
        );
    }
}

// ---------------------------------------------------------------------------
// AppState construction
// ---------------------------------------------------------------------------

pub fn create_state(runtime: RuntimeRoot, orphan_removed: usize, orphan_failed: usize) -> AppState {
    let launch_dir = runtime.path().to_path_buf();
    let sessions_root = runtime.sessions_dir().to_path_buf();
    let load_id = runtime.launch_id().to_string();
    let config_dir = vanish_core::paths::config_dir().unwrap_or_else(|| launch_dir.clone());
    let filter_dir = vanish_core::paths::filter_dir().unwrap_or_else(|| launch_dir.join("filters"));
    let settings_path = config_dir.join("settings.json");
    let settings = AppSettings::load(&settings_path);
    let filter_store = FilterStore::new(filter_dir);
    let (ads_rules, tracker_rules, missing) = filter_store.load_rules(&settings);
    let custom = settings.custom_rule_lines().join("\n");
    let ads_all = format!("{BUILT_IN_AD_RULES}\n{ads_rules}\n{custom}");
    let filter = Arc::new(FilterRuntime {
        engine: FilterEngine::empty(),
        enabled: AtomicBool::new(settings.filtering_enabled),
        lists_loaded: AtomicBool::new(false),
    });
    let stats = filter.engine.replace_lists(&ads_all, &tracker_rules);
    filter.lists_loaded.store(
        stats.ad_rule_lines + stats.tracker_rule_lines > 0,
        Ordering::Relaxed,
    );
    log::event(
        "filter.loaded",
        &[
            ("ad_lines", &stats.ad_rule_lines.to_string()),
            ("tracker_lines", &stats.tracker_rule_lines.to_string()),
            ("missing_sources", &missing.to_string()),
        ],
    );
    let mut status_text = String::new();
    if orphan_removed > 0 {
        status_text =
            format!("Removed {orphan_removed} leftover temporary folder(s) from an earlier run.");
    }
    if orphan_failed > 0 {
        status_text = "Some leftover temporary folders could not be removed. Vanish will retry at next launch.".to_string();
    }
    let update_in_progress = missing > 0 && settings.filtering_enabled;
    AppState {
        runtime: Some(runtime),
        launch_dir,
        sessions_root,
        load_id,
        content_rect: Rect::new(0, 0, 800, 600),
        sessions: Vec::new(),
        active: None,
        next_session_num: 1,
        next_token: 1,
        settings,
        settings_path,
        filter_store,
        filter,
        status_text,
        open_panel: None,
        panel_map: Vec::new(),
        exit_requested: false,
        update_in_progress,
        fullscreen: false,
        page_fullscreen: false,
        selftest: None,
    }
}

impl AppState {
    pub fn save_settings_pub(&mut self) {
        self.save_settings();
    }

    pub fn rebuild_engine_pub(&mut self) -> vanish_filter::LoadStats {
        self.rebuild_engine()
    }

    pub fn find_tab(&self, token: u64) -> Option<(usize, usize)> {
        for (si, s) in self.sessions.iter().enumerate() {
            if let Some(ti) = s.tabs.iter().position(|t| t.token == token) {
                return Some((si, ti));
            }
        }
        None
    }

    fn any_closing_or_cleaning(&self) -> bool {
        self.sessions.iter().any(|s| {
            matches!(
                s.machine.phase(),
                SessionPhase::Closing | SessionPhase::Cleaning
            )
        })
    }

    fn select_next_active(&mut self) {
        if let Some(a) = self.active {
            if let Some(s) = self.sessions.get(a) {
                if matches!(
                    s.machine.phase(),
                    SessionPhase::Active | SessionPhase::Creating
                ) {
                    return;
                }
            }
        }
        self.active = self.sessions.iter().position(|s| {
            matches!(
                s.machine.phase(),
                SessionPhase::Active | SessionPhase::Creating
            )
        });
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.settings.save(&self.settings_path) {
            log::event("settings.save_failed", &[("error", &e.to_string())]);
            self.status_text = "Could not save settings.".to_string();
        }
    }

    /// Reload rule sets from the cache (plus custom rules) into the shared
    /// engine. Returns the load stats.
    fn rebuild_engine(&mut self) -> vanish_filter::LoadStats {
        let (ads_rules, tracker_rules, _missing) = self.filter_store.load_rules(&self.settings);
        let custom = self.settings.custom_rule_lines().join("\n");
        let ads_all = format!("{BUILT_IN_AD_RULES}\n{ads_rules}\n{custom}");
        let stats = self.filter.engine.replace_lists(&ads_all, &tracker_rules);
        self.filter
            .enabled
            .store(self.settings.filtering_enabled, Ordering::Relaxed);
        self.filter.lists_loaded.store(
            stats.ad_rule_lines + stats.tracker_rule_lines > 0,
            Ordering::Relaxed,
        );
        stats
    }

    // -----------------------------------------------------------------------
    // Sessions
    // -----------------------------------------------------------------------

    pub fn new_session(&mut self, post: &mut Post, focus_address: bool) {
        if self.exit_requested {
            return;
        }
        self.leave_fullscreen(post);
        let label = format!("Session {:02}", self.next_session_num);
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        let paths = match runtime.create_session_dir() {
            Ok(p) => p,
            Err(e) => {
                log::event("session.create_failed", &[("stage", "dir")]);
                self.status_text = format!("Could not create a session folder: {e}");
                post.refresh = true;
                return;
            }
        };
        // Each session gets its own in-memory (off-the-record) profile, so no
        // Chromium profile files are written under the session folder.
        let context = match vanish_cef::create_request_context() {
            Ok(c) => c,
            Err(e) => {
                log::event("session.create_failed", &[("stage", "context")]);
                self.status_text = format!("Could not create a session engine: {e}");
                let launch = self.launch_dir.clone();
                let dir = paths.dir.clone();
                let _ = delete_session_dir(&launch, &dir, 8, std::time::Duration::from_millis(80));
                post.refresh = true;
                return;
            }
        };
        self.next_session_num += 1;
        let shared = Arc::new(SessionShared::new(paths.id.clone(), self.filter.clone()));
        self.sessions.push(Session {
            label,
            machine: SessionMachine::new(),
            paths,
            context: Some(context),
            shared,
            tabs: Vec::new(),
            active_tab: 0,
            permissions: Vec::new(),
            downloads: Vec::new(),
            cleanup_error: None,
        });
        let idx = self.sessions.len() - 1;
        self.active = Some(idx);
        self.status_text.clear();
        self.create_tab_in(idx, "about:blank", post, focus_address, false);
        post.touch();
    }

    fn create_tab_in(
        &mut self,
        si: usize,
        url: &str,
        post: &mut Post,
        focus_address: bool,
        focus_content: bool,
    ) {
        if chrome().is_none() {
            return;
        }
        if !is_allowed_navigation_url(url) {
            return;
        }
        let token = self.next_token;
        self.next_token += 1;
        let Some(session) = self.sessions.get_mut(si) else {
            return;
        };
        if session.machine.phase() == SessionPhase::Closing
            || session.machine.phase() == SessionPhase::Cleaning
        {
            return;
        }
        if session.context.is_none() {
            return;
        }
        // Hide the previously visible tab of this session.
        if let Some(prev) = session.tabs.get(session.active_tab) {
            hwnd_hide(prev.hwnd);
        }
        let mut tab = Tab::new(token, url);
        tab.focus_address_on_ready = focus_address;
        session.tabs.push(tab);
        let ti = session.tabs.len() - 1;
        session.active_tab = ti;
        req_map_insert(token, session.shared.clone());

        let r = self.content_rect;
        let bounds = cef::Rect {
            x: 0,
            y: 0,
            width: r.w.max(1),
            height: r.h.max(1),
        };
        let Some(context) = session.context.clone() else {
            req_map_remove(token);
            let _ = session.tabs.pop();
            return;
        };
        post.create_browsers.push(PendingBrowser {
            token,
            url: url.to_string(),
            context,
            bounds,
        });
        if focus_address {
            post.focus_address = true;
        }
        if focus_content {
            post.focus_content = true;
        }
    }

    pub fn new_tab(&mut self, post: &mut Post, focus_address: bool) {
        let Some(si) = self.active else {
            return;
        };
        self.leave_fullscreen(post);
        self.create_tab_in(si, "about:blank", post, focus_address, false);
        post.touch();
    }

    fn show_active_tab(&mut self, focus_content: bool, post: &mut Post) {
        let active_si = self.active;
        let active_ti = active_si.and_then(|si| self.sessions.get(si).map(|s| s.active_tab));
        let r = self.content_rect;
        for (si, s) in self.sessions.iter().enumerate() {
            for (ti, t) in s.tabs.iter().enumerate() {
                let show = Some(si) == active_si && Some(ti) == active_ti && t.error.is_none();
                if show && t.hwnd != 0 {
                    hwnd_show(t.hwnd, r.w, r.h);
                } else if t.hwnd != 0 {
                    hwnd_hide(t.hwnd);
                }
            }
        }
        if focus_content {
            post.focus_content = true;
        }
    }

    fn begin_session_close(&mut self, idx: usize, post: &mut Post) {
        let Some(s) = self.sessions.get_mut(idx) else {
            return;
        };
        let phase = s.machine.phase();
        if phase != SessionPhase::Active && phase != SessionPhase::Creating {
            return;
        }
        if let Err(e) = s.machine.transition(SessionPhase::Closing) {
            log::event(
                "session.transition_failed",
                &[("from", e.from.as_str()), ("to", "Closing")],
            );
            return;
        }
        for t in s.tabs.iter_mut() {
            if let Some(b) = t.browser.take() {
                post.close_browsers.push(b);
            }
        }
        log::event("session.closing", &[("session", &s.paths.id)]);
        if s.tabs.is_empty() {
            self.begin_cleaning(idx);
        }
    }

    fn begin_cleaning(&mut self, idx: usize) {
        let Some(s) = self.sessions.get_mut(idx) else {
            return;
        };
        if let Err(e) = s.machine.transition(SessionPhase::Cleaning) {
            log::event(
                "session.transition_failed",
                &[("from", e.from.as_str()), ("to", "Cleaning")],
            );
            return;
        }
        // Release the CEF request context before deleting files.
        s.context = None;
        s.downloads.clear();
        s.permissions.clear();
        let session_id = s.paths.id.clone();
        let session_dir = s.paths.dir.clone();
        let launch_dir = self.launch_dir.clone();
        log::event("session.cleaning", &[("session", &session_id)]);
        std::thread::spawn(move || {
            let result = delete_session_dir(
                &launch_dir,
                &session_dir,
                14,
                std::time::Duration::from_millis(125),
            );
            post_to_ui(move || on_cleanup_done(&session_id, result));
        });
    }

    pub fn destroy_active_session(&mut self, post: &mut Post) {
        let Some(si) = self.active else {
            return;
        };
        self.leave_fullscreen(post);
        let Some(s) = self.sessions.get(si) else {
            return;
        };
        if s.machine.phase() != SessionPhase::Active && s.machine.phase() != SessionPhase::Creating
        {
            return;
        }
        self.begin_session_close(si, post);
        if self.active == Some(si) {
            self.active = None;
        }
        self.status_text = "Destroying session and verifying cleanup…".to_string();
        // If nothing is being cleaned (should not happen), pick another session.
        if !self.any_closing_or_cleaning() {
            self.select_next_active();
        }
        post.touch();
    }

    pub fn destroy_all_sessions(&mut self, post: &mut Post) {
        for i in 0..self.sessions.len() {
            let phase = self.sessions[i].machine.phase();
            if phase == SessionPhase::Active || phase == SessionPhase::Creating {
                self.begin_session_close(i, post);
            }
        }
        self.active = None;
        self.status_text = "Destroying all sessions and verifying cleanup…".to_string();
        if !self.any_closing_or_cleaning() {
            self.select_next_active();
        }
        post.touch();
    }

    pub fn retry_cleanup(&mut self, post: &mut Post) {
        let mut any = false;
        for i in 0..self.sessions.len() {
            let s = &mut self.sessions[i];
            if s.machine.phase() == SessionPhase::CleanupFailed {
                s.cleanup_error = None;
                self.begin_cleaning(i);
                any = true;
            }
        }
        if any {
            self.status_text = "Retrying cleanup…".to_string();
        } else {
            self.status_text.clear();
        }
        post.touch();
    }

    pub fn request_exit(&mut self, post: &mut Post) {
        if self.exit_requested {
            return;
        }
        self.leave_fullscreen(post);
        self.exit_requested = true;
        log::event("app.exit_requested", &[]);
        for i in 0..self.sessions.len() {
            let phase = self.sessions[i].machine.phase();
            if phase == SessionPhase::Active || phase == SessionPhase::Creating {
                self.begin_session_close(i, post);
            }
        }
        self.active = None;
        if !self.any_closing_or_cleaning() {
            post.quit = true;
        }
    }

    fn close_tab(&mut self, si: usize, ti: usize, post: &mut Post) {
        let active_tab = self
            .sessions
            .get(si)
            .map(|s| s.active_tab == ti)
            .unwrap_or(false);
        if active_tab {
            self.leave_fullscreen(post);
        }
        let Some(s) = self.sessions.get_mut(si) else {
            return;
        };
        let Some(t) = s.tabs.get_mut(ti) else {
            return;
        };
        if let Some(b) = t.browser.take() {
            post.close_browsers.push(b);
        }
        if ti == s.active_tab {
            s.active_tab = s.active_tab.min(s.tabs.len().saturating_sub(1));
        }
        post.touch();
    }

    // -----------------------------------------------------------------------
    // Navigation
    // -----------------------------------------------------------------------

    pub fn navigate_active(&mut self, url: &str, post: &mut Post) {
        if !is_allowed_navigation_url(url) {
            self.status_text = "Blocked: unsupported address scheme.".to_string();
            post.refresh = true;
            return;
        }
        let Some(si) = self.active else {
            return;
        };
        let Some(s) = self.sessions.get_mut(si) else {
            return;
        };
        if !matches!(
            s.machine.phase(),
            SessionPhase::Active | SessionPhase::Creating
        ) {
            return;
        }
        let Some(t) = s.tabs.get_mut(s.active_tab) else {
            return;
        };
        t.error = None;
        if let Some(b) = &t.browser {
            post.loads.push((b.clone(), url.to_string()));
        }
        self.status_text.clear();
        post.touch();
    }

    fn active_browser(&self) -> Option<Browser> {
        let si = self.active?;
        let s = self.sessions.get(si)?;
        s.tabs.get(s.active_tab)?.browser.clone()
    }

    /// Ask the active page to leave HTML5 fullscreen. The page's fullscreen
    /// change callback then restores the window.
    fn exit_page_fullscreen(&mut self) {
        let Some(browser) = self.active_browser() else {
            return;
        };
        let Some(frame) = browser.main_frame() else {
            return;
        };
        let code = CefString::from(
            "if (document.fullscreenElement) { document.exitFullscreen().catch(function () {}); }",
        );
        let name = CefString::from("vanish-exit-fullscreen.js");
        frame.execute_java_script(Some(&code), Some(&name), 0);
    }

    /// Leave page fullscreen and window fullscreen (tab switch, session close,
    /// exit). The window itself is restored through `post.fullscreen`.
    fn leave_fullscreen(&mut self, post: &mut Post) {
        if self.page_fullscreen {
            self.page_fullscreen = false;
            self.exit_page_fullscreen();
        }
        if self.fullscreen {
            self.fullscreen = false;
            post.fullscreen = Some(false);
        }
    }

    pub fn on_address_submit(&mut self, input: String, post: &mut Post) {
        let engine = self.settings.search_engine.clone();
        match resolve_omnibox_input_with_engine(&input, &engine) {
            OmniboxResult::Url(url) | OmniboxResult::Search(url) => {
                self.navigate_active(&url, post);
            }
            OmniboxResult::Rejected(reason) => {
                self.status_text = reason.to_string();
                post.refresh = true;
            }
        }
    }

    fn browser_command(&mut self, cmd: BrowseCmd, post: &mut Post) {
        let Some(browser) = self.active_browser() else {
            return;
        };
        post.commands.push((browser, cmd));
        post.refresh = true;
    }

    fn toggle_allowlist(&mut self, post: &mut Post) {
        let Some(si) = self.active else {
            return;
        };
        let Some(s) = self.sessions.get(si) else {
            return;
        };
        let Some(t) = s.tabs.get(s.active_tab) else {
            return;
        };
        let Some(host) = host_of(&t.url) else {
            self.status_text = "Open a website to allowlist it for this session.".to_string();
            post.refresh = true;
            return;
        };
        let mut added = false;
        {
            let mut allow = s.shared.allowlist.lock().unwrap_or_else(|p| p.into_inner());
            if allow.contains(&host) {
                allow.remove(&host);
            } else {
                allow.insert(host.clone());
                added = true;
            }
        }
        log::event(
            "filter.allowlist_changed",
            &[
                ("session", &s.paths.id),
                ("allowed", if added { "1" } else { "0" }),
            ],
        );
        self.status_text = if added {
            format!("{host} is allowlisted for this session. Ads and trackers load on this site.")
        } else {
            format!("{host} is no longer allowlisted for this session.")
        };
        if let Some(b) = self.active_browser() {
            post.commands.push((b, BrowseCmd::Reload));
        }
        post.touch();
    }

    // -----------------------------------------------------------------------
    // Shortcuts
    // -----------------------------------------------------------------------

    pub fn handle_shortcut(&mut self, sc: Shortcut, post: &mut Post) -> bool {
        match sc {
            Shortcut::Back => self.browser_command(BrowseCmd::Back, post),
            Shortcut::Forward => self.browser_command(BrowseCmd::Forward, post),
            Shortcut::Reload => self.browser_command(BrowseCmd::Reload, post),
            Shortcut::Stop => {
                if self.page_fullscreen || self.fullscreen {
                    self.leave_fullscreen(post);
                } else {
                    self.browser_command(BrowseCmd::Stop, post);
                }
            }
            Shortcut::NewTab => self.new_tab(post, true),
            Shortcut::CloseTab => {
                if let Some(si) = self.active {
                    if let Some(s) = self.sessions.get(si) {
                        let ti = s.active_tab;
                        if !s.tabs.is_empty() {
                            self.close_tab(si, ti, post);
                        }
                    }
                }
            }
            Shortcut::FocusAddress => {
                post.focus_address = true;
            }
            Shortcut::NewSession => self.new_session(post, true),
            Shortcut::CloseSession => return false, // needs confirmation: handled by host
            Shortcut::DestroyAll => return false,   // needs confirmation: handled by host
            Shortcut::NextTab => self.cycle_tab(1, post),
            Shortcut::PrevTab => self.cycle_tab(-1, post),
            Shortcut::SwitchTab(n) => {
                if let Some(si) = self.active {
                    let Some(s) = self.sessions.get(si) else {
                        return true;
                    };
                    let count = s.tabs.len();
                    if count == 0 {
                        return true;
                    }
                    let idx = if n == 9 {
                        count - 1
                    } else if n >= 1 && (n as usize) <= count {
                        n as usize - 1
                    } else {
                        return true;
                    };
                    self.select_tab(si, idx, post, true);
                }
            }
            Shortcut::OpenDownloads => self.open_panel(PanelKind::Downloads, post),
            Shortcut::OpenSettings => self.open_panel(PanelKind::Settings, post),
            Shortcut::OpenAbout => self.open_panel(PanelKind::About, post),
            Shortcut::OpenPermissions => self.open_panel(PanelKind::Permissions, post),
            Shortcut::Fullscreen => {
                if self.page_fullscreen {
                    // The page is in fullscreen (video). Ask the page to leave it;
                    // the fullscreen change callback restores the window.
                    self.exit_page_fullscreen();
                } else {
                    self.fullscreen = !self.fullscreen;
                    post.fullscreen = Some(self.fullscreen);
                    log::event(
                        "window.fullscreen",
                        &[("fullscreen", if self.fullscreen { "1" } else { "0" })],
                    );
                }
            }
            Shortcut::DevTools => return false,
        }
        true
    }

    fn cycle_tab(&mut self, delta: i32, post: &mut Post) {
        let Some(si) = self.active else {
            return;
        };
        let Some(s) = self.sessions.get(si) else {
            return;
        };
        let count = s.tabs.len() as i32;
        if count == 0 {
            return;
        }
        let next = ((s.active_tab as i32 + delta).rem_euclid(count)) as usize;
        self.select_tab(si, next, post, false);
    }

    fn select_tab(&mut self, si: usize, ti: usize, post: &mut Post, focus_content: bool) {
        let switching = self
            .sessions
            .get(si)
            .map(|s| s.active_tab != ti)
            .unwrap_or(false);
        if switching {
            self.leave_fullscreen(post);
        }
        let Some(s) = self.sessions.get_mut(si) else {
            return;
        };
        if ti >= s.tabs.len() {
            return;
        }
        let old_hwnd = s.tabs[s.active_tab].hwnd;
        s.active_tab = ti;
        let new = &s.tabs[ti];
        let r = self.content_rect;
        if self.active == Some(si) {
            if old_hwnd != 0 && new.hwnd != old_hwnd {
                hwnd_hide(old_hwnd);
            }
            if new.error.is_none() && new.hwnd != 0 {
                hwnd_show(new.hwnd, r.w, r.h);
            }
            post.focus_content = focus_content;
        }
        post.touch();
    }

    fn open_panel(&mut self, kind: PanelKind, post: &mut Post) {
        self.open_panel = Some(kind);
        post.open_panel = Some(kind);
        post.refresh = true;
    }

    fn close_panel(&mut self, post: &mut Post) {
        self.open_panel = None;
        post.close_panel = true;
        post.refresh = true;
    }
}

#[derive(Debug, Clone, Copy)]
pub enum BrowseCmd {
    Back,
    Forward,
    Reload,
    Stop,
}

// ---------------------------------------------------------------------------
// Cleanup completion (UI thread)
// ---------------------------------------------------------------------------

fn cleanup_error_code(e: &CleanupError) -> String {
    match e {
        CleanupError::Validation(_) => "validation".to_string(),
        CleanupError::StillPresent { .. } => "still_present".to_string(),
    }
}

/// Operating-system error behind a cleanup failure (no paths or URLs).
fn cleanup_os_error(e: &CleanupError) -> &str {
    match e {
        CleanupError::Validation(_) => "",
        CleanupError::StillPresent { last_error, .. } => last_error.as_str(),
    }
}

fn on_cleanup_done(session_id: &str, result: Result<CleanupReport, CleanupError>) {
    let mut post = Post::default();
    let outcome = with_state(|st| {
        let Some(idx) = st.sessions.iter().position(|s| s.paths.id == session_id) else {
            return;
        };
        match result {
            Ok(report) => {
                let _ = st.sessions[idx].machine.transition(SessionPhase::Destroyed);
                log::event(
                    "session.destroyed",
                    &[
                        ("session", session_id),
                        (
                            "verified_absent",
                            if report.verified_absent { "1" } else { "0" },
                        ),
                        ("attempts", &report.attempts.to_string()),
                    ],
                );
                let was_active = st.active == Some(idx);
                st.sessions.remove(idx);
                match st.active {
                    Some(a) if a == idx => st.active = None,
                    Some(a) if a > idx => st.active = Some(a - 1),
                    other => st.active = other,
                }
                if was_active || st.active.is_none() {
                    st.select_next_active();
                }
                if st.status_text.starts_with("Destroying")
                    || st.status_text.starts_with("Retrying")
                {
                    st.status_text.clear();
                }
                st.select_next_active();
                if let Some(si) = st.active {
                    let _ = si;
                }
                post.touch();
                if st.exit_requested && !st.any_closing_or_cleaning() {
                    post.quit = true;
                }
                // Show the newly active tab (if any).
                // (handled below by show_after_cleanup)
            }
            Err(e) => {
                let _ = st.sessions[idx]
                    .machine
                    .transition(SessionPhase::CleanupFailed);
                let code = cleanup_error_code(&e);
                let os_error = cleanup_os_error(&e).to_string();
                st.sessions[idx].cleanup_error = Some(code.clone());
                log::event(
                    "session.cleanup_failed",
                    &[("session", session_id), ("error", &code), ("os", &os_error)],
                );
                st.status_text = "Cleanup incomplete. Use Retry cleanup.".to_string();
                post.refresh = true;
                if st.exit_requested && !st.any_closing_or_cleaning() {
                    post.quit = true;
                }
            }
        }
    });
    if outcome.is_none() {
        return;
    }
    // Visibility of the next active tab is refreshed outside the borrow above.
    if post.refresh {
        with_state(|st| {
            let focus = false;
            st.show_active_tab(focus, &mut post);
            st.select_next_active();
            post.address = true;
            post.title = true;
        });
    }
    if post.focus_content && chrome().is_none() {
        post.focus_content = false;
    }
    run_post(post);
}

// ---------------------------------------------------------------------------
// Request filtering (UI or IO thread)
// ---------------------------------------------------------------------------

pub fn check_request(tab: u64, url: &str, top_url: &str, rtype: &str, method: &str) -> bool {
    let Some(shared) = req_map_get(tab) else {
        return false;
    };
    if !shared.filter.enabled.load(Ordering::Relaxed) {
        return false;
    }
    let site_source = if top_url.is_empty() { url } else { top_url };
    if let Some(host) = host_of(site_source) {
        let allowed = shared
            .allowlist
            .lock()
            .map(|a| a.contains(&host))
            .unwrap_or(false);
        if allowed {
            return false;
        }
    }
    match shared.filter.engine.check(url, site_source, rtype, method) {
        MatchOutcome::Blocked(BlockCategory::Ad) => {
            shared.ads_blocked.fetch_add(1, Ordering::Relaxed);
            true
        }
        MatchOutcome::Blocked(BlockCategory::Tracker) => {
            shared.trackers_blocked.fetch_add(1, Ordering::Relaxed);
            true
        }
        MatchOutcome::Allowed => false,
    }
}

// ---------------------------------------------------------------------------
// CEF event handling (UI thread unless noted)
// ---------------------------------------------------------------------------

pub fn on_cef_ready() {
    let mut post = Post::default();
    let mut need_update = false;
    with_state(|st| {
        if st.selftest.is_some() {
            crate::selftest::begin(st, &mut post);
        } else {
            st.new_session(&mut post, false);
            post.focus_content = true;
            need_update = st.update_in_progress;
        }
    });
    run_post(post);
    if need_update {
        spawn_list_update(true);
    }
}

pub fn handle_tab_created(token: u64, browser: &Browser) {
    let mut post = Post::default();
    let mut focus_later = false;
    with_state(|st| {
        let Some((si, ti)) = st.find_tab(token) else {
            post.close_browsers.push(browser.clone());
            return;
        };
        let phase = st.sessions[si].machine.phase();
        if matches!(phase, SessionPhase::Closing | SessionPhase::Cleaning) {
            post.close_browsers.push(browser.clone());
            return;
        }
        let hwnd = browser
            .host()
            .map(|h| from_cef_hwnd(h.window_handle()))
            .unwrap_or(0);
        let r = st.content_rect;
        st.sessions[si].tabs[ti].browser = Some(browser.clone());
        st.sessions[si].tabs[ti].browser_id = Some(browser.identifier());
        st.sessions[si].tabs[ti].hwnd = hwnd;
        if phase == SessionPhase::Creating {
            let _ = st.sessions[si].machine.transition(SessionPhase::Active);
            log::event("session.created", &[("session", &st.sessions[si].paths.id)]);
        }
        let is_visible = st.active == Some(si) && st.sessions[si].active_tab == ti;
        if is_visible && st.sessions[si].tabs[ti].error.is_none() {
            hwnd_show(hwnd, r.w, r.h);
        } else {
            hwnd_hide(hwnd);
        }
        // A new tab asks for the address bar. CEF may take focus for the new
        // browser window just after this handler, so focus it again shortly
        // after creation.
        if is_visible
            && st.sessions[si].tabs[ti].focus_address_on_ready
            && st.sessions[si].tabs[ti].error.is_none()
        {
            st.sessions[si].tabs[ti].focus_address_on_ready = false;
            post.focus_address = true;
            focus_later = true;
        }
        post.touch();
    });
    run_post(post);
    if focus_later {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(120));
            if !ui_alive() {
                return;
            }
            post_to_ui(move || {
                let still_active = with_state(|st| {
                    let Some((si, ti)) = st.find_tab(token) else {
                        return false;
                    };
                    st.active == Some(si) && st.sessions[si].active_tab == ti
                })
                .unwrap_or(false);
                if still_active {
                    if let Some(chrome) = chrome() {
                        chrome.focus_address();
                    }
                }
            });
        });
    }
}

/// CEF reports that the page in `token` entered or left fullscreen mode.
/// Only the visible (active) tab can hold fullscreen.
pub fn handle_fullscreen(token: u64, fullscreen: bool) {
    let mut post = Post::default();
    with_state(|st| {
        if fullscreen {
            let active_token = st
                .active
                .and_then(|si| st.sessions.get(si))
                .and_then(|s| s.tabs.get(s.active_tab))
                .map(|t| t.token);
            if active_token != Some(token) {
                return;
            }
            st.page_fullscreen = true;
            st.fullscreen = true;
            post.fullscreen = Some(true);
        } else {
            st.page_fullscreen = false;
            if st.fullscreen {
                st.fullscreen = false;
                post.fullscreen = Some(false);
            }
        }
        log::event(
            "tab.fullscreen",
            &[("fullscreen", if fullscreen { "1" } else { "0" })],
        );
    });
    run_post(post);
}

pub fn handle_tab_url(token: u64, url: &str) {
    let mut post = Post::default();
    with_state(|st| {
        let Some((si, ti)) = st.find_tab(token) else {
            return;
        };
        let t = &mut st.sessions[si].tabs[ti];
        if t.url != url {
            t.url = url.to_string();
            t.error = None;
            if t.browser.as_ref().and_then(|b| b.host()).is_some() {
                let r = st.content_rect;
                hwnd_show(t.hwnd, r.w, r.h);
            }
        }
        let visible = st.active == Some(si) && st.sessions[si].active_tab == ti;
        if visible {
            post.address = true;
            post.title = true;
            post.refresh = true;
        }
    });
    run_post(post);
}

pub fn handle_tab_title(token: u64, title: &str) {
    let mut post = Post::default();
    with_state(|st| {
        let Some((si, ti)) = st.find_tab(token) else {
            return;
        };
        let cleaned = title.trim();
        let new_title = if cleaned.is_empty() {
            "Untitled"
        } else {
            cleaned
        };
        st.sessions[si].tabs[ti].title = new_title.chars().take(200).collect();
        if st.active == Some(si) && st.sessions[si].active_tab == ti {
            post.title = true;
            post.refresh = true;
        }
    });
    run_post(post);
}

pub fn handle_tab_loading(token: u64, is_loading: bool, can_back: bool, can_forward: bool) {
    let mut post = Post::default();
    let mut selftest = false;
    with_state(|st| {
        let Some((si, ti)) = st.find_tab(token) else {
            return;
        };
        if let Some(s) = st.selftest.as_ref() {
            selftest = s.active;
        }
        let r = st.content_rect;
        let visible = st.active == Some(si) && st.sessions[si].active_tab == ti;
        let t = &mut st.sessions[si].tabs[ti];
        t.loading = is_loading;
        t.can_back = can_back;
        t.can_forward = can_forward;
        if is_loading {
            t.error = None;
            if visible {
                hwnd_show(t.hwnd, r.w, r.h);
            }
        }
        if visible {
            post.refresh = true;
        }
    });
    run_post(post);
    if selftest {
        crate::selftest::tick();
    }
}

pub fn handle_tab_load_error(token: u64, code: i32, error_text: &str, _failed_url: &str) {
    let mut post = Post::default();
    with_state(|st| {
        let Some((si, ti)) = find_tab_for_error(st, token) else {
            return;
        };
        let r = st.content_rect;
        let _ = r;
        let t = &mut st.sessions[si].tabs[ti];
        let message = if is_cert_error(code) {
            "Vanish could not verify this site's security certificate. The connection was blocked."
                .to_string()
        } else {
            let text = if error_text.trim().is_empty() {
                "The page could not be loaded.".to_string()
            } else {
                format!("{} (error {})", error_text.trim(), code)
            };
            text
        };
        t.error = Some(message.clone());
        t.loading = false;
        t.title = if is_cert_error(code) {
            "Certificate error".to_string()
        } else {
            "Problem loading page".to_string()
        };
        let hwnd = t.hwnd;
        hwnd_hide(hwnd);
        let visible = st.active == Some(si) && st.sessions[si].active_tab == ti;
        if visible {
            st.status_text = if is_cert_error(code) {
                "Blocked: certificate error.".to_string()
            } else {
                format!("Could not load page: {}", short_error(error_text, code))
            };
            post.touch();
        }
        log::event(
            "tab.load_error",
            &[
                ("code", &code.to_string()),
                ("cert", if is_cert_error(code) { "1" } else { "0" }),
            ],
        );
    });
    run_post(post);
}

fn find_tab_for_error(st: &AppState, token: u64) -> Option<(usize, usize)> {
    st.find_tab(token)
}

fn short_error(text: &str, code: i32) -> String {
    let t = text.trim();
    if t.is_empty() {
        format!("error {code}")
    } else {
        t.chars().take(80).collect()
    }
}

fn is_cert_error(code: i32) -> bool {
    // CEF error codes between ERR_CERT_BEGIN (-200) and ERR_CERT_END (-219).
    (-219..=-200).contains(&code)
}

pub fn handle_tab_destroyed(token: u64) {
    req_map_remove(token);
    let mut post = Post::default();
    let mut selftest = false;
    with_state(|st| {
        if let Some(s) = st.selftest.as_ref() {
            selftest = s.active;
        }
        let Some((si, ti)) = st.find_tab(token) else {
            return;
        };
        let was_active_tab = st.sessions[si].active_tab == ti;
        st.sessions[si].tabs.remove(ti);
        {
            let s = &mut st.sessions[si];
            if s.tabs.is_empty() {
                s.active_tab = 0;
            } else if ti < s.active_tab {
                s.active_tab -= 1;
            } else if s.active_tab >= s.tabs.len() {
                s.active_tab = s.tabs.len() - 1;
            }
        }
        let phase = st.sessions[si].machine.phase();
        if phase == SessionPhase::Closing && st.sessions[si].tabs.is_empty() {
            st.begin_cleaning(si);
        }
        if was_active_tab && st.active == Some(si) {
            let focus = true;
            st.show_active_tab(focus, &mut post);
            post.touch();
        }
    });
    run_post(post);
    if selftest {
        crate::selftest::tick();
    }
}

pub fn handle_popup_request(token: u64, url: &str) -> bool {
    if !is_allowed_navigation_url(url) {
        let mut post = Post::default();
        with_state(|st| {
            st.status_text = "Blocked: popup used an unsupported address scheme.".to_string();
            post.refresh = true;
        });
        run_post(post);
        return false;
    }
    let mut post = Post::default();
    let opened = with_state(|st| {
        let Some((si, _)) = st.find_tab(token) else {
            return false;
        };
        let phase = st.sessions[si].machine.phase();
        if !matches!(phase, SessionPhase::Active | SessionPhase::Creating) {
            return false;
        }
        st.create_tab_in(si, url, &mut post, false, true);
        post.touch();
        true
    })
    .unwrap_or(false);
    run_post(post);
    opened
}

pub fn handle_before_browse(token: u64, url: &str, _is_redirect: bool) -> bool {
    if is_allowed_navigation_url(url) {
        return true;
    }
    let scheme = vanish_core::policy::scheme_of(url).unwrap_or_else(|| "other".to_string());
    log::event("nav.blocked", &[("scheme", &scheme)]);
    let mut post = Post::default();
    with_state(|st| {
        if let Some((si, ti)) = st.find_tab(token) {
            let t = &mut st.sessions[si].tabs[ti];
            t.error = Some(format!(
                "Vanish blocked a navigation to an unsupported address ({}:).",
                scheme
            ));
            let hwnd = t.hwnd;
            hwnd_hide(hwnd);
            let visible = st.active == Some(si) && st.sessions[si].active_tab == ti;
            if visible {
                st.status_text = "Blocked: unsupported address scheme.".to_string();
                post.touch();
            }
        }
    });
    run_post(post);
    false
}

pub fn handle_certificate_error(token: u64, code: i32) {
    log::event("tls.certificate_error", &[("code", &code.to_string())]);
    let mut post = Post::default();
    with_state(|st| {
        if let Some((si, ti)) = st.find_tab(token) {
            let t = &mut st.sessions[si].tabs[ti];
            t.error = Some(
                "Vanish could not verify this site's security certificate. The connection was blocked."
                    .to_string(),
            );
            t.title = "Certificate error".to_string();
            let hwnd = t.hwnd;
            hwnd_hide(hwnd);
            if st.active == Some(si) && st.sessions[si].active_tab == ti {
                st.status_text = "Blocked: certificate error.".to_string();
                post.touch();
            }
        }
    });
    run_post(post);
}

pub fn handle_render_terminated(token: u64, error_code: i32) {
    log::event(
        "tab.renderer_terminated",
        &[("code", &error_code.to_string())],
    );
    let mut post = Post::default();
    with_state(|st| {
        if let Some((si, ti)) = st.find_tab(token) {
            let t = &mut st.sessions[si].tabs[ti];
            t.error = Some("The page stopped responding. Reload to try again.".to_string());
            t.loading = false;
            let hwnd = t.hwnd;
            hwnd_hide(hwnd);
            if st.active == Some(si) && st.sessions[si].active_tab == ti {
                post.touch();
            }
        }
    });
    run_post(post);
}

// ---------------------------------------------------------------------------
// Permissions
// ---------------------------------------------------------------------------

pub fn handle_permission_prompt(token: u64, origin: &str, bits: u32) -> bool {
    if bits == 0 {
        return false;
    }
    let origin = if origin.is_empty() {
        "this site".to_string()
    } else {
        origin.to_string()
    };
    // Check for existing grants first, and gather prompt data.
    let info = with_state(|st| {
        let (si, _) = st.find_tab(token)?;
        let phase = st.sessions[si].machine.phase();
        if !matches!(phase, SessionPhase::Active | SessionPhase::Creating) {
            return None;
        }
        let granted: u32 = st.sessions[si]
            .permissions
            .iter()
            .filter(|g| g.origin == origin)
            .fold(0, |acc, g| acc | g.bit);
        let missing = bits & !granted;
        if missing == 0 {
            return Some(Err(true));
        }
        Some(Ok((si, missing)))
    })
    .flatten();
    let (si, missing) = match info {
        Some(Err(allow)) => return allow,
        Some(Ok(v)) => v,
        None => return false,
    };
    let names = vanish_cef::permission_names(missing);
    let label = with_state(|st| st.sessions.get(si).map(|s| s.label.clone()))
        .flatten()
        .unwrap_or_else(|| "this session".to_string());
    let text = format!(
        "{origin} wants to use: {}.\n\nAllow this in {label}?\n\nThis permission is granted for this session only and is removed when the session is destroyed.",
        names.join(", ")
    );
    let allow = platform::confirm("Permission request", &text);
    let mut post = Post::default();
    let result = with_state(|st| {
        let Some(s) = st.sessions.get_mut(si) else {
            return false;
        };
        if !matches!(
            s.machine.phase(),
            SessionPhase::Active | SessionPhase::Creating
        ) {
            return false;
        }
        if allow {
            for (bit, name) in vanish_cef::PERMISSION_BITS {
                if missing & bit != 0 {
                    s.permissions.push(PermissionGrant {
                        origin: origin.clone(),
                        permission: name.to_string(),
                        bit,
                    });
                }
            }
            st.status_text = format!("Permission allowed for {origin} in {}.", s.label);
        } else {
            st.status_text = format!("Permission denied for {origin}.");
        }
        log::event(
            "permission.decision",
            &[
                ("session", &s.paths.id),
                ("allowed", if allow { "1" } else { "0" }),
                ("permission_bits", &missing.to_string()),
            ],
        );
        post.refresh = true;
        allow
    })
    .unwrap_or(false);
    run_post(post);
    result
}

// ---------------------------------------------------------------------------
// Downloads
// ---------------------------------------------------------------------------

pub fn handle_download_before(
    token: u64,
    download_id: u32,
    suggested_name: &str,
    url: &str,
) -> Option<PathBuf> {
    let mut post = Post::default();
    let result = with_state(|st| {
        let (si, _) = st.find_tab(token)?;
        let phase = st.sessions[si].machine.phase();
        if !matches!(phase, SessionPhase::Active | SessionPhase::Creating) {
            return None;
        }
        let staging = st.sessions[si].paths.staging_dir.clone();
        if !staging.is_dir()
            || platform::is_reparse_point(&staging)
            || platform::has_reparse_component(&st.launch_dir, &staging)
        {
            st.status_text = "Download cancelled: staging folder failed validation.".to_string();
            post.refresh = true;
            return None;
        }
        let clean = sanitize_filename(suggested_name);
        let name = unique_file_name(&staging, &clean);
        let path = staging.join(&name);
        let origin = host_of(url).unwrap_or_else(|| "direct".to_string());
        let s = &mut st.sessions[si];
        s.downloads.retain(|d| d.id != download_id);
        s.downloads.push(DownloadEntry {
            id: download_id,
            name: name.clone(),
            origin,
            staged: Some(path.clone()),
            dest: None,
            percent: 0,
            received: 0,
            total: 0,
            state: DownloadState::InProgress,
            cancel: None,
        });
        st.status_text = format!("Download started: {name} (temporary).");
        {
            let t_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
                .to_string();
            log::event("diag.download.before", &[("t_ms", &t_ms)]);
        }
        log::event(
            "download.started",
            &[
                ("session", &st.sessions[si].paths.id),
                ("id", &download_id.to_string()),
            ],
        );
        post.refresh = true;
        Some(path)
    })
    .flatten();
    run_post(post);
    result
}

pub fn handle_download_update(
    token: u64,
    update: DownloadUpdate,
    cancel: Option<DownloadItemCallback>,
) {
    let mut post = Post::default();
    let mut selftest = false;
    with_state(|st| {
        if let Some(s) = st.selftest.as_ref() {
            selftest = s.active;
        }
        let Some((si, _)) = st.find_tab(token) else {
            return;
        };
        let staging = st.sessions[si].paths.staging_dir.clone();
        let s = &mut st.sessions[si];
        let Some(entry) = s.downloads.iter_mut().find(|d| d.id == update.id) else {
            return;
        };
        {
            let t_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
                .to_string();
            log::event(
                "diag.download.update",
                &[
                    ("t_ms", &t_ms),
                    ("id", &update.id.to_string()),
                    ("in_progress", if update.is_in_progress { "1" } else { "0" }),
                    ("complete", if update.is_complete { "1" } else { "0" }),
                    ("canceled", if update.is_canceled { "1" } else { "0" }),
                    ("received", &update.received_bytes.to_string()),
                    ("total", &update.total_bytes.to_string()),
                    ("percent", &update.percent.to_string()),
                ],
            );
        }
        if entry.state == DownloadState::Saved {
            return;
        }
        entry.percent = update.percent;
        entry.received = update.received_bytes;
        entry.total = update.total_bytes;
        if !update.full_path.is_empty() {
            let reported = PathBuf::from(&update.full_path);
            if vanish_core::paths::path_is_within(&staging, &reported)
                && !platform::has_reparse_component(&staging, &reported)
            {
                entry.staged = Some(reported);
            }
        }
        if update.is_complete {
            entry.state = DownloadState::Complete;
            entry.cancel = None;
            entry.percent = 100;
            st.status_text = format!(
                "Download complete: {}. Use Save as… in Downloads to keep it.",
                entry.name
            );
            log::event(
                "download.completed",
                &[
                    ("session", &s.paths.id),
                    ("bytes", &update.received_bytes.to_string()),
                ],
            );
        } else if update.is_canceled {
            entry.state = DownloadState::Canceled;
            entry.cancel = None;
            st.status_text = format!("Download cancelled: {}", entry.name);
        } else if update.is_in_progress {
            entry.state = DownloadState::InProgress;
            entry.cancel = cancel;
        } else {
            entry.state = DownloadState::Interrupted;
            entry.cancel = None;
        }
        post.refresh = true;
    });
    run_post(post);
    if selftest {
        crate::selftest::tick();
    }
}

// ---------------------------------------------------------------------------
// UI host actions
// ---------------------------------------------------------------------------

pub fn on_action(action: UiAction) {
    let mut post = Post::default();
    match action {
        UiAction::SelectSession(i) => {
            with_state(|st| {
                let ok = st
                    .sessions
                    .get(i)
                    .map(|s| {
                        matches!(
                            s.machine.phase(),
                            SessionPhase::Active | SessionPhase::Creating
                        )
                    })
                    .unwrap_or(false);
                if ok {
                    let focus = true;
                    st.active = Some(i);
                    st.status_text.clear();
                    st.show_active_tab(focus, &mut post);
                    post.touch();
                }
            });
        }
        UiAction::NewSession => {
            with_state(|st| {
                st.new_session(&mut post, true);
            });
        }
        UiAction::OpenSettings => {
            with_state(|st| {
                st.open_panel(PanelKind::Settings, &mut post);
            });
        }
        UiAction::OpenDownloads => {
            with_state(|st| {
                st.open_panel(PanelKind::Downloads, &mut post);
            });
        }
        UiAction::OpenPermissions => {
            with_state(|st| {
                st.open_panel(PanelKind::Permissions, &mut post);
            });
        }
        UiAction::OpenAbout => {
            with_state(|st| {
                st.open_panel(PanelKind::About, &mut post);
            });
        }
        UiAction::ClosePanel => {
            with_state(|st| {
                st.close_panel(&mut post);
            });
        }
        UiAction::SearchEngine => {
            // The native chrome shows the engine menu and then sends
            // SetSearchEngine.
        }
        UiAction::SetSearchEngine(i) => {
            with_state(|st| {
                if let Some(engine) = SEARCH_ENGINES.get(i) {
                    st.settings.search_engine = engine.id.to_string();
                    st.save_settings_pub();
                    st.status_text = format!("Search engine: {}.", engine.name);
                    log::event("settings.search_engine", &[("engine", engine.id)]);
                    post.refresh = true;
                }
            });
        }
        UiAction::DestroyAll => {
            if platform::confirm(
                "Destroy All Sessions",
                "Close every session and delete all temporary session data?\n\nDownloads that were not saved and all session permissions will be removed.",
            ) {
                with_state(|st| {
                    st.destroy_all_sessions(&mut post);
                });
            }
        }
        UiAction::CloseAndDestroy => {
            with_state(|st| {
                st.destroy_active_session(&mut post);
            });
        }
        UiAction::RetryCleanup => {
            with_state(|st| {
                st.retry_cleanup(&mut post);
            });
        }
        UiAction::ToggleAllowlist => {
            with_state(|st| {
                st.toggle_allowlist(&mut post);
            });
        }
        UiAction::SelectTab(i) => {
            with_state(|st| {
                if let Some(si) = st.active {
                    st.select_tab(si, i, &mut post, true);
                }
            });
        }
        UiAction::CloseTab(i) => {
            with_state(|st| {
                if let Some(si) = st.active {
                    st.close_tab(si, i, &mut post);
                }
            });
        }
        UiAction::NewTab => {
            with_state(|st| {
                st.new_tab(&mut post, true);
            });
        }
        UiAction::Back => {
            with_state(|st| {
                st.browser_command(BrowseCmd::Back, &mut post);
            });
        }
        UiAction::Forward => {
            with_state(|st| {
                st.browser_command(BrowseCmd::Forward, &mut post);
            });
        }
        UiAction::Reload => {
            with_state(|st| {
                st.browser_command(BrowseCmd::Reload, &mut post);
            });
        }
        UiAction::Stop => {
            with_state(|st| {
                st.browser_command(BrowseCmd::Stop, &mut post);
            });
        }
    }
    run_post(post);
}

pub fn on_shortcut(shortcut: Shortcut) -> bool {
    match shortcut {
        Shortcut::CloseSession => {
            let label = with_state(|st| {
                st.active
                    .and_then(|si| st.sessions.get(si))
                    .map(|s| s.label.clone())
            })
            .flatten();
            if let Some(label) = label {
                if platform::confirm(
                    "Close & Destroy Session",
                    &format!(
                        "Close {label} and delete its temporary browsing data?\n\nOther sessions stay open."
                    ),
                ) {
                    let mut post = Post::default();
                    with_state(|st| st.destroy_active_session(&mut post));
                    run_post(post);
                }
                return true;
            }
            return false;
        }
        Shortcut::DestroyAll => {
            on_action(UiAction::DestroyAll);
            return true;
        }
        Shortcut::FocusAddress => {
            let mut post = Post::default();
            post.focus_address = true;
            run_post(post);
            return true;
        }
        _ => {}
    }
    let mut post = Post::default();
    let handled = with_state(|st| st.handle_shortcut(shortcut, &mut post)).unwrap_or(false);
    run_post(post);
    handled
}

pub fn on_window_close() {
    let mut post = Post::default();
    with_state(|st| st.request_exit(&mut post));
    run_post(post);
}

pub fn on_content_rect(rect: Rect) {
    let mut hwnd = 0isize;
    with_state(|st| {
        st.content_rect = rect;
        if let Some(si) = st.active {
            if let Some(t) = st.sessions.get(si).and_then(|s| s.tabs.get(s.active_tab)) {
                if t.error.is_none() {
                    hwnd = t.hwnd;
                }
            }
        }
    });
    if hwnd != 0 {
        hwnd_resize(hwnd, rect.w, rect.h);
    }
}

pub fn snapshot() -> UiModel {
    with_state(|st| {
        let mut m = UiModel::default();
        let active_idx = st.active.filter(|i| *i < st.sessions.len());
        for (i, s) in st.sessions.iter().enumerate() {
            let phase = s.machine.phase();
            m.sessions.push(SessionItem {
                label: s.label.clone(),
                state: phase.as_str().to_string(),
                active: active_idx == Some(i),
                failed: phase == SessionPhase::CleanupFailed,
            });
            m.downloads_total += s.downloads.len();
            m.downloads_active += s
                .downloads
                .iter()
                .filter(|d| d.state == DownloadState::InProgress)
                .count();
            m.granted_permissions += s.permissions.len();
        }
        m.protection_on = st.filter.enabled.load(Ordering::Relaxed);
        m.lists_loaded = st.filter.lists_loaded.load(Ordering::Relaxed);
        m.cleanup_in_progress = st.sessions.iter().any(|s| {
            matches!(
                s.machine.phase(),
                SessionPhase::Closing | SessionPhase::Cleaning
            )
        });
        m.retry_available = st
            .sessions
            .iter()
            .any(|s| s.machine.phase() == SessionPhase::CleanupFailed);
        if let Some(si) = active_idx {
            let s = &st.sessions[si];
            m.has_active_session = true;
            m.active_session_label = s.label.clone();
            m.active_session_state = s.machine.phase().as_str().to_string();
            m.ads_blocked = s.shared.ads_blocked.load(Ordering::Relaxed);
            m.trackers_blocked = s.shared.trackers_blocked.load(Ordering::Relaxed);
            for (ti, t) in s.tabs.iter().enumerate() {
                m.tabs.push(TabItem {
                    title: t.title.clone(),
                    active: ti == s.active_tab,
                    loading: t.loading,
                });
            }
            if let Some(t) = s.tabs.get(s.active_tab) {
                m.is_loading = t.loading;
                m.can_back = t.can_back;
                m.can_forward = t.can_forward;
                m.error_text = t.error.clone().unwrap_or_default();
                if let Some(host) = host_of(&t.url) {
                    m.allowlist_available = true;
                    m.site_allowlisted = s
                        .shared
                        .allowlist
                        .lock()
                        .map(|a| a.contains(&host))
                        .unwrap_or(false);
                }
            }
        }
        m.empty_state = st.sessions.is_empty() || (!m.has_active_session && !m.cleanup_in_progress);
        m.status_text = st.status_text.clone();
        m.open_panel = st.open_panel;
        m.search_engine = search_engine_by_id(&st.settings.search_engine)
            .name
            .to_string();
        m
    })
    .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Filter list update (worker thread, completes on UI thread)
// ---------------------------------------------------------------------------

pub fn spawn_list_update(auto: bool) {
    let Some((store, settings)) = with_state(|st| {
        if st.update_in_progress && !auto {
            return None;
        }
        st.update_in_progress = true;
        Some((st.filter_store.clone(), st.settings.clone()))
    })
    .flatten() else {
        return;
    };
    if auto {
        log::event("filter.update_started", &[("auto", "1")]);
    } else {
        log::event("filter.update_started", &[("auto", "0")]);
    }
    std::thread::spawn(move || {
        let report = update_lists(&store, &settings, &fetch_list);
        let updated = report.updated.len();
        let failed = report.failed.len();
        log::event(
            "filter.update_finished",
            &[
                ("updated", &updated.to_string()),
                ("failed", &failed.to_string()),
            ],
        );
        if !ui_alive() {
            return;
        }
        post_to_ui(move || on_list_update_done(updated, failed));
    });
}

fn on_list_update_done(updated: usize, failed: usize) {
    let mut post = Post::default();
    with_state(|st| {
        st.update_in_progress = false;
        let stats = st.rebuild_engine();
        if st.exit_requested {
            return;
        }
        if updated > 0 && failed == 0 {
            st.status_text = format!(
                "Filter lists updated ({} ad rules, {} tracker rules).",
                stats.ad_rule_lines, stats.tracker_rule_lines
            );
        } else if updated > 0 {
            st.status_text = format!("Filter lists updated; {failed} source(s) were unavailable.");
        } else if failed > 0 {
            if st.filter.lists_loaded.load(Ordering::Relaxed) {
                st.status_text =
                    "Filter lists could not be updated. Cached lists are still in use.".to_string();
            } else {
                st.status_text =
                    "Filter lists could not be downloaded. Vanish will retry at next launch."
                        .to_string();
            }
        }
        post.touch();
    });
    run_post(post);
}

pub fn start_list_update_manual() {
    let already = with_state(|st| {
        if st.update_in_progress {
            st.status_text = "Filter list update is already running…".to_string();
            true
        } else {
            st.update_in_progress = true;
            st.status_text = "Updating filter lists…".to_string();
            false
        }
    })
    .unwrap_or(true);
    let mut post = Post::default();
    if already {
        post.refresh = true;
        run_post(post);
        return;
    }
    run_post(post);
    spawn_list_update(false);
}

// Re-export helpers used by panels and the harness.
pub use task::post_to_ui as post_ui_task;

pub fn set_status(text: &str) {
    with_state(|st| {
        st.status_text = text.to_string();
    });
}

pub fn lock_state() -> MutexGuard<'static, Option<AppState>> {
    APP.lock().unwrap_or_else(|p| p.into_inner())
}
