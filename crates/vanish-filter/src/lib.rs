//! Native ad and tracker filtering for Vanish Browser.
//!
//! The matching engine is Brave's `adblock` Rust crate (MPL-2.0). This crate
//! adds list management, safe HTTPS-only list updates, atomic storage with
//! integrity checks, and a small engine wrapper used by the CEF adapter.

pub mod engine;
pub mod lists;

pub use engine::{BlockCategory, FilterEngine, LoadStats, MatchOutcome};
pub use lists::{
    FetchError, FilterListSource, FilterStore, ListGroup, ListId, SOURCES, UpdateReport,
    fetch_list, validate_list_content, validate_source_url,
};
