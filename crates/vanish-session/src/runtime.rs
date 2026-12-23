//! Launch runtime root and session directory management.
//!
//! Layout (under `%LOCALAPPDATA%\Vanish\Runtime` by default):
//!
//! ```text
//! <runtime root>/
//!   <launch-id>/                      one directory per Vanish launch
//!     ownership.json                  marker + schema + launch id
//!     owner.lock                      held exclusively by the live owner
//!     sessions/
//!       <session-id>/                 one directory per disposable session
//!         session.json                marker + schema + session/launch id
//!         downloads-staging/          staged downloads (cleaned on destroy)
//!
//! The CEF profile of a session is in memory (incognito request context), so no
//! Chromium profile files live under the session directory.
//! ```

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use vanish_core::{ids, log};
use vanish_platform::{
    ExclusiveFile, apply_restrictive_acl, has_reparse_component, is_reparse_point,
};

use crate::cleanup::{
    CleanupError, CleanupReport, contains_reparse_point, delete_verified, validate_owned_dir,
};

pub const OWNERSHIP_APP: &str = "VanishBrowser";
pub const OWNERSHIP_SCHEMA: u32 = 1;
const OWNERSHIP_FILE: &str = "ownership.json";
const LOCK_FILE: &str = "owner.lock";
const SESSION_FILE: &str = "session.json";
const MAX_MANIFEST_BYTES: u64 = 16 * 1024;

/// Marker file contents. Contains no browsing data.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OwnershipManifest {
    pub app: String,
    pub schema: u32,
    /// `"launch"` or `"session"`.
    pub kind: String,
    pub launch_id: String,
    #[serde(default)]
    pub session_id: Option<String>,
    pub pid: u32,
    pub created_unix: u64,
}

impl OwnershipManifest {
    fn launch(launch_id: &str) -> Self {
        Self {
            app: OWNERSHIP_APP.to_string(),
            schema: OWNERSHIP_SCHEMA,
            kind: "launch".to_string(),
            launch_id: launch_id.to_string(),
            session_id: None,
            pid: std::process::id(),
            created_unix: now_unix(),
        }
    }

    fn session(launch_id: &str, session_id: &str) -> Self {
        Self {
            app: OWNERSHIP_APP.to_string(),
            schema: OWNERSHIP_SCHEMA,
            kind: "session".to_string(),
            launch_id: launch_id.to_string(),
            session_id: Some(session_id.to_string()),
            pid: std::process::id(),
            created_unix: now_unix(),
        }
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug)]
pub enum RuntimeError {
    Io(String),
    Acl(String),
    Ownership(String),
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RuntimeError::Io(e) => write!(f, "runtime I/O error: {e}"),
            RuntimeError::Acl(e) => {
                write!(f, "failed to restrict session directory permissions: {e}")
            }
            RuntimeError::Ownership(e) => write!(f, "ownership error: {e}"),
        }
    }
}

impl std::error::Error for RuntimeError {}

/// Report from startup orphan cleanup.
#[derive(Debug, Clone, Default)]
pub struct OrphanReport {
    /// Launch directories that were safely removed.
    pub removed: Vec<String>,
    /// Entries that were left untouched, with a reason code.
    pub skipped: Vec<(String, String)>,
    /// Launch directories that should have been removed but could not be.
    pub failed: Vec<(String, String)>,
}

/// Handle to the current launch's runtime directory. The exclusive lock is
/// held while this value is alive.
pub struct RuntimeRoot {
    launch_id: String,
    path: PathBuf,
    sessions_dir: PathBuf,
    lock: Option<ExclusiveFile>,
}

