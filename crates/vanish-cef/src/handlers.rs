//! CEF application object, client and handler implementations.
//!
//! The handlers are thin: they read CEF request state, forward decisions to
//! [`CefEvents`] tagged with the client's tab token, and return the documented
//! CEF result.

use std::sync::Arc;

use cef::*;

use crate::events::{CefEvents, DownloadUpdate, media_bits_to_permission_bits, resource_type_name};

/// Switches that must never be passed to a Vanish child process.
const FORBIDDEN_CHILD_SWITCHES: [&str; 12] = [
    "no-sandbox",
    "disable-gpu-sandbox",
    "remote-debugging-port",
    "remote-debugging-pipe",
    "ignore-certificate-errors",
    "disable-web-security",
    "disable-site-isolation-trials",
    "enable-media-stream",
    "allow-running-insecure-content",
    "disable-features",
    "single-process",
    "disable-gpu",
];

fn userfree_to_string(value: CefStringUserfree) -> String {
    CefString::from(&value).to_string()
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

wrap_app! {
    pub struct VanishApp {
        start: Arc<dyn Fn() + Send + Sync>,
    }

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(VanishBrowserProcessHandler::new(self.start.clone()))
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(VanishRenderProcessHandler::new())
        }
    }
}

wrap_render_process_handler! {
    struct VanishRenderProcessHandler {}

    impl RenderProcessHandler {
        fn on_context_created(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _context: Option<&mut V8Context>,
        ) {
            // Runs before page scripts. Inject the YouTube ad skipper at
            // document start so ad fields never reach the player.
            if let Some(frame) = frame {
                crate::youtube::inject_if_youtube(frame);
            }
        }
    }
}

/// Create the CEF application. `start` runs once the CEF context is
/// initialized (on the UI thread) and creates the UI and first session.
pub fn build_app(start: Arc<dyn Fn() + Send + Sync>) -> App {
    VanishApp::new(start).into()
}

wrap_browser_process_handler! {
    struct VanishBrowserProcessHandler {
        start: Arc<dyn Fn() + Send + Sync>,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            (self.start)();
        }

        fn on_before_child_process_launch(&self, command_line: Option<&mut CommandLine>) {
            let Some(cmd) = command_line else {
                return;
            };
            for switch in FORBIDDEN_CHILD_SWITCHES {
                let name = CefString::from(switch);
                if cmd.has_switch(Some(&name)) != 0 {
                    cmd.remove_switch(Some(&name));
                    vanish_core::log::event("cef.child_switch_removed", &[("switch", switch)]);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Client
// ---------------------------------------------------------------------------

/// Build a browser client bound to `tab` (the application's tab token) that
/// forwards events to `events`.
pub fn create_client(tab: u64, events: Arc<dyn CefEvents>) -> Client {
    VanishClient::new(tab, events).into()
}

wrap_client! {
    struct VanishClient {
        tab: u64,
        events: Arc<dyn CefEvents>,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(VanishDisplayHandler::new(self.tab, self.events.clone()))
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(VanishLifeSpanHandler::new(self.tab, self.events.clone()))
        }
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(VanishLoadHandler::new(self.tab, self.events.clone()))
        }
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(VanishRequestHandler::new(self.tab, self.events.clone()))
        }
        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(VanishDownloadHandler::new(self.tab, self.events.clone()))
        }
        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(VanishKeyboardHandler::new(self.tab, self.events.clone()))
        }
        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(VanishPermissionHandler::new(self.tab, self.events.clone()))
        }
    }
}

// ---------------------------------------------------------------------------
// Display handler
// ---------------------------------------------------------------------------

wrap_display_handler! {
    struct VanishDisplayHandler {
        tab: u64,
        events: Arc<dyn CefEvents>,
    }

    impl DisplayHandler {
        fn on_address_change(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            let (Some(frame), Some(url)) = (frame, url) else {
                return;
            };
            if frame.is_main() == 0 {
                return;
            }
            let url = url.to_string();
            self.events.on_tab_url(self.tab, &url);
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            let title = title.map(|t| t.to_string()).unwrap_or_default();
            self.events.on_tab_title(self.tab, &title);
        }

        fn on_fullscreen_mode_change(
            &self,
            _browser: Option<&mut Browser>,
            fullscreen: ::std::os::raw::c_int,
        ) {
            self.events.on_fullscreen(self.tab, fullscreen != 0);
        }

        fn on_console_message(
            &self,
            _browser: Option<&mut Browser>,
            _level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            if let Some(message) = message {
                let message = message.to_string();
                self.events.on_console_message(self.tab, &message);
            }
            0
        }
    }
}

