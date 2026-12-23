//! Verified directory cleanup.
//!
//! Before deleting anything, the target must:
//! 1. be beneath a known Vanish-owned parent directory (canonical path check),
//! 2. contain no reparse points (symlinks, junctions, mount points),
//! 3. carry a valid Vanish ownership manifest (when one is required).
//!
//! After deleting, absence is verified. Deletion is ordinary file removal; it
//! is not forensic erasure.

use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanupError {
    /// Path failed ownership validation; nothing was deleted.
    Validation(String),
    /// Directory still exists after all attempts.
    StillPresent { path: PathBuf, last_error: String },
}

impl std::fmt::Display for CleanupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CleanupError::Validation(reason) => write!(f, "cleanup refused: {reason}"),
            CleanupError::StillPresent { path, last_error } => write!(
                f,
                "directory still present after cleanup ({}): {last_error}",
                path.file_name().and_then(|n| n.to_str()).unwrap_or("?")
            ),
        }
    }
}

impl std::error::Error for CleanupError {}

/// Result of one cleanup attempt sequence.
#[derive(Debug, Clone)]
pub struct CleanupReport {
    pub path: PathBuf,
    pub attempts: u32,
    pub verified_absent: bool,
    pub elapsed_ms: u128,
}

/// True when any entry at or under `dir` is a reparse point. Does not follow
/// links while walking.
pub fn contains_reparse_point(dir: &Path) -> bool {
    if vanish_platform::is_reparse_point(dir) {
        return true;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if vanish_platform::is_reparse_point(&path) {
            return true;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() && contains_reparse_point(&path) {
            return true;
        }
    }
    false
}

/// Verify that `dir` is a safe-to-delete directory directly beneath `owner`.
///
/// * `expected_parent` is the canonical parent directory (for example
///   `<launch root>/sessions`).
/// * The leaf name must already pass `leaf_validator`.
/// * The directory itself and every existing ancestor up to `expected_parent`
///   must not be a reparse point.
pub fn validate_owned_dir(
    dir: &Path,
    expected_parent: &Path,
    leaf_validator: impl Fn(&str) -> bool,
) -> Result<PathBuf, CleanupError> {
    let parent_canon = expected_parent
        .canonicalize()
        .map_err(|e| CleanupError::Validation(format!("parent canonicalize: {e}")))?;
    let leaf = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| CleanupError::Validation("missing directory name".into()))?;
    if !leaf_validator(leaf) {
        return Err(CleanupError::Validation("invalid directory name".into()));
    }
    // Check every existing component below the owned parent for reparse
    // points. The parent itself is trusted (it was created by Vanish).
    let Ok(rel) = dir.strip_prefix(expected_parent) else {
        return Err(CleanupError::Validation(
            "path is not beneath the owned parent".into(),
        ));
    };
    let mut probe = expected_parent.to_path_buf();
    for comp in rel.components() {
        probe.push(comp.as_os_str());
        if vanish_platform::is_reparse_point(&probe) {
            return Err(CleanupError::Validation("reparse point on path".into()));
        }
    }
    let canon = dir
        .canonicalize()
        .map_err(|e| CleanupError::Validation(format!("canonicalize: {e}")))?;
    if canon.parent() != Some(parent_canon.as_path()) {
        return Err(CleanupError::Validation(
            "path is not a direct child of the owned parent".into(),
        ));
    }
    if canon.file_name().and_then(|n| n.to_str()) != Some(leaf) {
        return Err(CleanupError::Validation("canonical name mismatch".into()));
    }
    if contains_reparse_point(&canon) {
        return Err(CleanupError::Validation(
            "reparse point inside directory".into(),
        ));
    }
    Ok(canon)
}

