# Development Roadmap

## Phase 0 — Feasibility, architecture, and threat model
**Goal:** Prove the chosen embedded Chromium path is viable before building product features.

- [ ] Inventory development environment.
- [ ] Select a supported CEF branch and matching binary distribution.
- [ ] Evaluate `cef-rs` against that CEF branch.
- [ ] Build a minimal Windows x64 CEF application.
- [ ] Prove sandbox-enabled startup using the currently documented CEF Windows requirements.
- [ ] Prove CEF message-loop integration.
- [ ] Prove one browser window can render, navigate, and close.
- [ ] Verify runtime packaging and licenses.
- [ ] Compare UI embedding options.
- [ ] Record decision and test evidence.

**Gate:** No sandbox-disabled workaround. If sandbox-enabled startup is not proven, stop.

## Phase 1 — Minimal embedded browser
- [ ] Create minimal Rust workspace.
- [ ] Integrate selected CEF binding/bootstrap.
- [ ] Add browser window and navigation.
- [ ] Add address bar, back, forward, reload, stop.
- [ ] Add safe external protocol handling.
- [ ] Add process lifecycle diagnostics.
- [ ] Add integration tests.

**Gate:** One browser works reliably and shuts down cleanly with sandbox enabled.

## Phase 2 — Disposable session engine
- [ ] Implement session state machine.
- [ ] Create unique session IDs and owned temp roots.
- [ ] Create one dedicated CEF context per session.
- [ ] Verify cookie isolation.
- [ ] Verify cache isolation.
- [ ] Verify localStorage/IndexedDB/service-worker isolation.
- [ ] Add per-session tabs.
- [ ] Implement close-and-destroy.
- [ ] Implement destroy-all.
- [ ] Implement orderly app shutdown.
- [ ] Implement safe orphan cleanup.
- [ ] Add cleanup failure UI and retry.

**Gate:** All session isolation and destruction acceptance tests pass.

## Phase 3 — Ad and tracker blocking
- [ ] Integrate Brave `adblock` crate.
- [ ] Connect CEF request interception to filter engine.
- [ ] Map request types and top-level context correctly.
- [ ] Add EasyList/EasyPrivacy source review.
- [ ] Implement safe list update pipeline.
- [ ] Add per-session counters.
- [ ] Add per-site temporary allowlist.
- [ ] Add filter regression fixtures.
- [ ] Evaluate cosmetic filtering separately.

**Gate:** Real CEF network requests are blocked/allowed correctly and tests pass.

## Phase 4 — Product UI and workflows
- [ ] Implement session switcher.
- [ ] Implement tab strip.
- [ ] Implement navigation toolbar.
- [ ] Implement settings.
- [ ] Implement protection status and counters.
- [ ] Implement permission prompts and reset.
- [ ] Implement download staging and explicit save.
- [ ] Add keyboard shortcuts and accessibility.
- [ ] Add About/Credits and version display.

**Gate:** UX workflows pass end-to-end tests.

## Phase 5 — Security hardening and reliability
- [ ] Review FFI and unsafe code.
- [ ] Verify sandbox and TLS validation.
- [ ] Test path traversal/reparse-point defenses.
- [ ] Test crash recovery and locked-file cleanup.
- [ ] Test process ownership and shutdown.
- [ ] Test update integrity.
- [ ] Run dependency/license audit.
- [ ] Run security regression suite.
- [ ] Document residual risks.

**Gate:** No unresolved critical/high severity defects.

## Phase 6 — Packaging and release
- [ ] Create Windows installer.
- [ ] Add required CEF and third-party notices.
- [ ] Configure code signing.
- [ ] Create update process.
- [ ] Build on clean Windows CI.
- [ ] Test install, launch, update, uninstall.
- [ ] Publish release notes and known limitations.
- [ ] Publish security contact and support policy.

**Gate:** All release-blocking acceptance tests pass.
