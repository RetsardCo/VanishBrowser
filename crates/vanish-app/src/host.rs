//! Trait implementations that connect the UI and CEF to the application state.

use cef::{Browser, DownloadItemCallback};
use vanish_cef::{CefEvents, DownloadUpdate};
use vanish_ui::{PanelKind, PanelView, Rect, Shortcut, UiAction, UiHost, UiModel};

use crate::state::{self, Post};

/// Event sink for both the Win32 chrome and CEF handlers.
pub struct AppHost;

impl UiHost for AppHost {
    fn snapshot(&self) -> UiModel {
        state::snapshot()
    }

    fn on_action(&self, action: UiAction) {
        state::on_action(action);
    }

    fn on_address_submit(&self, input: String) {
        let mut post = Post::default();
        state::with_state(|st| st.on_address_submit(input, &mut post));
        state::run_post(post);
    }

    fn on_panel_item(&self, index: usize, edit_text: Option<String>) {
        crate::panels::on_panel_item(index, edit_text);
    }

    fn on_shortcut(&self, shortcut: Shortcut) -> bool {
        state::on_shortcut(shortcut)
    }

    fn on_window_close(&self) {
        state::on_window_close();
    }

    fn on_content_rect(&self, rect: Rect) {
        state::on_content_rect(rect);
    }

    fn panel_view(&self, kind: PanelKind) -> PanelView {
        crate::panels::panel_view(kind)
    }
}

impl CefEvents for AppHost {
    fn on_tab_created(&self, tab: u64, browser: &Browser) {
        state::handle_tab_created(tab, browser);
    }

    fn on_tab_title(&self, tab: u64, title: &str) {
        state::handle_tab_title(tab, title);
    }

    fn on_tab_url(&self, tab: u64, url: &str) {
        state::handle_tab_url(tab, url);
    }

    fn on_fullscreen(&self, tab: u64, fullscreen: bool) {
        state::handle_fullscreen(tab, fullscreen);
    }

    fn on_tab_loading(&self, tab: u64, is_loading: bool, can_back: bool, can_forward: bool) {
        state::handle_tab_loading(tab, is_loading, can_back, can_forward);
    }

    fn on_tab_load_error(&self, tab: u64, error_code: i32, error_text: &str, failed_url: &str) {
        state::handle_tab_load_error(tab, error_code, error_text, failed_url);
    }

    fn on_tab_destroyed(&self, tab: u64) {
        state::handle_tab_destroyed(tab);
    }

    fn on_popup_request(&self, tab: u64, url: &str) -> bool {
        state::handle_popup_request(tab, url)
    }

    fn on_before_browse(&self, tab: u64, url: &str, is_redirect: bool) -> bool {
        state::handle_before_browse(tab, url, is_redirect)
    }

    fn on_request_check(
        &self,
        tab: u64,
        url: &str,
        top_url: &str,
        request_type: &str,
        method: &str,
    ) -> bool {
        state::check_request(tab, url, top_url, request_type, method)
    }

    fn on_download_before(
        &self,
        tab: u64,
        download_id: u32,
        suggested_name: &str,
        url: &str,
    ) -> Option<std::path::PathBuf> {
        state::handle_download_before(tab, download_id, suggested_name, url)
    }

    fn on_download_update(
        &self,
        tab: u64,
        update: DownloadUpdate,
        cancel: Option<DownloadItemCallback>,
    ) {
        state::handle_download_update(tab, update, cancel);
    }

    fn on_permission_prompt(&self, tab: u64, origin: &str, requested_bits: u32) -> bool {
        state::handle_permission_prompt(tab, origin, requested_bits)
    }

    fn on_shortcut(&self, _tab: u64, shortcut: Shortcut) -> bool {
        state::on_shortcut(shortcut)
    }

    fn on_console_message(&self, _tab: u64, _message: &str) {
        // Page console output is never logged.
    }

    fn on_certificate_error(&self, tab: u64, error_code: i32) {
        state::handle_certificate_error(tab, error_code);
    }

    fn on_render_terminated(&self, tab: u64, error_code: i32) {
        state::handle_render_terminated(tab, error_code);
    }
}
