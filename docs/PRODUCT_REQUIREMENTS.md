# Product Requirements

## 1. Product summary

Vanish Browser is a Windows desktop browser for short-lived, isolated browsing sessions. Each session behaves as an independent temporary browser profile. Users may run several sessions at once and destroy any one of them without closing the others.

## 2. Goals

- Make disposable browsing simple and understandable.
- Isolate session cookies, cache, history, local storage, IndexedDB, service workers, permissions, and other profile-scoped state.
- Destroy Vanish-managed session data on session close and application exit.
- Block known advertising and tracking requests using maintained filter lists.
- Provide a minimal, responsive interface.
- Keep the application free of telemetry and account requirements.
- Keep Chromium security controls enabled and update the engine promptly.

## 3. Non-goals

- Building a new browser engine or Chromium fork.
- Providing anonymity, a VPN, Tor routing, IP masking, or anti-forensics.
- Guaranteeing forensic deletion from SSDs or Windows internals.
- Blocking every advertisement or every tracking technique.
- Replacing a full extension ecosystem in the first release.
- Persisting bookmarks, passwords, browsing history, or sessions across launches.
- Supporting macOS/Linux/mobile in V1.

## 4. Target users and primary workflows

### Workflow A: Start browsing
1. User launches Vanish.
2. Vanish creates a fresh session.
3. User enters a URL or search query.
4. Browser loads content with built-in filtering active.

### Workflow B: Create another isolated session
1. User selects **New Session**.
2. Vanish creates a unique session ID and isolated CEF request context/profile.
3. New session opens without access to the first session's cookies or site storage.

### Workflow C: Destroy one session
1. User selects **Close & Destroy** for a session.
2. Vanish stops new navigation and closes its browser instances.
3. Vanish releases the session's CEF resources and waits for writes/handles to finish.
4. Vanish removes only that session's managed temporary directory.
5. Vanish reports success only after verification.

### Workflow D: Destroy all sessions
1. User selects **Destroy All Sessions**.
2. Vanish asks for confirmation.
3. Vanish closes all sessions and their browser instances.
4. Vanish cleans every owned session directory.
5. Vanish reports any failure clearly.

### Workflow E: Application exit
- Normal exit triggers orderly destruction of all active sessions.
- A forced termination or crash may leave an abandoned directory. On next launch, Vanish identifies and removes only directories proven to be owned by Vanish and safe to clean.

## 5. Functional requirements

| ID | Requirement | Priority |
|---|---|---|
| FR-001 | Create a fresh session on startup | Must |
| FR-002 | Create multiple simultaneous independent sessions | Must |
| FR-003 | Each session has a unique storage directory/context | Must |
| FR-004 | Sessions do not share cookies or web storage | Must |
| FR-005 | Close and destroy one session independently | Must |
| FR-006 | Destroy all sessions from one control | Must |
| FR-007 | Destroy all sessions during orderly application shutdown | Must |
| FR-008 | Detect and safely clean abandoned Vanish-owned sessions on next startup | Must |
| FR-009 | Provide address bar, back, forward, reload, stop, and navigation | Must |
| FR-010 | Support multiple tabs within a session | Should |
| FR-011 | Show per-session blocked request counters | Should |
| FR-012 | Allow temporary per-site filtering exception | Should |
| FR-013 | Allow user-managed filter lists | Could |
| FR-014 | Provide download handling with explicit destination choice | Must |
| FR-015 | Reset permissions when a session is destroyed | Must |
| FR-016 | Display cleanup failures and retry status | Must |
| FR-017 | No account, sync, telemetry, or analytics | Must |
| FR-018 | Provide About/Credits and third-party license notices | Must |
| FR-019 | Provide browser engine version and update status | Must |
| FR-020 | Prevent navigation to unsupported dangerous schemes by default | Must |

## 6. Non-functional requirements

- Security: sandbox enabled; certificate errors are not bypassed; safe defaults.
- Isolation: no cross-session storage or permission leakage.
- Reliability: cleanup is deterministic and observable.
- Performance: avoid unnecessary background services and idle work.
- Accessibility: keyboard navigation, visible focus, readable contrast, scalable UI.
- Maintainability: modular Rust code, documented FFI, reproducible builds.
- Privacy: no telemetry; privacy-preserving logs; no URL/content logging by default.
- Updates: supported CEF/Chromium security updates must be packaged promptly.

## 7. UX language

Prefer precise wording:
- “Session destroyed” only after verified managed-data cleanup.
- “Cleanup incomplete” if files remain or handles are still open.
- “Temporary session” rather than “anonymous session.”
- “Blocks known ad/tracker requests” rather than “blocks all ads.”

## 8. V1 scope boundaries

V1 includes Windows 11 x64, multiple disposable sessions, tabs, basic navigation, native ad/tracker filtering, downloads with explicit save behavior, and orderly cleanup. Extension compatibility, sync, password storage, persistent bookmarks, VPN/Tor, and cross-platform support are out of scope.
