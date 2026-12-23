# Phase 2 — Disposable session engine

Status: **PASS in self-test**.

## Implemented
- Session state machine (`vanish-session/src/state.rs`): Creating, Active,
  Closing, Cleaning, Destroyed, CleanupFailed.
- Random session and launch IDs; owned runtime folder
  `%LOCALAPPDATA%\Vanish\Runtime\<launch-id>\sessions\<session-id>\`.
- One in-memory (incognito) CEF request context per session: empty `cache_path`,
  verified non-global before use. No session profile files on disk.
- Restrictive ACLs on owned folders, exclusive owner lock, ownership manifests.
- Cleanup checks: canonical path, parent is the owned `sessions` folder, no
  reparse points at any level, manifest matches launch/session ID. Absence is
  verified after delete; failures are reported, never hidden.
- Orphan cleanup at start; a deferred launch folder keeps its manifest and lock
  file so the next launch removes it (OPEN-4 fix, 2026-12-21).

## Evidence (self-test, 2026-12-21, 11/11 pass, exit 0)
- `session A stores cookie, localStorage, IndexedDB, Cache Storage and service worker`.
- `session A reads back its own storage` (`cookie=true localStorage=true
  indexedDB=true cache=true serviceWorker=true swFetch=true`).
- `session B cannot see session A storage` (`cookieEmpty=true localStorageEmpty=true
  indexedDBEmpty=true cacheEmpty=true serviceWorkerEmpty=true networkFetch=true`).
- `destroy session A deletes its folder (verified) and keeps session B working`.
- `session B still has no session A data after session A is destroyed`.
- Two selftest runs in a row: run 2 logs `runtime.orphan_removed launch_id="…"`
  and `runtime.created orphans_removed="1"`; only the new launch folder remains.
- `cargo test -p vanish-session`: 13 tests pass, including
  `finish_keeps_manifest_when_sessions_content_is_locked`.

## NOT TESTED
- Permission isolation check in the self-test (permission decisions are
  per-context in CEF, but no dedicated selftest check exists yet).
- Crash recovery with a real killed process (orphan cleanup is tested with
  abandoned folders).
