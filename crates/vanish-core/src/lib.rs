//! Shared types, policy, settings and small utilities for Vanish Browser.
//!
//! This crate is platform-neutral and contains no FFI.

pub mod ids;
pub mod log;
pub mod paths;
pub mod policy;
pub mod settings;
pub mod version;

pub use ids::random_id;
pub use policy::{
    OmniboxResult, SEARCH_ENGINES, SearchEngine, is_allowed_navigation_url, resolve_omnibox_input,
    resolve_omnibox_input_with_engine, sanitize_filename, search_engine_by_id, search_engine_index,
};
pub use settings::AppSettings;