impl RuntimeRoot {
    /// Clean stale Vanish-owned launch directories, then create and lock the
    /// runtime directory for this launch.
    pub fn create(runtime_root: &Path) -> Result<(Self, OrphanReport), RuntimeError> {
        fs::create_dir_all(runtime_root).map_err(|e| RuntimeError::Io(e.to_string()))?;
        apply_restrictive_acl(runtime_root).map_err(|e| RuntimeError::Acl(e.to_string()))?;

        let report = cleanup_orphans(runtime_root);
        for (name, error) in &report.failed {
            log::event(
                "runtime.orphan_cleanup_failed",
                &[("launch_id", name), ("error", error)],
            );
        }

        let mut launch_id = ids::random_id(16);
        if !ids::is_valid_launch_id(&launch_id) {
            return Err(RuntimeError::Ownership("OS random generator failed".into()));
        }
        let path = runtime_root.join(&launch_id);
        // Extremely unlikely collision; pick a new id if it exists.
        if path.exists() {
            launch_id = ids::random_id(16);
        }
        let path = runtime_root.join(&launch_id);
        fs::create_dir(&path).map_err(|e| RuntimeError::Io(e.to_string()))?;
        let result = (|| {
            apply_restrictive_acl(&path).map_err(|e| RuntimeError::Acl(e.to_string()))?;
            let lock_path = path.join(LOCK_FILE);
            let lock = ExclusiveFile::acquire(&lock_path)
                .map_err(|e| RuntimeError::Io(format!("lock file: {e}")))?;
            let manifest = OwnershipManifest::launch(&launch_id);
            write_json_atomic(&path.join(OWNERSHIP_FILE), &manifest)
                .map_err(|e| RuntimeError::Io(format!("ownership manifest: {e}")))?;
            let sessions_dir = path.join("sessions");
            fs::create_dir(&sessions_dir).map_err(|e| RuntimeError::Io(e.to_string()))?;
            apply_restrictive_acl(&sessions_dir).map_err(|e| RuntimeError::Acl(e.to_string()))?;
            Ok((sessions_dir, lock))
        })();
        match result {
            Ok((sessions_dir, lock)) => Ok((
                Self {
                    launch_id,
                    path,
                    sessions_dir,
                    lock: Some(lock),
                },
                report,
            )),
            Err(e) => {
                // Best-effort rollback of the directory we just created.
                let _ = fs::remove_dir_all(&path);
                Err(e)
            }
        }
    }

