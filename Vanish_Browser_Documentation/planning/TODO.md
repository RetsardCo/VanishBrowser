# Vanish Browser — Master To-Do List

Legend: `[ ]` Not started · `[x]` Complete · `[!]` Blocked / decision needed

## Project setup
- [ ] Create private Git repository.
- [ ] Add this documentation pack.
- [ ] Add `.gitignore`, `rust-toolchain.toml`, and initial workspace after Phase 0.
- [ ] Configure Windows x64 CI.
- [ ] Configure formatting and lint checks.
- [ ] Create issue labels for phase, bug, security, and documentation.

## Phase 0 — Feasibility
- [ ] Record Windows/Rust/Visual Studio/SDK/CMake versions.
- [ ] Select CEF branch and binary distribution.
- [ ] Verify cef-rs compatibility.
- [ ] Prove sandbox-enabled startup.
- [ ] Prove browser render/navigation/close.
- [ ] Prove message-loop integration.
- [ ] Verify licensing and runtime packaging.
- [ ] Choose UI integration mode.
- [ ] Approve Phase 0 gate.

## Phase 1 — Embedded browser
- [ ] Rust workspace compiles.
- [ ] CEF starts.
- [ ] Browser window renders.
- [ ] Navigation works.
- [ ] Back/forward/reload/stop work.
- [ ] TLS validation remains enabled.
- [ ] Sandbox remains enabled.
- [ ] CEF closes cleanly.
- [ ] Integration tests pass.

## Phase 2 — Sessions
- [ ] Session model/state machine.
- [ ] Unique per-session storage boundary.
- [ ] Cookie isolation test.
- [ ] Cache isolation test.
- [ ] localStorage isolation test.
- [ ] IndexedDB isolation test.
- [ ] Service worker isolation test.
- [ ] Permission isolation test.
- [ ] Multi-session UI.
- [ ] Close one session only.
- [ ] Destroy all sessions.
- [ ] Cleanup verification.
- [ ] Cleanup failure reporting.
- [ ] Crash recovery.
- [ ] All session tests pass.

## Phase 3 — Adblock
- [ ] Review adblock crate API/version/license.
- [ ] CEF request callback adapter.
- [ ] Resource-type mapping.
- [ ] Top-level context handling.
- [ ] EasyList source/license review.
- [ ] EasyPrivacy source/license review.
- [ ] Filter update pipeline.
- [ ] Atomic list replacement.
- [ ] Per-session counters.
- [ ] Temporary site allowlist.
- [ ] Real network integration tests.
- [ ] False-positive regression tests.

## Phase 4 — UI and workflows
- [ ] Session switcher.
- [ ] Tabs.
- [ ] Address/search bar.
- [ ] Navigation controls.
- [ ] Protection status.
- [ ] Settings.
- [ ] Permission prompts.
- [ ] Download staging.
- [ ] Explicit save destination.
- [ ] Keyboard shortcuts.
- [ ] Accessibility checks.
- [ ] About/Credits.

## Phase 5 — Security
- [ ] FFI audit.
- [ ] Unsafe Rust audit.
- [ ] Sandbox verification.
- [ ] TLS validation tests.
- [ ] Path traversal tests.
- [ ] Reparse-point tests.
- [ ] Process ownership tests.
- [ ] Crash recovery tests.
- [ ] Log privacy review.
- [ ] Dependency/license audit.
- [ ] Security regression suite.
- [ ] Threat model updated.

## Phase 6 — Release
- [ ] CEF update policy.
- [ ] Signed installer.
- [ ] Signed update packages.
- [ ] SBOM.
- [ ] Third-party notices.
- [ ] Clean-machine install test.
- [ ] Update test.
- [ ] Uninstall test.
- [ ] Release notes.
- [ ] Known limitations.
- [ ] Security contact.
- [ ] Release candidate approval.

## Definition of done

A task is complete only when implementation, automated tests, relevant manual verification, documentation, and evidence are present. “Compiles” alone is not completion.
