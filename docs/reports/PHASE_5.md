# Phase 5 — Security hardening and reliability

Status: **Automated checks pass; code-signing and independent audit NOT DONE**.

## Verified
- Sandbox: renderer processes Untrusted, GPU Low, no child above Medium
  (self-test, correlated with process command lines).
- TLS: self-signed certificate rejected, page blocked (`tls.certificate_error
  code="-202"`).
- Navigation policy: `javascript:` and `file:` rejected.
- Cleanup safety: canonical path, owned parent, no reparse points, manifest
  match; unit tests for path traversal, invalid names, junction inside target
  (skipped when the environment cannot create junctions).
- Process ownership: kill-on-close Job Object for CEF children.
- Log privacy: `vanish.log` contains only `event=` lines with IDs, counters and
  error codes; unit tests in `vanish-core/src/log.rs`.
- Settings and policy unit tests in `vanish-core`.
- Adblock list updates: HTTPS only (ureq rustls), size limits, atomic replace.

## Evidence
- `cargo test --workspace`: 52 tests pass (2026-12-21).
- Self-test: 11/11 pass, exit 0.

## NOT TESTED / open
- Unsafe-code audit list: `vanish-ui/src/win32.rs` (Win32 FFI), `vanish-platform`
  (Win32 ACL, Job Object, token, save dialog), `vanish-cef` handlers (CEF callbacks).
  Each unsafe block has a short SAFETY comment, but no independent review was done.
- Code signing is not configured (no certificate).
- No clean-machine test and no external security audit.
- Chromium network service runs unsandboxed (Chromium default on Windows).
