# Vanish Browser

**Tagline:** Nothing stays. Nothing follows.

Vanish is a Windows desktop browser built around independent, disposable browsing sessions. It uses Chromium through the Chromium Embedded Framework (CEF), Rust for application logic, and a native Rust ad/tracker filtering engine.

> Status: Version 0.2.2 builds and runs on Windows 11 x64. The self-test passes 11 of 11 checks (sessions, adblock, downloads, cleanup, sandbox integrity, TLS blocking). Release package and installer scripts are in `release/` and `scripts/`. Code signing, a clean-machine install test and a human UI review are still open. See `STATE.md` and `docs/reports/` for the current evidence.

## Product objective

Allow a user to create multiple independent browsing sessions, browse normally, then destroy one session—or all sessions—without intentionally retaining that session's browser profile data.

Vanish is not an anonymity network, VPN, anti-forensics tool, or guarantee of forensic erasure. Websites can still observe IP addresses and browser characteristics. Windows, network infrastructure, security software, crash dumps, DNS caches, and downloaded files can retain information outside Vanish's managed session directory.

## Locked product decisions

| Area | Decision |
|---|---|
| Product | Vanish Browser |
| Platform | Windows 11 x64 first |
| Application logic | Rust |
| Browser engine | Chromium via CEF |
| CEF integration | Evaluate `cef-rs` as the first Rust binding candidate; prove compatibility before committing |
| Ad/tracker filtering | Brave's `adblock` Rust engine, subject to license and integration review |
| Session model | Multiple independent disposable sessions |
| Persistence | No intentional persistence of session profile data |
| Telemetry | None by default; no analytics or remote usage reporting |
| UI | Minimal, dark desktop UI; final framework selected after the CEF embedding spike |
| Development workflow | OpenCode with DeepSeek V4.1 Flash-1214, supervised by tests and phase gates |

## Critical architecture qualification

CEF is a C/C++ framework with a multi-process architecture. Rust can own application logic and call CEF through bindings, but this is not a pure-Rust browser engine. CEF also ships native binaries and resource files. The product must not claim that Chromium itself was written in Rust.

CEF's current Windows sandbox requirements need special attention. Starting with CEF/Chromium M138, the sandbox library has toolchain/build constraints and CEF documents prebuilt bootstrap executables. Phase 0 must prove a supported sandbox-enabled launch path. **Disabling the Chromium sandbox is not an acceptable workaround.**

## Start here

1. Read [`docs/PRODUCT_REQUIREMENTS.md`](docs/PRODUCT_REQUIREMENTS.md).
2. Read [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).
3. Read [`docs/THREAT_MODEL.md`](docs/THREAT_MODEL.md).
4. Read [`docs/DECISIONS.md`](docs/DECISIONS.md).
5. Follow [`planning/ROADMAP.md`](planning/ROADMAP.md) and [`planning/TODO.md`](planning/TODO.md).
6. Give the agent [`AGENT_INSTRUCTIONS.md`](AGENT_INSTRUCTIONS.md) together with the entire repository.

## Definition of done for the first public release

- The CEF integration is supported, reproducible, and sandbox-enabled.
- Two or more sessions can browse simultaneously with isolated storage.
- Closing one session destroys only that session's managed profile.
- Closing Vanish destroys every remaining session profile.
- Cleanup failures are visible and retried; the UI never falsely reports success.
- Network filtering is tested against real requests and known rule fixtures.
- Browser security features remain enabled.
- CEF/Chromium update and vulnerability response processes are documented.
- Installer, licenses, notices, and third-party attributions are included.

## License

Vanish Browser application code is under the MIT License (see [`LICENSE`](LICENSE)).
CEF, Chromium, the adblock crate and other third-party components keep their own licenses; see [`docs/release/THIRD_PARTY_NOTICES.md`](docs/release/THIRD_PARTY_NOTICES.md).
