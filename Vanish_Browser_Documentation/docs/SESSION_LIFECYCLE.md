# Session Lifecycle Specification

## State machine

```text
Creating -> Active -> Closing -> Cleaning -> Destroyed
                                  |
                                  +---- failure ----> CleanupFailed
                                                        |
                                                        +--> retry --> Cleaning
```

No transition from `Destroyed` back to `Active`. A new session always receives a new ID and storage boundary.

## Session creation

- Generate a cryptographically random ID.
- Create a directory under the current launch runtime root.
- Apply restrictive ACLs.
- Write an ownership manifest safely.
- Create a dedicated CEF request context and browser.
- Verify the browser context is not the default/shared context.
- Mark Active only after successful initialization.

If creation fails, run the same safe cleanup protocol.

## Isolation matrix

| State category | Required boundary |
|---|---|
| Cookies | Per-session |
| HTTP cache | Per-session |
| History | Per-session; no app-level persistence |
| Local storage | Per-session |
| IndexedDB | Per-session |
| Service workers | Per-session |
| Cache Storage | Per-session |
| Permissions | Per-session |
| HTTP auth cache | Per-session where supported |
| Client certificates | No persistent selection in V1 |
| Downloads | Staging isolated; user-selected final file persists intentionally |
| Bookmarks | Session-only; no cross-launch persistence |
| Autofill/passwords | Disabled/not stored in V1 |

## Multi-tab behavior

Tabs within one session share that session's context and cookies, as normal browser tabs do. Tabs in different sessions must not share storage. A session may contain multiple windows only if all windows are attached to the same session context.

## Application shutdown

- Stop creating sessions.
- Mark all sessions Closing.
- Close browsers and wait for callbacks.
- Shut down CEF according to its documented lifecycle.
- Clean every session directory.
- Verify each deletion.
- Exit non-zero or surface a visible incomplete-cleanup state if cleanup fails.

Do not rely solely on a process-exit handler; Windows termination and power loss can bypass orderly shutdown.

## Crash recovery

The next launch may remove abandoned session folders only after validating the ownership marker, canonical path, and absence of a running Vanish owner. Never perform broad temp-directory cleanup.
