# Test Plan and Acceptance Criteria

## Test levels

1. Unit: state machine, path validation, filter adapter, settings validation.
2. Integration: CEF lifecycle, request contexts, downloads, request interception.
3. End-to-end: real sites and controlled local test pages.
4. Security: sandbox, certificate validation, isolation, path traversal, process ownership.
5. Release: clean-machine install, update, uninstall, crash recovery.

## Release-blocking acceptance tests

### Session isolation
- [ ] Session A sets a test cookie; Session B cannot read it.
- [ ] Session A writes localStorage; Session B cannot read it.
- [ ] Session A writes IndexedDB; Session B cannot read it.
- [ ] Session A registers a service worker; Session B cannot observe it.
- [ ] Session A grants a permission; Session B does not inherit it.
- [ ] Session A cache entries are not available in Session B.

### Session destruction
- [ ] Closing A leaves B operational.
- [ ] A's managed profile directory is absent after verified close.
- [ ] B's managed profile remains intact.
- [ ] Destroy All closes all sessions and removes all managed profiles.
- [ ] Cleanup failure is shown and is not reported as success.
- [ ] Relaunch cleans only validated abandoned Vanish-owned folders.

### Browser security
- [ ] Chromium sandbox is demonstrably enabled.
- [ ] Invalid TLS certificates are not silently accepted.
- [ ] No remote debugging endpoint is exposed by default.
- [ ] Renderer cannot access arbitrary local files through a custom bridge.
- [ ] External protocol launch requires safe handling/user confirmation.
- [ ] CEF/Chromium version is visible.

### Adblock
- [ ] Known blocked request is cancelled in a real CEF session.
- [ ] Allowed request continues.
- [ ] First-party exception works as expected.
- [ ] Site allowlist works only for the intended site/session.
- [ ] Filter list update failure retains last-known-good rules.
- [ ] Per-session counters are accurate and do not retain URLs.

### Downloads
- [ ] Download prompts for destination.
- [ ] Staging files are cleaned when session is destroyed.
- [ ] Explicitly saved files remain at the user-selected destination.
- [ ] Path traversal and reparse-point tests cannot escape the staging root.

### Reliability
- [ ] Closing a tab does not destroy its session.
- [ ] Closing a session releases CEF context resources.
- [ ] Closing the app waits for orderly CEF shutdown.
- [ ] Forced termination recovery works on next launch.
- [ ] No unrelated Chromium processes are terminated.

## Test data

Use local controlled test pages and a local test server for cookies, storage, service workers, permissions, downloads, and request interception. Avoid tests that depend solely on third-party websites whose behavior can change.