    pub fn launch_id(&self) -> &str {
        &self.launch_id
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn sessions_dir(&self) -> &Path {
        &self.sessions_dir
    }

    /// Create a new isolated session directory with its own download staging
    /// path. The CEF profile for the session is in memory.
    pub fn create_session_dir(&self) -> Result<SessionPaths, RuntimeError> {
        let id = ids::random_id(16);
        if !ids::is_valid_session_id(&id) {
            return Err(RuntimeError::Ownership("OS random generator failed".into()));
        }
        let dir = self.sessions_dir.join(&id);
        fs::create_dir(&dir).map_err(|e| RuntimeError::Io(e.to_string()))?;
        let result = (|| {
            apply_restrictive_acl(&dir).map_err(|e| RuntimeError::Acl(e.to_string()))?;
            let staging_dir = dir.join("downloads-staging");
            fs::create_dir(&staging_dir).map_err(|e| RuntimeError::Io(e.to_string()))?;
            let manifest = OwnershipManifest::session(&self.launch_id, &id);
            write_json_atomic(&dir.join(SESSION_FILE), &manifest)
                .map_err(|e| RuntimeError::Io(format!("session manifest: {e}")))?;
            Ok(SessionPaths {
                id: id.clone(),
                dir: dir.clone(),
                staging_dir,
            })
        })();
        match result {
            Ok(paths) => Ok(paths),
            Err(e) => {
                let _ = fs::remove_dir_all(&dir);
                Err(e)
            }
        }
    }

    /// Release the ownership lock and remove the launch directory after all
    /// sessions have been deleted. Verifies absence.
    ///
    /// Chromium child processes (network, storage, GPU) can hold files in the
    /// launch's `sessions` folder for a short time after `cef_shutdown()`, so
    /// removal is retried for a bounded time before it is reported as failed.
    ///
    /// The manifest and lock file are removed last. If a file under `sessions`
    /// stays locked, the manifest and lock file remain in place, so the
    /// validated orphan cleanup on the next launch can still own and remove
    /// this directory.
    pub fn finish(mut self) -> Result<(), CleanupError> {
        self.lock = None;
        if !self.path.exists() {
            return Ok(());
        }
        if is_reparse_point(&self.path) || contains_reparse_point(&self.path) {
            return Err(CleanupError::Validation(
                "reparse point inside launch directory".into(),
            ));
        }
        let mut last_error = String::new();
        // Step 1: delete everything except the manifest and lock file.
        for attempt in 0..8 {
            let Ok(entries) = fs::read_dir(&self.path) else {
                break;
            };
            let mut blocked = false;
            for entry in entries.flatten() {
                let name = entry.file_name();
                if name == OWNERSHIP_FILE || name == LOCK_FILE {
                    continue;
                }
                let path = entry.path();
                let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                let res = if is_dir {
                    fs::remove_dir_all(&path)
                } else {
                    fs::remove_file(&path)
                };
                if let Err(e) = res {
                    if path.exists() {
                        last_error = e.to_string();
                        blocked = true;
                    }
                }
            }
            if !blocked {
                break;
            }
            if attempt < 7 {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        // Only remove the manifest and lock file when no content is left.
        // The lock is already released, so `remove_dir_all` is safe here.
        if last_error.is_empty()
            || fs::read_dir(&self.path)
                .map(|e| {
                    e.flatten().all(|x| {
                        let n = x.file_name();
                        n == OWNERSHIP_FILE || n == LOCK_FILE
                    })
                })
                .unwrap_or(false)
        {
            match fs::remove_dir_all(&self.path) {
                Ok(()) => {}
                Err(e) => last_error = e.to_string(),
            }
        }
        if self.path.exists() {
            Err(CleanupError::StillPresent {
                path: self.path.clone(),
                last_error,
            })
        } else {
            Ok(())
        }
    }
}

/// Paths belonging to one disposable session.
#[derive(Debug, Clone)]
pub struct SessionPaths {
    pub id: String,
    pub dir: PathBuf,
    pub staging_dir: PathBuf,
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let json = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    fs::rename(&tmp, path)
}

fn read_manifest(path: &Path) -> Option<OwnershipManifest> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<OwnershipManifest>(&text).ok()
}

/// Remove abandoned Vanish-owned launch directories beneath `runtime_root`.
///
/// Safety rules:
/// * Only direct children with a valid launch-id name are considered.
/// * The directory must carry a matching `ownership.json` marker.
/// * The `owner.lock` file must exist and be acquirable, proving no live
///   Vanish process owns the directory.
/// * Reparse points (at any level) cause the entry to be skipped.
/// * Any failure is reported, never retried blindly against other paths.
pub fn cleanup_orphans(runtime_root: &Path) -> OrphanReport {
    let mut report = OrphanReport::default();
    let Ok(root_canon) = runtime_root.canonicalize() else {
        return report;
    };
    if is_reparse_point(&root_canon) {
        report
            .skipped
            .push((".".into(), "runtime-root-reparse".into()));
        return report;
    }
    let Ok(entries) = fs::read_dir(&root_canon) else {
        return report;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            report.skipped.push((name, "not-a-directory".into()));
            continue;
        }
        if !ids::is_valid_launch_id(&name) {
            report.skipped.push((name, "unrecognized-name".into()));
            continue;
        }
        if has_reparse_component(&root_canon, &path) {
            report.skipped.push((name, "reparse-point".into()));
            continue;
        }
        let Some(manifest) = read_manifest(&path.join(OWNERSHIP_FILE)) else {
            report
                .skipped
                .push((name, "missing-or-invalid-manifest".into()));
            continue;
        };
        if manifest.app != OWNERSHIP_APP
            || manifest.schema != OWNERSHIP_SCHEMA
            || manifest.kind != "launch"
            || manifest.launch_id != name
        {
            report.skipped.push((name, "manifest-mismatch".into()));
            continue;
        }
        let lock_path = path.join(LOCK_FILE);
        if !lock_path.is_file() {
            report.skipped.push((name, "missing-lock-file".into()));
            continue;
        }
        // If the lock can be acquired, no live owner holds it.
        let lock = match ExclusiveFile::acquire(&lock_path) {
            Ok(lock) => lock,
            Err(_) => {
                report.skipped.push((name, "live-owner".into()));
                continue;
            }
        };
        if contains_reparse_point(&path) {
            report.skipped.push((name, "reparse-inside".into()));
            drop(lock);
            continue;
        }
        // Release the probe lock so remove_dir_all can delete the file.
        drop(lock);
        match fs::remove_dir_all(&path) {
            Ok(()) if !path.exists() => {
                log::event("runtime.orphan_removed", &[("launch_id", &name)]);
                report.removed.push(name);
            }
            Ok(()) => report
                .failed
                .push((name, "still-present-after-removal".into())),
            Err(e) => report.failed.push((name, format!("delete: {}", e.kind()))),
        }
    }
    report
}

/// Validate the session manifest before deleting a session directory.
pub fn verify_session_manifest(launch_dir: &Path, session_dir: &Path) -> Result<(), CleanupError> {
    let leaf = session_dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| CleanupError::Validation("missing session directory name".into()))?;
    let launch_id = launch_dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| CleanupError::Validation("missing launch directory name".into()))?;
    let manifest_path = session_dir.join(SESSION_FILE);
    let meta = fs::symlink_metadata(&manifest_path)
        .map_err(|_| CleanupError::Validation("session manifest missing".into()))?;
    if !meta.is_file() || meta.len() > MAX_MANIFEST_BYTES || is_reparse_point(&manifest_path) {
        return Err(CleanupError::Validation(
            "session manifest invalid type".into(),
        ));
    }
    let Some(manifest) = read_manifest(&manifest_path) else {
        return Err(CleanupError::Validation(
            "session manifest unreadable".into(),
        ));
    };
    if manifest.app != OWNERSHIP_APP
        || manifest.schema != OWNERSHIP_SCHEMA
        || manifest.kind != "session"
        || manifest.launch_id != launch_id
        || manifest.session_id.as_deref() != Some(leaf)
    {
        return Err(CleanupError::Validation("session manifest mismatch".into()));
    }
    Ok(())
}