// ---------------------------------------------------------------------------
// Life span handler
// ---------------------------------------------------------------------------

wrap_life_span_handler! {
    struct VanishLifeSpanHandler {
        tab: u64,
        events: Arc<dyn CefEvents>,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            if let Some(target_url) = target_url {
                let url = target_url.to_string();
                if !url.is_empty() {
                    self.events.on_popup_request(self.tab, &url);
                }
            }
            // The popup is always cancelled; allowed URLs open as a new tab in
            // the same session instead.
            1
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                self.events.on_tab_created(self.tab, browser);
            }
        }

        fn do_close(&self, _browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            // The application closes browsers by destroying their host window.
            // Returning 0 would make CEF post WM_CLOSE to the root (main)
            // window. Returning 1 cancels browser-initiated closes (for
            // example window.close() from a page).
            1
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            self.events.on_tab_destroyed(self.tab);
        }
    }
}

// ---------------------------------------------------------------------------
// Load handler
// ---------------------------------------------------------------------------

wrap_load_handler! {
    struct VanishLoadHandler {
        tab: u64,
        events: Arc<dyn CefEvents>,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            can_go_back: ::std::os::raw::c_int,
            can_go_forward: ::std::os::raw::c_int,
        ) {
            self.events.on_tab_loading(
                self.tab,
                is_loading != 0,
                can_go_back != 0,
                can_go_forward != 0,
            );
            // Fallback: inject again when loading finishes in case the
            // render-process injection was not available.
            if is_loading == 0 {
                if let Some(frame) = browser.and_then(|b| b.main_frame()) {
                    let mut frame = frame;
                    crate::youtube::inject_if_youtube(&mut frame);
                }
            }
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            let Some(frame) = frame else {
                return;
            };
            if frame.is_main() == 0 {
                return;
            }
            let raw: sys::cef_errorcode_t = error_code.into();
            if raw == sys::cef_errorcode_t::ERR_ABORTED {
                return;
            }
            let error_text = error_text.map(|t| t.to_string()).unwrap_or_default();
            let failed_url = failed_url.map(|t| t.to_string()).unwrap_or_default();
            self.events
                .on_tab_load_error(self.tab, raw as i32, &error_text, &failed_url);
        }
    }
}

// ---------------------------------------------------------------------------
// Request handler
// ---------------------------------------------------------------------------

wrap_request_handler! {
    struct VanishRequestHandler {
        tab: u64,
        events: Arc<dyn CefEvents>,
    }

    impl RequestHandler {
        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: ::std::os::raw::c_int,
            is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let (Some(frame), Some(request)) = (frame, request) else {
                return 0;
            };
            if frame.is_main() == 0 {
                return 0;
            }
            let url = userfree_to_string(request.url());
            let allow = self
                .events
                .on_before_browse(self.tab, &url, is_redirect != 0);
            if allow { 0 } else { 1 }
        }

        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            if let Some(target_url) = target_url {
                let url = target_url.to_string();
                self.events.on_popup_request(self.tab, &url);
            }
            1
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            let Some(request) = request else {
                return None;
            };
            let url = userfree_to_string(request.url());
            if url.is_empty() {
                return None;
            }
            let method = userfree_to_string(request.method());
            let request_type = resource_type_name(request.resource_type());
            let top_url = frame
                .and_then(|f| f.browser())
                .and_then(|b| b.main_frame())
                .map(|f| userfree_to_string(f.url()))
                .unwrap_or_default();
            let block = self.events.on_request_check(
                self.tab,
                &url,
                &top_url,
                request_type,
                &method,
            );
            if block {
                Some(VanishResourceRequestHandler::new(true).into())
            } else {
                None
            }
        }

        fn on_certificate_error(
            &self,
            _browser: Option<&mut Browser>,
            cert_error: Errorcode,
            _request_url: Option<&CefString>,
            _ssl_info: Option<&mut Sslinfo>,
            _callback: Option<&mut Callback>,
        ) -> ::std::os::raw::c_int {
            let raw: sys::cef_errorcode_t = cert_error.into();
            self.events.on_certificate_error(self.tab, raw as i32);
            // Never override certificate validation: default handling cancels.
            0
        }

        fn on_render_process_terminated(
            &self,
            _browser: Option<&mut Browser>,
            _status: TerminationStatus,
            error_code: ::std::os::raw::c_int,
            _error_string: Option<&CefString>,
        ) {
            self.events.on_render_terminated(self.tab, error_code);
        }
    }
}

