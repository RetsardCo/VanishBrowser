//! CEF integration layer for Vanish Browser.
//!
//! This crate owns the FFI boundary: the CEF application object, the browser
//! client and handlers, request-context creation and settings. Application
//! state stays in `vanish-app`; handlers forward events through the
//! [`CefEvents`] trait.

pub mod events;
pub mod handlers;
pub mod runtime;
pub mod youtube;

pub use events::{
    CefEvents, DownloadUpdate, PERMISSION_BITS, media_bits_to_permission_bits, permission_names,
    permission_summary, resource_type_name,
};
pub use handlers::{build_app, create_client};
pub use runtime::{build_settings, create_request_context};
