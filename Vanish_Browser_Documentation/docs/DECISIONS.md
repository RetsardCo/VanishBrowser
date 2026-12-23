# Architecture Decision Records

## ADR-001: Product identity
**Decision:** Vanish Browser.  
**Tagline:** Nothing stays. Nothing follows.  
**Status:** Accepted.

## ADR-002: Multiple independent disposable sessions
**Decision:** Option B. Users may open multiple concurrent sessions. Each session has independent storage and can be destroyed without closing other sessions. Destroy All Sessions is also provided.  
**Status:** Accepted.

## ADR-003: Chromium via CEF
**Decision:** Use Chromium Embedded Framework rather than a separately launched stock Chromium executable.  
**Status:** Accepted in principle; technical feasibility gate remains open.

**Reason:** User selected a fully embedded browser experience. CEF is designed for embedding Chromium into third-party applications.

**Qualification:** CEF remains a native C/C++ runtime with multi-process behavior. Rust owns most application logic through bindings/FFI. Do not describe this as a pure-Rust browser engine.

## ADR-004: Rust application core
**Decision:** Rust for session lifecycle, policy, filtering adapter, process ownership, and application logic.  
**Status:** Accepted.

## ADR-005: Native adblock engine
**Decision:** Evaluate Brave's `adblock` Rust crate rather than reimplementing filter parsing/matching.  
**Status:** Accepted in principle; license and CEF request interception integration must be verified.

## ADR-006: No telemetry
**Decision:** No analytics, telemetry, sync, account, or automatic browsing-data upload.  
**Status:** Accepted.

## ADR-007: Session cleanup claims
**Decision:** Vanish may claim managed session cleanup only after verified deletion. It must not claim forensic erasure or anonymity.  
**Status:** Accepted.

## ADR-008: Sandbox is mandatory
**Decision:** Chromium sandbox remains enabled. If the chosen CEF binding cannot support the documented sandbox path, pause and build a supported bootstrap/bridge or reconsider integration.  
**Status:** Accepted; Phase 0 release blocker.

## Open decisions

- UI framework and CEF rendering integration (native child window, CEF Views, or OSR).
- Exact CEF branch/version and matching Chromium version.
- Exact Rust binding version/commit.
- Supported sandbox bootstrap arrangement for the selected CEF version.
- Whether profile data can be fully memory-only or requires per-session temporary disk paths.
- Filter-list source/update policy and redistribution terms.
- Installer and update framework.