wrap_resource_request_handler! {
    struct VanishResourceRequestHandler {
        block: bool,
    }

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            if self.block {
                ReturnValue::CANCEL
            } else {
                ReturnValue::CONTINUE
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Download handler
// ---------------------------------------------------------------------------

wrap_download_handler! {
    struct VanishDownloadHandler {
        tab: u64,
        events: Arc<dyn CefEvents>,
    }

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            _url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            1
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(item), Some(callback)) = (download_item, callback) else {
                return 0;
            };
            let suggested = suggested_name
                .map(|s| s.to_string())
                .unwrap_or_else(|| "download.bin".to_string());
            let mut url = userfree_to_string(item.url());
            if url.is_empty() {
                url = userfree_to_string(item.original_url());
            }
            match self
                .events
                .on_download_before(self.tab, item.id(), &suggested, &url)
            {
                Some(path) => {
                    let path_str = path.to_string_lossy().to_string();
                    let cef_path = CefString::from(path_str.as_str());
                    callback.cont(Some(&cef_path), 0);
                    1
                }
                // Returning 0 without calling the callback uses default
                // handling, which cancels the download in Alloy style.
                None => 0,
            }
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else {
                return;
            };
            let update = DownloadUpdate {
                id: item.id(),
                url: userfree_to_string(item.url()),
                full_path: userfree_to_string(item.full_path()),
                suggested_name: userfree_to_string(item.suggested_file_name()),
                percent: item.percent_complete(),
                received_bytes: item.received_bytes(),
                total_bytes: item.total_bytes(),
                is_in_progress: item.is_in_progress() != 0,
                is_complete: item.is_complete() != 0,
                is_canceled: item.is_canceled() != 0,
            };
            let cancel_cb = callback.map(|cb| cb.clone());
            self.events
                .on_download_update(self.tab, update, cancel_cb);
        }
    }
}

// ---------------------------------------------------------------------------
// Keyboard handler
// ---------------------------------------------------------------------------

wrap_keyboard_handler! {
    struct VanishKeyboardHandler {
        tab: u64,
        events: Arc<dyn CefEvents>,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut sys::MSG>,
            _is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let Some(event) = event else {
                return 0;
            };
            if event.type_ != KeyEventType::KEYDOWN {
                return 0;
            }
            let m = event.modifiers;
            let ctrl = (m & 0x2) != 0;
            let alt = (m & 0x1) != 0;
            let shift = (m & 0x4) != 0;
            let Some(shortcut) = vanish_ui::shortcut_for_key(event.windows_key_code, ctrl, alt, shift)
            else {
                return 0;
            };
            if self.events.on_shortcut(self.tab, shortcut) {
                1
            } else {
                0
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Permission handler
// ---------------------------------------------------------------------------

wrap_permission_handler! {
    struct VanishPermissionHandler {
        tab: u64,
        events: Arc<dyn CefEvents>,
    }

    impl PermissionHandler {
        fn on_request_media_access_permission(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(callback) = callback else {
                return 0;
            };
            let origin = requesting_origin
                .map(|o| o.to_string())
                .unwrap_or_default();
            let bits = media_bits_to_permission_bits(requested_permissions);
            let allow = self
                .events
                .on_permission_prompt(self.tab, &origin, bits);
            callback.cont(if allow { requested_permissions } else { 0 });
            1
        }

        fn on_show_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            _prompt_id: u64,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(callback) = callback else {
                return 0;
            };
            let origin = requesting_origin
                .map(|o| o.to_string())
                .unwrap_or_default();
            let allow = self
                .events
                .on_permission_prompt(self.tab, &origin, requested_permissions);
            callback.cont(if allow {
                PermissionRequestResult::ACCEPT
            } else {
                PermissionRequestResult::DENY
            });
            1
        }
    }
}
