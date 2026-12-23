# Development Roadmap

Legend: `[x]` done and proven (see `docs/reports/`), `[ ]` not done.

## Phase 0 — Feasibility, architecture, and threat model
**Goal:** Prove the chosen embedded Chromium path is viable before building product features.

- [ ] Inventory development environment. (Rust 1.99.1, CEF 158 recorded in `docs/reports/PHASE_0.md`; full Visual Studio / SDK / CMake inventory not recorded)
- [x] Select a supported CEF branch and matching binary distribution. (CEF 158.0.0, Chromium 158.0.8127.108)
- [x] Evaluate `cef-rs` against that CEF branch.
- [x] Build a minimal Windows x64 CEF application.
- [x] Prove sandbox-enabled startup using the currently documented CEF Windows requirements. (`sandbox_info="1"`, renderers Untrusted)
- [x] Prove CEF message-loop integration.
- [x] Prove one browser window can render, navigate, and close. (self-test)
- [x] Verify runtime packaging and licenses. (`scripts/make_bundle.sh`, `CREDITS.html`, notices)
- [x] Compare UI embedding options. (native child window selected)
- [x] Record decision and test evidence. (`docs/reports/PHASE_0.md`)

**Gate:** No sandbox-disabled workaround. If sandbox-enabled startup is not proven, stop.

## Phase 1 — Minimal embedded browser
- [x] Create minimal Rust workspace.
- [x] Integrate selected CEF binding/bootstrap.
- [x] Add browser window and navigation.
- [x] Add address bar, back, forward, reload, stop.
- [x] Add safe external protocol handling. (navigation policy rejects unsafe schemes; self-test)
- [x] Add process lifecycle diagnostics.
- [x] Add integration tests. (in-app self-test, 11 checks)

**Gate:** One browser works reliably and shuts down cleanly with sandbox enabled. (self-test exit 0; human review not done)

## Phase 2 — Disposable session engine
- [x] Implement session state machine.
- [x] Create unique session IDs and owned temp roots.
- [x] Create one dedicated CEF context per session.
- [x] Verify cookie isolation.
- [x] Verify cache isolation.
- [x] Verify localStorage/IndexedDB/service-worker isolation.
- [x] Add per-session tabs.
- [x] Implement close-and-destroy.
- [x] Implement destroy-all. (UI action; covered by same cleanup path, selftest destroys one session)
- [x] Implement orderly app shutdown.
- [x] Implement safe orphan cleanup. (proven by two selftest runs in a row)
- [x] Add cleanup failure UI and retry. (CleanupFailed state, retry action)

**Gate:** All session isolation and destruction acceptance tests pass.

## Phase 3 — Ad and tracker blocking
- [x] Integrate Brave `adblock` crate.
- [x] Connect CEF request interception to filter engine.
- [x] Map request types and top-level context correctly.
- [x] Add EasyList/EasyPrivacy source review. (attribution in notices; lists downloaded at runtime)
- [x] Implement safe list update pipeline. (unit tests; online download not tested this session)
- [x] Add per-session counters.
- [x] Add per-site temporary allowlist.
- [x] Add filter regression fixtures. (unit tests in `vanish-filter`, selftest rules)
- [ ] Evaluate cosmetic filtering separately. (decided: not in V1 scope)

**Gate:** Real CEF network requests are blocked/allowed correctly and tests pass.

## Phase 4 — Product UI and workflows
- [x] Implement session switcher.
- [x] Implement tab strip.
- [x] Implement navigation toolbar.
- [x] Implement settings.
- [x] Implement protection status and counters.
- [x] Implement permission prompts and reset.
- [x] Implement download staging and explicit save.
- [ ] Add keyboard shortcuts and accessibility. (shortcuts implemented; accessibility not checked)
- [x] Add About/Credits and version display.

**Gate:** UX workflows pass end-to-end tests. (automated only; human visual review NOT DONE)

## Phase 5 — Security hardening and reliability
- [x] Review FFI and unsafe code. (SAFETY comments added; independent audit still open)
- [x] Verify sandbox and TLS validation. (self-test checks)
- [x] Test path traversal/reparse-point defenses.
- [x] Test crash recovery and locked-file cleanup.
- [x] Test process ownership and shutdown. (Job Object unit test; selftest shutdown)
- [ ] Test update integrity. (no update mechanism yet)
- [x] Run dependency/license audit. (SBOM + notices; not an independent audit)
- [x] Run security regression suite. (self-test + unit tests)
- [x] Document residual risks. (phase reports, INSTALL_NOTES)

**Gate:** No unresolved critical/high severity defects. (no known critical/high defects; network service unsandboxed per Chromium default)

## Phase 6 — Packaging and release
- [x] Create Windows installer. (`scripts/install.ps1` tested with `-NoShortcuts -NoRegistry`; Inno Setup script `scripts/vanish.iss` written, not compiled)
- [x] Add required CEF and third-party notices.
- [ ] Configure code signing. (no certificate)
- [ ] Create update process.
- [ ] Build on clean Windows CI.
- [ ] Test install, launch, update, uninstall. (install/launch/uninstall proven in a temp folder without shortcuts/registry; clean machine NOT TESTED)
- [ ] Publish release notes and known limitations. (written in `docs/reports/` and `INSTALL_NOTES.txt`; not published)
- [ ] Publish security contact and support policy.

**Gate:** All release-blocking acceptance tests pass. (release-blocking items: signing, clean-machine test)
