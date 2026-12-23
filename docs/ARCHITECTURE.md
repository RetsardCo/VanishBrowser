# Architecture

## 1. High-level design

```text
+----------------------------------------------------------+
|                    Vanish Desktop UI                     |
| Session switcher | Tabs | Address bar | Settings | Stats|
+-----------------------------+----------------------------+
                              |
                       Rust application core
                              |
        +---------------------+----------------------+
        |                     |                      |
  Session Manager       Navigation Policy       App Lifecycle
        |                     |                      |
        |               Adblock Adapter              |
        |                     |                      |
        +---------------------+----------------------+
                              |
                       CEF integration layer
                              |
                 Chromium multi-process runtime
          Browser / Renderer / GPU / Network processes
```

Rust owns application state, session lifecycle, filtering policy, settings, logging, and UI integration. CEF supplies Chromium/Blink/V8 rendering and networking.

## 2. CEF integration decision

Candidate: `cef-rs` (`tauri-apps/cef-rs`) as the first Rust binding to evaluate.

This is a candidate, not a locked dependency until a proof of concept passes. Review:
- Current crate release and supported CEF branch.
- Windows x86_64 build instructions.
- Message-loop integration requirements.
- FFI safety and callback lifetime requirements.
- CEF binary distribution and redistribution terms.
- Current Windows sandbox bootstrap requirements.
- Compatibility with the selected UI/windowing framework.

CEF is not a pure Rust library. The CEF runtime includes native DLLs, resources, and multiple subprocess roles.

### Sandbox gate

CEF documentation states that Windows sandbox setup requires specific executable/linking arrangements. For CEF/Chromium M138 and later, the sandbox library has build-toolchain constraints and CEF documents prebuilt bootstrap executables. Phase 0 must demonstrate a supported, sandbox-enabled launch path with the chosen binding and packaging. Do not disable the sandbox to get a prototype working.

If the Rust binding cannot support the documented sandbox path, pause and evaluate a small, auditable native bootstrap/bridge built with the required supported toolchain. Keep the browser application logic in Rust. Do not introduce an unsandboxed fallback.

## 3. Process model

CEF is multi-process. The main Vanish process coordinates sessions; Chromium creates renderer, GPU, and other processes.

Requirements:
- Keep Chromium's process isolation and sandbox enabled.
- Track every CEF browser instance and every process owned by the application.
- Do not kill unrelated Chromium processes.
- Use a Windows Job Object or another verified ownership mechanism where appropriate to ensure child-process lifecycle management. Validate behavior with CEF's own shutdown model; do not blindly terminate processes while CEF is writing profile data.
- App shutdown must wait for CEF/browser teardown before profile cleanup.

## 4. Session isolation model

A session is a first-class object with:
- Random, unguessable session ID.
- Dedicated CEF request context.
- Dedicated temporary cache/profile path, unless the selected CEF API proves a fully in-memory context covers all required storage.
- Dedicated cookie/storage state.
- Dedicated permission state.
- Per-session tabs and navigation state.
- Per-session filtering counters and temporary site exceptions.
- Lifecycle state: Creating, Active, Closing, Cleaning, Destroyed, CleanupFailed.

Never reuse a profile path between sessions. Never use a shared default persistent profile.

Example managed layout:

```text
%LOCALAPPDATA%\Vanish\Runtime\<launch-id>\
    ownership.json
    sessions\
        <session-id>\
            cef-profile\
            downloads-staging\
            session-state.json
```

The directory is temporary runtime state, not a durable user profile. Use restrictive Windows ACLs. The ownership manifest must contain an application marker, schema version, launch ID, and creation time—not browsing URLs or cookies.

### In-memory vs temporary-directory decision

Prefer CEF's supported in-memory/incognito request-context behavior where it reliably covers cookies, cache, local storage, IndexedDB, service workers, permissions, and other relevant storage. If any required storage is disk-backed, use a unique per-session directory and verify deletion after context shutdown.

Do not assume an empty cache path automatically proves every storage category is memory-only. Test each storage type explicitly.

## 5. Adblock integration

Candidate engine: Brave's `adblock` Rust crate (`adblock-rust`).

The engine supports network blocking and cosmetic filtering, including Adblock Plus syntax, EasyList/EasyPrivacy-compatible rules, hosts syntax, and some uBlock Origin syntax extensions. It is not equivalent to the full uBlock Origin extension.

Flow:
1. CEF request callback provides request URL, top-level document URL, resource type, and relevant request metadata.
2. Rust adapter normalizes and validates the input.
3. Adblock engine evaluates the request using the correct top-level context.
4. If blocked, return the supported CEF cancellation result.
5. If allowed, continue normally.
6. Increment per-session counters without recording full browsing URLs.

Rules:
- Filter lists are downloaded only from configured official list sources over HTTPS.
- Validate response size, encoding, format, and update metadata.
- Update lists atomically; retain last-known-good rules on failure.
- No remote list update may execute code.
- Provide clear list attribution and license notices.
- Do not silently inject cosmetic scripts until the engine and CEF injection lifecycle are tested.

## 6. UI framework

Do not lock the UI framework before the CEF embedding spike. Compare:
- CEF native child-window embedding.
- CEF Views framework.
- Off-screen rendering (OSR) into a Rust UI surface.

Select the simplest supported option that provides reliable focus, keyboard input, resizing, DPI handling, IME, accessibility, and multi-tab behavior. Avoid a second browser runtime for the UI.

## 7. Suggested Rust workspace

```text
vanish/
  Cargo.toml
  crates/
    vanish-app/          # executable, lifecycle, composition root
    vanish-core/         # shared types and application state
    vanish-session/      # session state machine and cleanup
    vanish-cef/          # CEF binding adapter and FFI boundary
    vanish-filter/       # adblock engine adapter and list management
    vanish-policy/       # navigation, scheme, permission policy
    vanish-download/     # explicit download destination workflow
    vanish-platform/     # Windows ACL, Job Object, paths, installer hooks
    vanish-ui/           # selected UI framework integration
  docs/
  tests/
```

This is a target structure, not a requirement to create empty crates immediately. Start with the smallest compiling workspace and split only when boundaries are real.

## 8. Data flow and logging

- Never log cookies, request/response bodies, form values, full URLs, search terms, or page text.
- Diagnostics should use event IDs, session IDs, error codes, and sanitized component names.
- Session IDs must not be treated as secrets, but should be random and not derived from user identity.
- Crash reports remain local unless the user explicitly exports them. No automatic upload.

## 9. Failure handling

If a session cannot be cleaned:
- Mark it `CleanupFailed`.
- Keep its directory quarantined under the Vanish-owned runtime root.
- Retry only after verifying no process or file handle remains.
- Show the user a clear warning.
- Do not claim success.
- Do not delete arbitrary paths from a manifest without canonical-path and ownership validation.

## 10. Update architecture

CEF tracks Chromium releases. Vanish must have a documented process to monitor CEF stable branches/security updates, evaluate updates, run regression/security tests, and ship signed updates. The app must expose its CEF/Chromium version and must not continue indefinitely on an unsupported engine.
