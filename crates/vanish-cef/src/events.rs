//! Event sink trait implemented by the application and helper mappings.

use std::path::PathBuf;

use cef::{Browser, DownloadItemCallback, ResourceType};
use vanish_ui::Shortcut;

/// Snapshot of CEF download state passed to the application.
#[derive(Debug, Clone, Default)]
pub struct DownloadUpdate {
    pub id: u32,
    pub url: String,
    pub full_path: String,
    pub suggested_name: String,
    pub percent: i32,
    pub received_bytes: i64,
    pub total_bytes: i64,
    pub is_in_progress: bool,
    pub is_complete: bool,
    pub is_canceled: bool,
}

/// Callbacks from CEF into the application.
///
/// Every callback carries `tab`, the application's unique tab token that was
/// passed to `create_client`. Handlers may be invoked on the UI thread or
/// (for resource checks) on the IO thread; implementations must not assume
/// the UI thread for `on_request_check`.
pub trait CefEvents: Send + Sync {
    /// The browser object was created for a tab.
    fn on_tab_created(&self, tab: u64, browser: &Browser);
    fn on_tab_title(&self, tab: u64, title: &str);
    fn on_tab_url(&self, tab: u64, url: &str);
    /// The page in `tab` entered or left fullscreen mode (HTML5 fullscreen).
    fn on_fullscreen(&self, tab: u64, fullscreen: bool);
    fn on_tab_loading(&self, tab: u64, is_loading: bool, can_back: bool, can_forward: bool);
    fn on_tab_load_error(&self, tab: u64, error_code: i32, error_text: &str, failed_url: &str);
    fn on_tab_destroyed(&self, tab: u64);
    /// A popup / new-tab request. Return true when the app opened a tab.
    fn on_popup_request(&self, tab: u64, url: &str) -> bool;
    /// Top-level navigation policy. Return true to allow, false to cancel.
    fn on_before_browse(&self, tab: u64, url: &str, is_redirect: bool) -> bool;
    /// Network request check (UI or IO thread). Return true to block.
    fn on_request_check(
        &self,
        tab: u64,
        url: &str,
        top_url: &str,
        request_type: &str,
        method: &str,
    ) -> bool;
    /// Decide where a download is staged. `None` cancels the download.
    fn on_download_before(
        &self,
        tab: u64,
        download_id: u32,
        suggested_name: &str,
        url: &str,
    ) -> Option<PathBuf>;
    fn on_download_update(
        &self,
        tab: u64,
        update: DownloadUpdate,
        cancel: Option<DownloadItemCallback>,
    );
    /// Permission prompt (UI thread). Return true to allow for this session.
    fn on_permission_prompt(&self, tab: u64, origin: &str, requested_bits: u32) -> bool;
    fn on_shortcut(&self, tab: u64, shortcut: Shortcut) -> bool;
    fn on_console_message(&self, tab: u64, message: &str);
    fn on_certificate_error(&self, tab: u64, error_code: i32);
    fn on_render_terminated(&self, tab: u64, error_code: i32);
}

/// Map CEF resource type to the type string understood by `adblock`.
pub fn resource_type_name(rt: ResourceType) -> &'static str {
    if rt == ResourceType::MAIN_FRAME {
        "document"
    } else if rt == ResourceType::SUB_FRAME {
        "sub_frame"
    } else if rt == ResourceType::STYLESHEET {
        "stylesheet"
    } else if rt == ResourceType::SCRIPT {
        "script"
    } else if rt == ResourceType::IMAGE {
        "image"
    } else if rt == ResourceType::FONT_RESOURCE {
        "font"
    } else if rt == ResourceType::SUB_RESOURCE {
        "other"
    } else if rt == ResourceType::OBJECT {
        "object"
    } else if rt == ResourceType::MEDIA {
        "media"
    } else if rt == ResourceType::WORKER || rt == ResourceType::SHARED_WORKER {
        "script"
    } else if rt == ResourceType::XHR {
        "xhr"
    } else if rt == ResourceType::PING {
        "ping"
    } else {
        "other"
    }
}

