//! Native Win32 user interface for Vanish Browser.
//!
//! The UI owns the dark browser chrome (session bar, tab strip, navigation
//! bar, status bar) and a content child window. CEF browsers are parented to
//! the content window. All painting is done with GDI; no web runtime is used
//! for the chrome.

pub mod layout;

#[cfg(windows)]
mod win32;

use layout::Layout;

#[cfg(windows)]
pub use win32::{Chrome, UiError};

/// Pixel rectangle in client coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.right() && py < self.bottom()
    }
}

/// Data the UI needs to paint one frame.
#[derive(Debug, Clone, Default)]
pub struct UiModel {
    pub sessions: Vec<SessionItem>,
    pub tabs: Vec<TabItem>,
    pub active_session_label: String,
    pub active_session_state: String,
    pub has_active_session: bool,
    pub is_loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub protection_on: bool,
    pub lists_loaded: bool,
    pub ads_blocked: u64,
    pub trackers_blocked: u64,
    pub allowlist_available: bool,
    pub site_allowlisted: bool,
    pub status_text: String,
    pub cleanup_in_progress: bool,
    pub retry_available: bool,
    pub downloads_total: usize,
    pub downloads_active: usize,
    pub granted_permissions: usize,
    pub empty_state: bool,
    /// Message for a failed page load (empty when the page loaded).
    pub error_text: String,
    pub open_panel: Option<PanelKind>,
    /// Display name of the selected search engine (for example "Google").
    pub search_engine: String,
}

#[derive(Debug, Clone, Default)]
pub struct SessionItem {
    pub label: String,
    pub state: String,
    pub active: bool,
    pub failed: bool,
}

#[derive(Debug, Clone, Default)]
pub struct TabItem {
    pub title: String,
    pub active: bool,
    pub loading: bool,
}

/// Clickable chrome controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiAction {
    SelectSession(usize),
    NewSession,
    OpenSettings,
    OpenDownloads,
    OpenPermissions,
    OpenAbout,
    DestroyAll,
    SelectTab(usize),
    CloseTab(usize),
    NewTab,
    Back,
    Forward,
    Reload,
    Stop,
    CloseAndDestroy,
    RetryCleanup,
    ToggleAllowlist,
    ClosePanel,
    /// Open the search engine picker in the navigation bar.
    SearchEngine,
    /// Select the search engine at this index in `vanish_core::SEARCH_ENGINES`.
    SetSearchEngine(usize),
}

/// Keyboard shortcuts (mapped in `UiHost::on_shortcut`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Back,
    Forward,
    Reload,
    Stop,
    NewTab,
    CloseTab,
    FocusAddress,
    NewSession,
    CloseSession,
    DestroyAll,
    NextTab,
    PrevTab,
    SwitchTab(u8),
    OpenDownloads,
    OpenSettings,
    OpenAbout,
    OpenPermissions,
    Fullscreen,
    DevTools,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelKind {
    Settings,
    Downloads,
    About,
    Permissions,
}

