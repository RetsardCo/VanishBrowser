# Threat Model and Privacy Boundaries

## 1. Purpose

Define what Vanish protects, what it does not protect, and which controls are required before release.

## 2. Assets

- Session cookies and authentication tokens.
- Cache and browsing history.
- Local storage, IndexedDB, service workers, and site databases.
- Permission grants.
- Download staging data.
- Filter configuration and temporary allowlists.
- Application update integrity.
- User's Windows account and filesystem.

## 3. Threat actors and risks

| Threat | Mitigation | Residual limitation |
|---|---|---|
| Another website attempts cross-session access | Separate CEF request contexts and profile paths; tests | Browser engine vulnerabilities remain possible |
| Malicious website exploits renderer | Chromium sandbox and process isolation; prompt CEF updates | No sandbox is perfect |
| Tracking/ad networks | Maintained filter lists and third-party tracking controls | First-party tracking and novel domains may remain |
| Session data survives normal close | Explicit lifecycle teardown and verified directory deletion | OS, filesystem, crash artifacts, SSD remapping may retain traces |
| Crash leaves session data | Startup orphan cleanup restricted to Vanish-owned paths | Abrupt power loss may prevent cleanup until next launch |
| Malicious update or tampered installer | HTTPS, signature verification, signed releases, reproducible build practices | Signing keys and build infrastructure require protection |
| User saves a download | Explicit destination and warning | User-selected destination intentionally persists |
| Windows/DNS/network retains metadata | Explain boundary; avoid misleading claims | Vanish cannot clear external caches/logs |
| Extension or native integration abuses privileges | No extension support in V1; strict permission model | Future extension support expands attack surface |

## 4. Explicit non-guarantees

Vanish does not guarantee:
- Anonymity or concealment of IP address.
- Protection against an employer, school, ISP, network operator, or endpoint administrator.
- Deletion of DNS cache, router logs, ISP logs, firewall logs, antivirus telemetry, Windows event logs, pagefile/hibernation data, memory dumps, or filesystem snapshots.
- Forensic-grade erasure from SSDs.
- Protection from all fingerprinting.
- Blocking all ads or trackers.
- Safe handling of every downloaded file.

## 5. Security requirements

- Chromium sandbox remains enabled.
- Certificate validation remains enabled.
- No ignore-certificate-errors flags.
- No remote debugging port exposed by default.
- No remote code execution bridge exposed to websites.
- No broad file-system access from renderer processes.
- Restrict custom schemes and external protocol launches.
- Restrict file:// navigation by default.
- Downloads require explicit user-selected save path.
- Permissions default to deny or ask, and are session-scoped.
- No persistent credentials or password manager in V1.
- No extension installation in V1.
- Filter list updates use authenticated HTTPS and atomic replacement.
- Validate every path before cleanup; only delete Vanish-owned canonical paths.
- Keep logs free of browsing content and credentials.

## 6. Session destruction protocol

1. Mark session `Closing`; reject new tabs/navigation.
2. Cancel or finish downloads according to user-visible policy.
3. Close all browsers belonging to the session.
4. Wait for browser close callbacks and release request-context references.
5. Flush/close CEF-managed storage handles as required by the API.
6. Verify no owned process or handle is still using the session directory.
7. Canonicalize path and verify it is beneath the current Vanish runtime root.
8. Delete the session directory.
9. Verify absence.
10. Mark `Destroyed`; otherwise mark `CleanupFailed`, preserve evidence, and retry safely.

Never attempt to securely overwrite SSD files. Do not promise that ordinary deletion is forensic erasure.

## 7. Crash recovery

At startup:
- Read only the Vanish-owned runtime root.
- Validate ownership marker and schema.
- Reject symlinks/reparse points or unexpected path traversal.
- Verify candidate paths remain under the canonical root.
- Confirm no Vanish process still owns the runtime.
- Clean stale session folders.
- Report cleanup errors without deleting unrelated content.

## 8. Security testing

Include:
- Cross-session cookie isolation.
- Cross-session localStorage and IndexedDB isolation.
- Service worker isolation.
- Permission reset.
- Download path containment.
- Malformed ownership manifest tests.
- Reparse-point/path traversal tests.
- Process shutdown and locked-file tests.
- Crash/relaunch orphan cleanup.
- TLS certificate validation tests.
- Sandbox-enabled startup verification.
- Filter list tampering and oversized response tests.
