# Phase 1 — Embedded browser

Status: **PASS in self-test; manual UI review NOT TESTED**.

## Implemented
- Main window, tab strip, omnibox, back / forward / reload / stop.
- Address policy (`vanish-core/src/policy.rs`): rejects `javascript:`, `file:` and
  other unsafe schemes; turns search text into a search URL.
- TLS certificate checks stay on (`ignore-certificate-errors` is not passed).
- Chromium sandbox on; remote debugging off.
- CEF reentrant calls are queued (`Post`) and run after the state lock is released.

## Evidence
- Self-test check PASS: `navigation policy rejects javascript: and file: addresses`.
- Self-test check PASS: `TLS: self-signed certificate is rejected and the page
  stays blocked` (`tlsConnections=1; certErrorShown=true; statusBlocked=true`,
  log `tls.certificate_error code="-202"`).
- Self-test check PASS: `CEF child processes run in the Chromium sandbox
  (renderers Untrusted, none above Medium)` (`children=7 renderersUntrusted=5
  low=1 medium=1 highOrUnknown=0`).

## NOT TESTED
- Human visual check of the window, tabs, focus and DPI scaling.
- One live internet site load in a normal (non-selftest) window.
- Normal window close via `CloseMainWindow` in a normal session.