impl PanelKind {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(PanelKind::Settings),
            2 => Some(PanelKind::Downloads),
            3 => Some(PanelKind::About),
            4 => Some(PanelKind::Permissions),
            _ => None,
        }
    }
    pub fn to_u8(self) -> u8 {
        match self {
            PanelKind::Settings => 1,
            PanelKind::Downloads => 2,
            PanelKind::About => 3,
            PanelKind::Permissions => 4,
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            PanelKind::Settings => "Settings",
            PanelKind::Downloads => "Downloads",
            PanelKind::About => "About Vanish Browser",
            PanelKind::Permissions => "Session permissions",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PanelItem {
    pub label: String,
    pub detail: String,
    /// Clickable; the item reports `on_panel_item(index, ...)`.
    pub clickable: bool,
    pub toggle: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct EditField {
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct PanelView {
    pub lines: Vec<String>,
    pub items: Vec<PanelItem>,
    pub edit: Option<EditField>,
    pub footer: String,
}

/// Event sink implemented by the application.
pub trait UiHost: Send + Sync {
    fn snapshot(&self) -> UiModel;
    fn on_action(&self, action: UiAction);
    fn on_address_submit(&self, input: String);
    /// A panel item was clicked. `edit_text` is the current text of the
    /// panel's edit box when the panel has one.
    fn on_panel_item(&self, index: usize, edit_text: Option<String>);
    fn on_shortcut(&self, shortcut: Shortcut) -> bool;
    /// User asked to close the main window (X, Alt+F4).
    fn on_window_close(&self);
    /// Content area changed size or position (client coordinates).
    fn on_content_rect(&self, rect: Rect);
    fn panel_view(&self, kind: PanelKind) -> PanelView;
}

/// Map a virtual-key code plus modifier state to a Vanish shortcut.
///
/// Shared by the Win32 chrome and the CEF keyboard handler so shortcuts work
/// whether the address bar, the chrome or the web page has focus.
pub fn shortcut_for_key(vk: i32, ctrl: bool, alt: bool, shift: bool) -> Option<Shortcut> {
    if alt && !ctrl && !shift {
        return match vk {
            0x25 => Some(Shortcut::Back),
            0x27 => Some(Shortcut::Forward),
            _ => None,
        };
    }
    if !ctrl && !alt && !shift {
        return match vk {
            0x74 => Some(Shortcut::Reload),     // F5
            0x7A => Some(Shortcut::Fullscreen), // F11
            0x70 => Some(Shortcut::OpenAbout),  // F1
            0x1B => Some(Shortcut::Stop),       // Escape
            _ => None,
        };
    }
    if ctrl && !alt {
        if vk == 0x09 {
            // Tab
            return Some(if shift {
                Shortcut::PrevTab
            } else {
                Shortcut::NextTab
            });
        }
        if shift {
            return match vk {
                0x44 => Some(Shortcut::DestroyAll),      // D
                0x50 => Some(Shortcut::OpenPermissions), // P
                0x57 => Some(Shortcut::CloseSession),    // W
                _ => None,
            };
        }
        return match vk {
            0x54 => Some(Shortcut::NewTab),        // T
            0x57 => Some(Shortcut::CloseTab),      // W
            0x4C => Some(Shortcut::FocusAddress),  // L
            0x4E => Some(Shortcut::NewSession),    // N
            0x52 => Some(Shortcut::Reload),        // R
            0x4A => Some(Shortcut::OpenDownloads), // J
            0xBC => Some(Shortcut::OpenSettings),  // ,
            0x31..=0x39 => Some(Shortcut::SwitchTab((vk - 0x30) as u8)),
            _ => None,
        };
    }
    None
}

#[cfg(test)]
mod shortcut_tests {
    use super::*;

    #[test]
    fn browser_shortcuts_are_mapped() {
        assert_eq!(
            shortcut_for_key(0x54, true, false, false),
            Some(Shortcut::NewTab)
        );
        assert_eq!(
            shortcut_for_key(0x57, true, false, false),
            Some(Shortcut::CloseTab)
        );
        assert_eq!(
            shortcut_for_key(0x57, true, false, true),
            Some(Shortcut::CloseSession)
        );
        assert_eq!(
            shortcut_for_key(0x4C, true, false, false),
            Some(Shortcut::FocusAddress)
        );
        assert_eq!(
            shortcut_for_key(0x4E, true, false, false),
            Some(Shortcut::NewSession)
        );
        assert_eq!(
            shortcut_for_key(0x52, true, false, false),
            Some(Shortcut::Reload)
        );
        assert_eq!(
            shortcut_for_key(0x74, false, false, false),
            Some(Shortcut::Reload)
        );
        assert_eq!(
            shortcut_for_key(0x1B, false, false, false),
            Some(Shortcut::Stop)
        );
        assert_eq!(
            shortcut_for_key(0x25, false, true, false),
            Some(Shortcut::Back)
        );
        assert_eq!(
            shortcut_for_key(0x27, false, true, false),
            Some(Shortcut::Forward)
        );
        assert_eq!(
            shortcut_for_key(0x09, true, false, false),
            Some(Shortcut::NextTab)
        );
        assert_eq!(
            shortcut_for_key(0x09, true, false, true),
            Some(Shortcut::PrevTab)
        );
        assert_eq!(
            shortcut_for_key(0x44, true, false, true),
            Some(Shortcut::DestroyAll)
        );
        assert_eq!(
            shortcut_for_key(0x33, true, false, false),
            Some(Shortcut::SwitchTab(3))
        );
        assert_eq!(
            shortcut_for_key(0x4A, true, false, false),
            Some(Shortcut::OpenDownloads)
        );
        assert_eq!(
            shortcut_for_key(0xBC, true, false, false),
            Some(Shortcut::OpenSettings)
        );
        assert_eq!(
            shortcut_for_key(0x70, false, false, false),
            Some(Shortcut::OpenAbout)
        );
        assert_eq!(
            shortcut_for_key(0x7A, false, false, false),
            Some(Shortcut::Fullscreen)
        );
        assert_eq!(
            shortcut_for_key(0x50, true, false, true),
            Some(Shortcut::OpenPermissions)
        );
    }

    #[test]
    fn plain_typing_is_not_a_shortcut() {
        for vk in [0x41, 0x4C, 0x54, 0x57, 0x20, 0x0D] {
            assert_eq!(shortcut_for_key(vk, false, false, false), None);
        }
        // Ctrl+Shift+letter other than the defined ones is not captured.
        assert_eq!(shortcut_for_key(0x41, true, false, true), None);
    }
}

/// Compute the chrome layout for a client size and DPI scale.
pub fn compute_layout(width: i32, height: i32, scale: f32, model: &UiModel) -> Layout {
    layout::compute(width, height, scale, model)
}
