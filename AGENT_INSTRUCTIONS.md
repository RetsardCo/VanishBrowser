# Instructions for OpenCode / DeepSeek V4.1 Flash-1214

You are implementing Vanish Browser from this repository's specifications. The documentation is the source of truth.

## Non-negotiable rules

1. Read the complete documentation before changing code.
2. Work only on the current roadmap phase. Do not skip gates or implement later phases prematurely.
3. Do not invent APIs, crate features, CEF behavior, build flags, or security guarantees. Verify them against official documentation and the exact versions selected.
4. Never disable Chromium's sandbox, certificate validation, site isolation, or other security controls to make a demo work.
5. Do not silently downgrade CEF/Chromium or Rust dependencies. Record and justify every version choice.
6. Do not store browsing data in a persistent shared profile. Every session must have a unique isolated storage boundary.
7. Never claim session data was destroyed unless the cleanup procedure verified the managed directory is gone and all owned browser resources/processes have been released.
8. Do not claim forensic erasure, anonymity, or complete deletion of data outside Vanish's control.
9. No telemetry, analytics, remote crash upload, browser sync, or hidden network calls.
10. Keep secrets, cookies, URLs, and browsing content out of logs.
11. Use safe Rust by default. Any `unsafe` code or FFI boundary requires a short safety comment and focused tests.
12. Do not run destructive cleanup outside Vanish-owned temporary directories.
13. Keep dependencies minimal. Avoid speculative abstractions and unnecessary frameworks.
14. Do not fabricate test results. Include exact commands and outputs or clearly state what could not be tested.
15. Version control (always): every change to the product gets a new version. Use 0.x.y (semantic versioning: bump y for fixes, docs, build or test changes; bump x for new features or changed behavior). Run `python scripts/bump_version.py <x.y.z>` (it updates every file), then `bash scripts/make_release.sh` and check with `python scripts/bump_version.py --check`. Never reuse an old version for a new build. Append a log line to `STATE.md`.

## Required workflow for every task

1. State the phase and acceptance criteria being addressed.
2. Inspect existing code and relevant documentation.
3. Propose the smallest implementation plan.
4. Implement only the approved scope.
5. Run formatting, linting, unit tests, integration tests, and build checks applicable to the change.
6. Add or update tests for every behavior change.
7. Update `planning/TODO.md`, the phase status, and relevant docs.
8. Report changed files, commands run, results, limitations, and next gate.

## Phase gates

- Do not begin Phase 1 until Phase 0 proves CEF binding viability, Windows x64 packaging, and sandbox-enabled startup.
- Do not begin multi-session implementation until one CEF browser can be created and closed cleanly.
- Do not begin adblock integration until the CEF request interception path is demonstrated and tested.
- Do not release until all release-blocking acceptance tests pass.

## Required evidence

For each completed phase, provide:
- Build command and result.
- Test command and result.
- Reproduction steps for manual tests.
- Relevant logs with sensitive data redacted.
- Known limitations.
- Explicit pass/fail status for every acceptance criterion.

## If a requirement conflicts with CEF or Windows constraints

Stop and explain the conflict. Present supported alternatives with security impact. Do not silently weaken the requirement.