/// Verify ownership, then delete a session directory with retries and
/// verified absence. Safe to call from a worker thread.
pub fn delete_session_dir(
    launch_dir: &Path,
    session_dir: &Path,
    attempts: u32,
    delay: std::time::Duration,
) -> Result<CleanupReport, CleanupError> {
    let sessions_parent = launch_dir.join("sessions");
    // Structural validation first (canonical path + no reparse points).
    let canon = validate_owned_dir(session_dir, &sessions_parent, ids::is_valid_session_id)?;
    verify_session_manifest(launch_dir, &canon)?;
    delete_verified(
        session_dir,
        &sessions_parent,
        ids::is_valid_session_id,
        attempts,
        delay,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn temp_runtime(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vanish-runtime-{tag}-{}-{}",
            std::process::id(),
            vanish_core::random_id(4)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn launch_and_session_layout() {
        let root = temp_runtime("layout");
        let (rt, report) = RuntimeRoot::create(&root).unwrap();
        assert!(report.removed.is_empty());
        assert!(rt.path().join("ownership.json").is_file());
        assert!(rt.path().join("owner.lock").is_file());

        let s = rt.create_session_dir().unwrap();
        assert!(ids::is_valid_session_id(&s.id));
        assert!(s.staging_dir.is_dir());
        assert!(!s.dir.join("cef-profile").exists());
        assert!(s.dir.join("session.json").is_file());
        verify_session_manifest(rt.path(), &s.dir).unwrap();

        let deleted = delete_session_dir(rt.path(), &s.dir, 5, Duration::from_millis(10)).unwrap();
        assert!(deleted.verified_absent);
        assert!(!s.dir.exists());
        rt.finish().unwrap();
        assert!(!root.join("x").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn live_launch_is_not_treated_as_orphan() {
        let root = temp_runtime("live");
        let (rt1, _) = RuntimeRoot::create(&root).unwrap();
        // A second launch while the first is alive must skip the first dir.
        let (rt2, report) = RuntimeRoot::create(&root).unwrap();
        assert!(report.removed.is_empty());
        assert!(
            report
                .skipped
                .iter()
                .any(|(id, reason)| id == rt1.launch_id() && reason == "live-owner")
        );
        assert!(rt1.path().is_dir());
        rt2.finish().unwrap();
        assert!(rt1.path().is_dir());
        rt1.finish().unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn abandoned_launch_is_removed_and_invalid_entries_are_kept() {
        let root = temp_runtime("orphan");

        // Abandoned Vanish launch (marker valid, lock file exists, no owner).
        let stale_id = ids::random_id(16);
        let stale = root.join(&stale_id);
        fs::create_dir_all(stale.join("sessions").join(ids::random_id(16))).unwrap();
        fs::write(
            stale.join("ownership.json"),
            serde_json::to_vec(&OwnershipManifest::launch(&stale_id)).unwrap(),
        )
        .unwrap();
        fs::write(stale.join("owner.lock"), b"").unwrap();

        // Foreign directory with forged marker: launch id does not match name.
        let forged_id = ids::random_id(16);
        let forged = root.join(&forged_id);
        fs::create_dir_all(&forged).unwrap();
        let other_id = ids::random_id(16);
        fs::write(
            forged.join("ownership.json"),
            serde_json::to_vec(&OwnershipManifest::launch(&other_id)).unwrap(),
        )
        .unwrap();
        fs::write(forged.join("owner.lock"), b"").unwrap();

        // Unrelated user directory.
        let unrelated = root.join("my-notes");
        fs::create_dir_all(&unrelated).unwrap();
        fs::write(unrelated.join("note.txt"), b"keep me").unwrap();

        let report = cleanup_orphans(&root);
        assert!(report.removed.contains(&stale_id), "{report:?}");
        assert!(!stale.exists());
        assert!(forged.exists(), "forged manifest must be kept");
        assert!(
            unrelated.join("note.txt").exists(),
            "unrelated dir must be kept"
        );
        assert!(
            report
                .skipped
                .iter()
                .any(|(n, r)| n == "my-notes" && r == "unrecognized-name")
        );
        assert!(
            report
                .skipped
                .iter()
                .any(|(n, r)| n == &forged_id && r == "manifest-mismatch")
        );

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn finish_keeps_manifest_when_sessions_content_is_locked() {
        let root = temp_runtime("locked");
        let (rt, _) = RuntimeRoot::create(&root).unwrap();
        let launch_id = rt.launch_id().to_string();
        let launch_dir = rt.path().to_path_buf();
        // Simulate Chromium's locked global profile file inside `sessions`.
        let locked_path = rt.sessions_dir().join("Local State");
        fs::write(&locked_path, b"{}").unwrap();
        let held = ExclusiveFile::acquire(&locked_path).unwrap();

        let err = rt.finish().unwrap_err();
        assert!(matches!(err, CleanupError::StillPresent { .. }));
        assert!(launch_dir.exists());
        assert!(
            launch_dir.join("ownership.json").is_file(),
            "manifest must survive a partial finish"
        );
        assert!(
            launch_dir.join("owner.lock").is_file(),
            "lock file must survive a partial finish"
        );

        // Next launch: the orphan cleanup validates and removes the folder.
        drop(held);
        let report = cleanup_orphans(&root);
        assert!(report.removed.contains(&launch_id), "{report:?}");
        assert!(!launch_dir.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn tampered_session_manifest_blocks_deletion() {
        let root = temp_runtime("tamper");
        let (rt, _) = RuntimeRoot::create(&root).unwrap();
        let s = rt.create_session_dir().unwrap();
        // Overwrite manifest with a different launch id.
        let bad = OwnershipManifest::session("00000000000000000000000000000000", &s.id);
        fs::write(
            s.dir.join("session.json"),
            serde_json::to_vec(&bad).unwrap(),
        )
        .unwrap();
        let err = delete_session_dir(rt.path(), &s.dir, 1, Duration::from_millis(1)).unwrap_err();
        assert!(matches!(err, CleanupError::Validation(_)));
        assert!(s.dir.exists());
        rt.finish().unwrap();
        fs::remove_dir_all(&root).unwrap();
    }
}
