//! Disposable session lifecycle: state machine, owned storage layout,
//! verified cleanup and startup orphan recovery.

pub mod cleanup;
pub mod runtime;
pub mod state;

pub use cleanup::{CleanupError, CleanupReport, delete_verified};
pub use runtime::{
    OWNERSHIP_APP, OWNERSHIP_SCHEMA, OrphanReport, OwnershipManifest, RuntimeError, RuntimeRoot,
    SessionPaths,
};
pub use state::{SessionMachine, SessionPhase, TransitionError};
