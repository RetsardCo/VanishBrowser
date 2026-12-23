//! Session lifecycle state machine.
//!
//! ```text
//! Creating -> Active -> Closing -> Cleaning -> Destroyed
//!                                     |
//!                                     +--> CleanupFailed --retry--> Cleaning
//! ```
//!
//! `Destroyed` is terminal. A destroyed session can never become active again.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionPhase {
    Creating,
    Active,
    Closing,
    Cleaning,
    Destroyed,
    CleanupFailed,
}

impl SessionPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            SessionPhase::Creating => "Creating",
            SessionPhase::Active => "Active",
            SessionPhase::Closing => "Closing",
            SessionPhase::Cleaning => "Cleaning",
            SessionPhase::Destroyed => "Destroyed",
            SessionPhase::CleanupFailed => "CleanupFailed",
        }
    }
}

impl fmt::Display for SessionPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// True when the transition `from -> to` is allowed by the lifecycle.
pub fn is_allowed_transition(from: SessionPhase, to: SessionPhase) -> bool {
    use SessionPhase::*;
    matches!(
        (from, to),
        (Creating, Active)
            | (Creating, Closing)
            | (Active, Closing)
            | (Closing, Cleaning)
            | (Cleaning, Destroyed)
            | (Cleaning, CleanupFailed)
            | (CleanupFailed, Cleaning)
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionError {
    pub from: SessionPhase,
    pub to: SessionPhase,
}

impl fmt::Display for TransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "illegal session transition {} -> {}", self.from, self.to)
    }
}

impl std::error::Error for TransitionError {}

/// Guarded session state. Every phase change goes through `transition`.
#[derive(Debug, Clone)]
pub struct SessionMachine {
    phase: SessionPhase,
}

impl Default for SessionMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionMachine {
    pub fn new() -> Self {
        Self {
            phase: SessionPhase::Creating,
        }
    }

    pub fn phase(&self) -> SessionPhase {
        self.phase
    }

    pub fn transition(&mut self, to: SessionPhase) -> Result<(), TransitionError> {
        if is_allowed_transition(self.phase, to) {
            self.phase = to;
            Ok(())
        } else {
            Err(TransitionError {
                from: self.phase,
                to,
            })
        }
    }

    pub fn is_active(&self) -> bool {
        self.phase == SessionPhase::Active
    }

    pub fn is_terminal(&self) -> bool {
        self.phase == SessionPhase::Destroyed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SessionPhase::*;

    #[test]
    fn happy_path() {
        let mut m = SessionMachine::new();
        assert_eq!(m.phase(), Creating);
        m.transition(Active).unwrap();
        m.transition(Closing).unwrap();
        m.transition(Cleaning).unwrap();
        m.transition(Destroyed).unwrap();
        assert!(m.is_terminal());
        assert!(m.transition(Active).is_err());
        assert!(m.transition(Cleaning).is_err());
    }

    #[test]
    fn creation_failure_can_clean() {
        let mut m = SessionMachine::new();
        m.transition(Closing).unwrap();
        m.transition(Cleaning).unwrap();
        m.transition(Destroyed).unwrap();
    }

    #[test]
    fn cleanup_failure_retries_to_cleaning() {
        let mut m = SessionMachine::new();
        m.transition(Active).unwrap();
        m.transition(Closing).unwrap();
        m.transition(Cleaning).unwrap();
        m.transition(CleanupFailed).unwrap();
        assert!(m.transition(Active).is_err());
        m.transition(Cleaning).unwrap();
        m.transition(Destroyed).unwrap();
    }

    #[test]
    fn illegal_transitions_are_rejected() {
        assert!(!is_allowed_transition(Active, Creating));
        assert!(!is_allowed_transition(Active, Destroyed));
        assert!(!is_allowed_transition(Active, Cleaning));
        assert!(!is_allowed_transition(Destroyed, Active));
        assert!(!is_allowed_transition(Destroyed, CleanupFailed));
        let mut m = SessionMachine::new();
        assert!(m.transition(Destroyed).is_err());
        assert_eq!(m.phase(), Creating);
    }
}