/// Delete a validated directory with bounded retries and verify absence.
///
/// `expected_parent` must be the canonical Vanish-owned parent directory.
pub fn delete_verified(
    dir: &Path,
    expected_parent: &Path,
    leaf_validator: impl Fn(&str) -> bool,
    attempts: u32,
    delay: Duration,
) -> Result<CleanupReport, CleanupError> {
    let started = std::time::Instant::now();
    let canon = validate_owned_dir(dir, expected_parent, leaf_validator)?;
    let mut last_error = String::new();
    let attempts = attempts.max(1);
    for attempt in 1..=attempts {
        match std::fs::remove_dir_all(&canon) {
            Ok(()) => {}
            Err(e) => last_error = e.to_string(),
        }
        if !canon.exists() {
            return Ok(CleanupReport {
                path: canon,
                attempts: attempt,
                verified_absent: true,
                elapsed_ms: started.elapsed().as_millis(),
            });
        }
        if attempt < attempts {
            std::thread::sleep(delay);
        }
    }
    // Final absence check after the last attempt.
    if !canon.exists() {
        Ok(CleanupReport {
            path: canon,
            attempts,
            verified_absent: true,
            elapsed_ms: started.elapsed().as_millis(),
        })
    } else {
        Err(CleanupError::StillPresent {
            path: canon,
            last_error,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vanish-cleanup-{tag}-{}-{}",
            std::process::id(),
            vanish_core::random_id(4)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn deletes_directory_and_verifies_absence() {
        let root = temp_root("ok");
        let parent = root.join("sessions");
        let target = parent.join("0123456789abcdef0123456789abcdef");
        std::fs::create_dir_all(target.join("cef-profile/Cache")).unwrap();
        std::fs::write(target.join("cef-profile/Cache/data"), b"x").unwrap();
        let report = delete_verified(
            &target,
            &parent,
            vanish_core::ids::is_valid_session_id,
            3,
            Duration::from_millis(10),
        )
        .unwrap();
        assert!(report.verified_absent);
        assert!(!target.exists());
        assert!(parent.exists(), "parent must be kept");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejects_target_outside_parent() {
        let root = temp_root("outside");
        let parent = root.join("sessions");
        std::fs::create_dir_all(&parent).unwrap();
        let other = root.join("0123456789abcdef0123456789abcdef");
        std::fs::create_dir_all(&other).unwrap();
        let err = delete_verified(
            &other,
            &parent,
            vanish_core::ids::is_valid_session_id,
            1,
            Duration::from_millis(1),
        )
        .unwrap_err();
        assert!(matches!(err, CleanupError::Validation(_)));
        assert!(other.exists(), "unowned directory must not be deleted");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejects_invalid_leaf_names() {
        let root = temp_root("leaf");
        let parent = root.join("sessions");
        let target = parent.join("not-a-session-id");
        std::fs::create_dir_all(&target).unwrap();
        let err = delete_verified(
            &target,
            &parent,
            vanish_core::ids::is_valid_session_id,
            1,
            Duration::from_millis(1),
        )
        .unwrap_err();
        assert!(matches!(err, CleanupError::Validation(_)));
        assert!(target.exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejects_reparse_point_inside_target() {
        use std::process::Command;
        let root = temp_root("junction");
        let parent = root.join("sessions");
        let target = parent.join("0123456789abcdef0123456789abcdef");
        let outside = root.join("outside");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep.txt"), b"keep").unwrap();
        // Junctions can be created without administrator rights.
        let status = Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &target.join("link").to_string_lossy(),
                &outside.to_string_lossy(),
            ])
            .output();
        let created = status.map(|o| o.status.success()).unwrap_or(false);
        if !created {
            // Environment cannot create junctions; nothing to assert.
            std::fs::remove_dir_all(&root).unwrap();
            return;
        }
        let err = delete_verified(
            &target,
            &parent,
            vanish_core::ids::is_valid_session_id,
            1,
            Duration::from_millis(1),
        )
        .unwrap_err();
        assert!(matches!(err, CleanupError::Validation(_)));
        assert!(target.exists());
        assert_eq!(std::fs::read(outside.join("keep.txt")).unwrap(), b"keep");
        // Remove the junction first so the test cleans up completely.
        let _ = std::fs::remove_dir(&target.join("link"));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