/// CEF permission bit values (`cef_permission_request_types_t`).
pub const PERMISSION_BITS: [(u32, &str); 27] = [
    (1 << 0, "Augmented reality"),
    (1 << 1, "Camera pan/tilt/zoom"),
    (1 << 2, "Camera"),
    (1 << 3, "Captured surface control"),
    (1 << 4, "Clipboard"),
    (1 << 5, "Top-level storage access"),
    (1 << 6, "Disk quota"),
    (1 << 7, "Local fonts"),
    (1 << 8, "Location"),
    (1 << 9, "Hand tracking"),
    (1 << 10, "Identity provider"),
    (1 << 11, "Idle detection"),
    (1 << 12, "Microphone"),
    (1 << 13, "MIDI sysex"),
    (1 << 14, "Multiple downloads"),
    (1 << 15, "Notifications"),
    (1 << 16, "Keyboard lock"),
    (1 << 17, "Pointer lock"),
    (1 << 18, "Protected media identifier"),
    (1 << 19, "Protocol handler registration"),
    (1 << 20, "Storage access"),
    (1 << 21, "VR session"),
    (1 << 22, "Web app installation"),
    (1 << 23, "Window management"),
    (1 << 24, "File system access"),
    (1 << 25, "Local network access"),
    (1 << 26, "Local network"),
];

/// Human-readable names for a permission bit mask.
pub fn permission_names(bits: u32) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = PERMISSION_BITS
        .iter()
        .filter(|(bit, _)| bits & bit != 0)
        .map(|(_, name)| *name)
        .collect();
    let known: u32 = PERMISSION_BITS.iter().fold(0, |acc, (bit, _)| acc | bit);
    if bits & !known != 0 {
        out.push("Other permission");
    }
    if out.is_empty() {
        out.push("Unknown permission");
    }
    out
}

/// Comma-separated permission names.
pub fn permission_summary(bits: u32) -> String {
    permission_names(bits).join(", ")
}

/// Convert `cef_media_access_permission_types_t` bits to permission bits.
pub fn media_bits_to_permission_bits(media: u32) -> u32 {
    let mut out = 0u32;
    if media & (1 << 0) != 0 {
        out |= 1 << 12; // device audio capture -> Microphone
    }
    if media & (1 << 1) != 0 {
        out |= 1 << 2; // device video capture -> Camera
    }
    if media & (1 << 2) != 0 {
        out |= 1 << 12;
    }
    if media & (1 << 3) != 0 {
        out |= 1 << 2;
    }
    if out == 0 {
        out = 1 << 2 | 1 << 12;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_types_map_to_filter_types() {
        assert_eq!(resource_type_name(ResourceType::MAIN_FRAME), "document");
        assert_eq!(resource_type_name(ResourceType::SUB_FRAME), "sub_frame");
        assert_eq!(resource_type_name(ResourceType::SCRIPT), "script");
        assert_eq!(resource_type_name(ResourceType::IMAGE), "image");
        assert_eq!(resource_type_name(ResourceType::STYLESHEET), "stylesheet");
        assert_eq!(resource_type_name(ResourceType::XHR), "xhr");
        assert_eq!(resource_type_name(ResourceType::MEDIA), "media");
        assert_eq!(resource_type_name(ResourceType::FONT_RESOURCE), "font");
        assert_eq!(resource_type_name(ResourceType::PING), "ping");
        assert_eq!(resource_type_name(ResourceType::FAVICON), "other");
    }

    #[test]
    fn permission_masks_map_to_names() {
        assert_eq!(permission_names(1 << 2), vec!["Camera"]);
        assert_eq!(permission_names(1 << 12), vec!["Microphone"]);
        assert_eq!(permission_names(1 << 8), vec!["Location"]);
        assert_eq!(permission_names(1 << 15), vec!["Notifications"]);
        assert_eq!(permission_names(1 << 4), vec!["Clipboard"]);
        let both = permission_summary((1 << 2) | (1 << 12));
        assert!(both.contains("Camera") && both.contains("Microphone"));
        assert!(permission_names(1 << 31).contains(&"Other permission"));
        assert_eq!(permission_names(0), vec!["Unknown permission"]);
    }

    #[test]
    fn media_bits_map_to_camera_and_microphone() {
        assert_eq!(media_bits_to_permission_bits(1 << 0), 1 << 12);
        assert_eq!(media_bits_to_permission_bits(1 << 1), 1 << 2);
        assert_eq!(media_bits_to_permission_bits(3), (1 << 2) | (1 << 12));
    }
}
