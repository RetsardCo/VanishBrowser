# Vanish Browser — Master To-Do List

Legend: `[ ]` Not started · `[x]` Complete · `[!]` Blocked / decision needed

Evidence for checked items is in `STATE.md` and `docs/reports/`.

## Project setup
- [ ] Create private Git repository. (this folder is not a git repository)
- [x] Add this documentation pack.
- [x] Add `.gitignore`, `rust-toolchain.toml`, and initial workspace after Phase 0.
- [ ] Configure Windows x64 CI.
- [x] Configure formatting and lint checks. (`cargo fmt --all`, `cargo clippy --workspace --all-targets`)
- [ ] Create issue labels for phase, bug, security, and documentation.

## Phase 0 — Feasibility
- [ ] Record Windows/Rust/Visual Studio/SDK/CMake versions. (Rust 1.99.1 and CEF 158 recorded; full inventory open)
- [x] Select CEF branch and binary distribution.
- [x] Verify cef-rs compatibility.
- [x] Prove sandbox-enabled startup.
- [x] Prove browser render/navigation/close.
- [x] Prove message-loop integration.
- [x] Verify licensing and runtime packaging.
- [x] Choose UI integration mode.
- [x] Approve Phase 0 gate.

## Phase 1 — Embedded browser
- [x] Rust workspace compiles.
- [x] CEF starts.
- [x] Browser window renders.
- [x] Navigation works.
- [x] Back/forward/reload/stop work.
- [x] TLS validation remains enabled.
- [x] Sandbox remains enabled.
- [x] CEF closes cleanly.
- [x] Integration tests pass.

## Phase 2 — Sessions
- [x] Session model/state machine.
- [x] Unique per-session storage boundary.
- [x] Cookie isolation test.
- [x] Cache isolation test.
- [x] localStorage isolation test.
- [x] IndexedDB isolation test.
- [x] Service worker isolation test.
- [ ] Permission isolation test. (per-context permission decisions implemented; no dedicated test)
- [x] Multi-session UI.
- [x] Close one session only.
- [x] Destroy all sessions.
- [x] Cleanup verification.
- [x] Cleanup failure reporting.
- [x] Crash recovery. (abandoned launch folder removed on next start; real crash kill not tested)
- [x] All session tests pass.

## Phase 3 — Adblock
- [x] Review adblock crate API/version/license.
- [x] CEF request callback adapter.
- [x] Resource-type mapping.
- [x] Top-level context handling.
- [x] EasyList source/license review.
- [x] EasyPrivacy source/license review.
- [x] Filter update pipeline.
- [x] Atomic list replacement.
- [x] Per-session counters.
- [x] Temporary site allowlist.
- [x] Real network integration tests. (local test server in self-test; online list download not tested)
- [x] False-positive regression tests.

## Phase 4 — UI and workflows
- [x] Session switcher.
- [x] Tabs.
- [x] Address/search bar.
- [x] Navigation controls.
- [x] Protection status.
- [x] Settings.
- [x] Permission prompts.
- [x] Download staging.
- [x] Explicit save destination.
- [x] Keyboard shortcuts.
- [ ] Accessibility checks.
- [x] About/Credits.

## Phase 5 — Security
- [x] FFI audit. (SAFETY comments; independent audit still open)
- [x] Unsafe Rust audit. (same)
- [x] Sandbox verification.
- [x] TLS validation tests.
- [x] Path traversal tests.
- [x] Reparse-point tests.
- [x] Process ownership tests.
- [x] Crash recovery tests.
- [x] Log privacy review.
- [x] Dependency/license audit. (SBOM + notices)
- [x] Security regression suite.
- [x] Threat model updated. (see `docs/THREAT_MODEL.md`; residual risks in `docs/reports/PHASE_5.md`)

## Phase 6 — Release
- [ ] CEF update policy. (process described in `docs/BUILD_AND_RELEASE.md`; no automation)
- [ ] Signed installer.
- [ ] Signed update packages.
- [x] SBOM.
- [x] Third-party notices.
- [ ] Clean-machine install test.
- [ ] Update test.
- [x] Uninstall test. (temp folder, no shortcuts/registry; `-NoShortcuts -NoRegistry` test)
- [x] Release notes. (`docs/reports/RELEASE_REPORT.md`, `docs/release/INSTALL_NOTES.txt`)
- [x] Known limitations. (`docs/release/INSTALL_NOTES.txt`, phase reports)
- [ ] Security contact.
- [ ] Release candidate approval. (human review and signing pending)

## Definition of done

A task is complete only when implementation, automated tests, relevant manual verification, documentation, and evidence are present. “Compiles” alone is not completion.
